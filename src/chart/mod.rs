mod ema;
mod fvg;
mod popup;
mod price_action;
mod render;
mod smc;
mod trade_plan;

pub use ema::{EmaConfig, EmaLine, MAX_EMA_LINES};
pub use fvg::{FvgConfig, FvgMitigationMode, FvgThresholdMode};
pub use price_action::{PaSensitivity, PriceActionConfig};
pub use smc::{SmcConfig, SmcSensitivity};

use crate::drawing::{
    calc_position_metrics, snap_to_ohlc, Anchor, Drawing, DrawingKind, DrawingStore, DrawingStyle,
    HitPart, ToolKind,
};
use crate::model::{find_nearest_candle, format_price, Candle, ConnectionStatus, Timeframe};
use crate::replay::ReplayChartOverlay;
use crate::theme::{contrast_fg, CandleColorScheme, CandleStyle, ThemePalette};
use crate::trading::{OpenOrder, PositionInfo};
use crate::transform::{ChartTransform, Viewport};
use chrono::Local;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use ema::{draw_ema_hud, draw_ema_lines};
use fvg::{draw_fvg_zones, FvgCache};
use popup::render_drawing_popup;
use price_action::{draw_price_action, ChartSignalHit, PriceActionCache};
use render::{
    draw_candles_and_volume, draw_dashed_segment, draw_exchange_overlays, draw_hline_hover_preview,
    draw_measure_overlay, draw_ohlc_hud, draw_price_badge, draw_price_grid_and_axis,
    draw_single_drawing, draw_time_badge, draw_time_grid_and_axis, order_cancel_btn_rect,
    position_close_btn_rect,
};
use smc::{draw_smc, SmcCache};
use trade_plan::{
    render_signal_reason_popover, SignalPlanKey, SignalReason, SignalReasonAction, SignalTradePlan,
};

const PRICE_AXIS_W: f32 = 78.0;
const TIME_AXIS_H: f32 = 26.0;
const TOUCH_LIFT_Y: f32 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlacingMode {
    /// 首次按下（拖放则松手结束，轻点则进入等待第二点）
    InitialPress,
    /// 轻点起点后，移动鼠标实时预览，等待第二次点击
    AwaitSecondClick,
    /// 第二次点击按下，等待松开结束
    SecondPress,
}

#[derive(Debug, Clone)]
struct PlacingState {
    tool: ToolKind,
    start: Anchor,
    press_screen: Pos2,
    mode: PlacingMode,
}

#[derive(Debug, Clone)]
struct DragState {
    id: u64,
    part: HitPart,
    initial: Drawing,
    start_anchor: Anchor,
    pushed_undo: bool,
}

#[derive(Debug, Clone)]
pub enum ChartTradeAction {
    ClosePosition(PositionInfo),
    CancelOrder(OpenOrder),
    ModifyOrder {
        order: OpenOrder,
        new_price: f64,
    },
    OrderFromPositionBox {
        is_long: bool,
        entry_price: f64,
        stop_price: f64,
        target_price: f64,
        qty: f64,
    },
}

#[derive(Debug, Clone)]
enum ActiveSignalReason {
    Plan(SignalPlanKey),
    Pill {
        is_long: bool,
        badge: &'static str,
        signal_time: i64,
        anchor_pos: Pos2,
        reason: Arc<SignalReason>,
    },
}

#[derive(Default)]
pub struct ChartInteractionState {
    pub selected_id: Option<u64>,
    selected_signal_plan: Option<SignalPlanKey>,
    active_reason: Option<ActiveSignalReason>,
    last_signal_hits: Vec<ChartSignalHit>,
    hovered_drawing: Option<(u64, HitPart)>,
    last_line_style: Option<DrawingStyle>,
    pub edit_popup_id: Option<u64>,
    pub edit_popup_pos: Pos2,
    edit_popup_ts_ms: i64,
    placing: Option<PlacingState>,
    dragging: Option<DragState>,
    dragging_order: Option<(OpenOrder, f64)>,
    measure: Option<(Anchor, Anchor)>,
    measuring_active: bool,
    measure_awaiting_second: bool,
    measure_press_pos: Option<Pos2>,
    horizontal_lock: bool,
    touch_mode: bool,
    fvg_cache: FvgCache,
    pa_cache: PriceActionCache,
    smc_cache: SmcCache,
}

impl ChartInteractionState {
    pub fn reset_transient(&mut self) {
        self.selected_id = None;
        self.selected_signal_plan = None;
        self.active_reason = None;
        self.last_signal_hits.clear();
        self.hovered_drawing = None;
        self.edit_popup_id = None;
        self.placing = None;
        self.dragging = None;
        self.dragging_order = None;
        self.measure = None;
        self.measuring_active = false;
        self.measure_awaiting_second = false;
        self.measure_press_pos = None;
    }

    pub fn cancel_placing(&mut self) {
        self.placing = None;
        self.measuring_active = false;
        self.measure_awaiting_second = false;
        self.measure_press_pos = None;
    }
}

#[derive(Default)]
pub struct ChartRenderOutput {
    pub need_older_history: bool,
    pub drawings_dirty: bool,
    pub config_dirty: bool,
    pub trade_action: Option<ChartTradeAction>,
    pub replay_picked_index: Option<usize>,
    pub touch_bottom_bar_visible: bool,
    pub plot_rect: Option<Rect>,
    pub open_glossary_term: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
pub fn render_chart(
    ui: &mut Ui,
    symbol: &str,
    tf: Timeframe,
    candles: &[Candle],
    viewport: &mut Viewport,
    active_tool: &mut ToolKind,
    magnet_enabled: &mut bool,
    stay_in_drawing_mode: bool,
    default_risk_usdt: f64,
    candle_style: CandleStyle,
    candle_color_scheme: CandleColorScheme,
    show_grid: bool,
    fvg_config: &FvgConfig,
    ema_config: &EmaConfig,
    pa_config: &PriceActionConfig,
    smc_config: &SmcConfig,
    palette: &ThemePalette,
    status: &ConnectionStatus,
    server_time_offset_ms: i64,
    block_shortcuts: bool,
    replay_overlay: Option<ReplayChartOverlay>,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
) -> ChartRenderOutput {
    let is_selecting_replay = matches!(replay_overlay, Some(ReplayChartOverlay::SelectingStart));
    let is_replay_active = matches!(replay_overlay, Some(ReplayChartOverlay::Active { .. }));
    let mut out = ChartRenderOutput::default();
    let total_rect = ui.available_rect_before_wrap();
    if total_rect.width() < PRICE_AXIS_W + 40.0 || total_rect.height() < TIME_AXIS_H + 40.0 {
        return out;
    }

    let plot_rect = Rect::from_min_max(
        total_rect.min,
        Pos2::new(
            total_rect.right() - PRICE_AXIS_W,
            total_rect.bottom() - TIME_AXIS_H,
        ),
    );
    out.plot_rect = Some(plot_rect);
    let price_axis_rect = Rect::from_min_max(
        Pos2::new(plot_rect.right(), total_rect.top()),
        Pos2::new(total_rect.right(), plot_rect.bottom()),
    );
    let time_axis_rect = Rect::from_min_max(
        Pos2::new(total_rect.left(), plot_rect.bottom()),
        Pos2::new(plot_rect.right(), total_rect.bottom()),
    );
    let corner_rect = Rect::from_min_max(
        Pos2::new(plot_rect.right(), plot_rect.bottom()),
        total_rect.max,
    );

    let plot_resp = ui.allocate_rect(plot_rect, Sense::click_and_drag());
    let price_resp = ui.allocate_rect(price_axis_rect, Sense::click_and_drag());
    let time_resp = ui.allocate_rect(time_axis_rect, Sense::click_and_drag());

    // TradingView-style A (Auto) / L (Log) corner toggles
    let auto_rect = Rect::from_min_max(
        Pos2::new(corner_rect.left() + 6.0, corner_rect.top() + 4.0),
        Pos2::new(corner_rect.center().x - 2.0, corner_rect.bottom() - 4.0),
    );
    let log_rect = Rect::from_min_max(
        Pos2::new(corner_rect.center().x + 2.0, corner_rect.top() + 4.0),
        Pos2::new(corner_rect.right() - 6.0, corner_rect.bottom() - 4.0),
    );
    let auto_btn_resp = ui
        .allocate_rect(auto_rect, Sense::click())
        .on_hover_text("自动缩放价格轴 (Auto)");
    let log_btn_resp = ui
        .allocate_rect(log_rect, Sense::click())
        .on_hover_text("对数坐标 (Log / L)");

    let mut transform = ChartTransform::new(plot_rect, *viewport);
    let interval_ms = tf.interval_ms();
    let candle_colors = palette.candle_colors(candle_color_scheme);

    if auto_btn_resp.clicked() {
        transform.viewport.auto_fit_y = !transform.viewport.auto_fit_y;
        if transform.viewport.auto_fit_y {
            transform.fit_y_to_candles(candles);
        }
    }
    if log_btn_resp.clicked() {
        transform.set_log_scale(!transform.viewport.log_scale);
        if transform.viewport.auto_fit_y {
            transform.fit_y_to_candles(candles);
        }
        out.config_dirty = true;
    }

    if !block_shortcuts {
        handle_shortcuts(
            ui.ctx(),
            candles,
            interval_ms,
            &mut transform,
            active_tool,
            magnet_enabled,
            drawings,
            state,
            &mut out,
        );
    }

    // Axis hover cursors
    if price_resp.hovered() || price_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    } else if time_resp.hovered() || time_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    } else if auto_btn_resp.hovered() || log_btn_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Axis drag & double-click zoom / reset interactions
    if price_resp.double_clicked() {
        transform.viewport.auto_fit_y = true;
        transform.fit_y_to_candles(candles);
    } else if price_resp.dragged() {
        let dy = price_resp.drag_delta().y;
        if dy.abs() > 0.0 {
            let factor = (1.0 + dy as f64 * 0.006).clamp(0.5, 2.0);
            transform.zoom_y(price_axis_rect.center().y, factor);
        }
    }
    if time_resp.double_clicked() {
        transform.reset_view(candles, interval_ms);
    } else if time_resp.dragged() {
        let dx = time_resp.drag_delta().x;
        if dx.abs() > 0.0 {
            let factor = (1.0 - dx as f64 * 0.005).clamp(0.5, 2.0);
            transform.zoom_x(plot_rect.center().x, factor, interval_ms);
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
        }
    }

    // Scroll wheel, trackpad pinch & touch multi-touch zoom
    let (
        scroll_x,
        scroll_y,
        zoom_delta,
        ctrl_held,
        shift_held,
        raw_pointer_pos,
        primary_pressed,
        primary_released,
        multi_touch,
        is_touch_active,
    ) = ui.ctx().input(|i| {
        let mt = i.multi_touch();
        let any_touch = i.any_touches();
        let pos = if any_touch {
            i.pointer.interact_pos().or_else(|| i.pointer.latest_pos())
        } else {
            i.pointer.hover_pos().or_else(|| i.pointer.interact_pos())
        };
        (
            i.smooth_scroll_delta.x,
            i.smooth_scroll_delta.y,
            i.zoom_delta(),
            i.modifiers.ctrl || i.modifiers.command,
            i.modifiers.shift,
            pos,
            i.pointer.primary_pressed(),
            i.pointer.primary_released(),
            mt,
            any_touch,
        )
    });
    if is_touch_active {
        state.touch_mode = true;
    } else if !cfg!(target_os = "android") && raw_pointer_pos.is_some() {
        state.touch_mode = false;
    }
    let touch_ui = cfg!(target_os = "android") || state.touch_mode;
    let effective_shift = shift_held || state.horizontal_lock;
    let should_lift_touch = is_touch_active
        && (state.placing.is_some()
            || matches!(
                state.dragging.as_ref().map(|d| d.part),
                Some(HitPart::Handle(_))
            )
            || state.measuring_active);
    let pointer_pos = raw_pointer_pos.map(|p| {
        if should_lift_touch {
            Pos2::new(p.x, (p.y - TOUCH_LIFT_Y).max(plot_rect.top() + 2.0))
        } else {
            p
        }
    });

    let compute_zoom_factor = |primary_scroll: f32| -> Option<f64> {
        if (zoom_delta - 1.0).abs() > 1e-4 {
            Some((1.0 / zoom_delta as f64).clamp(0.5, 2.0))
        } else if primary_scroll.abs() > 0.0 {
            Some((-primary_scroll as f64 * 0.0025).exp().clamp(0.75, 1.33))
        } else {
            None
        }
    };
    if let Some(mt) = multi_touch {
        if plot_rect.contains(mt.start_pos) {
            if (mt.zoom_delta - 1.0).abs() > 1e-4 {
                let factor = (1.0 / mt.zoom_delta as f64).clamp(0.5, 2.0);
                transform.zoom_x(mt.start_pos.x, factor, interval_ms);
            }
            if mt.translation_delta != Vec2::ZERO {
                transform.pan(mt.translation_delta.x, mt.translation_delta.y);
            }
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
            if let Some(first) = candles.first() {
                if transform.viewport.t_min <= (first.open_time + interval_ms * 20) as f64 {
                    out.need_older_history = true;
                }
            }
        }
        if state.dragging.as_ref().is_some_and(|d| !d.pushed_undo) {
            state.dragging = None;
        }
        if state
            .placing
            .as_ref()
            .is_some_and(|p| p.mode == PlacingMode::InitialPress)
        {
            state.placing = None;
        }
        if state.measuring_active && !state.measure_awaiting_second {
            state.measuring_active = false;
            state.measure_press_pos = None;
        }
    } else if price_resp.hovered() {
        let scroll = if scroll_y.abs() >= scroll_x.abs() {
            scroll_y
        } else {
            scroll_x
        };
        if let Some(factor) = compute_zoom_factor(scroll) {
            let anchor_y = pointer_pos
                .map(|p| p.y.clamp(plot_rect.top(), plot_rect.bottom()))
                .unwrap_or_else(|| price_axis_rect.center().y);
            transform.zoom_y(anchor_y, factor);
        }
    } else if time_resp.hovered() {
        let scroll = if scroll_y.abs() >= scroll_x.abs() {
            scroll_y
        } else {
            scroll_x
        };
        if let Some(factor) = compute_zoom_factor(scroll) {
            let anchor_x = pointer_pos
                .map(|p| p.x.clamp(plot_rect.left(), plot_rect.right()))
                .unwrap_or_else(|| plot_rect.center().x);
            transform.zoom_x(anchor_x, factor, interval_ms);
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
            if let Some(first) = candles.first() {
                if transform.viewport.t_min <= (first.open_time + interval_ms * 20) as f64 {
                    out.need_older_history = true;
                }
            }
        }
    } else if plot_resp.hovered() {
        if let Some(factor) = compute_zoom_factor(scroll_y) {
            let anchor_x = pointer_pos
                .map(|p| p.x)
                .unwrap_or_else(|| plot_rect.center().x);
            transform.zoom_x(anchor_x, factor, interval_ms);
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
            if let Some(first) = candles.first() {
                if transform.viewport.t_min <= (first.open_time + interval_ms * 20) as f64 {
                    out.need_older_history = true;
                }
            }
        }
    }

    let use_magnet = (*magnet_enabled ^ ctrl_held)
        && (*active_tool != ToolKind::Cursor || state.dragging.is_some());
    let snap_dist = if touch_ui { 34.0 } else { 24.0 };
    let mut snapped_ring: Option<Pos2> = None;
    let resolve_anchor = |pos: Pos2, tf: &ChartTransform, ring: &mut Option<Pos2>| -> Anchor {
        if use_magnet {
            if let Some((a, sp)) = snap_to_ohlc(pos, candles, tf, interval_ms, snap_dist) {
                *ring = Some(sp);
                return a;
            }
        }
        Anchor {
            ts_ms: tf.x_to_time(pos.x) as i64,
            price: tf.y_to_price(pos.y).max(1e-9),
        }
    };

    if let Some(p) = pointer_pos {
        if plot_rect.contains(p) && use_magnet {
            let _ = resolve_anchor(p, &transform, &mut snapped_ring);
        }
    }

    // 预取当前活跃的策略盈亏比框（经缓存 O(1)，供点击选中展开详情与感叹号查看原因用；不可删除）
    let active_signal_plans: [Option<SignalTradePlan>; 2] = [
        if smc_config.enabled && smc_config.show_trade_plan && candles.len() >= 12 {
            state
                .smc_cache
                .get_or_compute(candles, smc_config, fvg_config)
                .latest_plan
                .clone()
        } else {
            None
        },
        if pa_config.enabled && pa_config.show_trade_plan && candles.len() >= 10 {
            state
                .pa_cache
                .get_or_compute(candles, pa_config)
                .latest_plan
                .clone()
        } else {
            None
        },
    ];
    if let Some(sel_key) = state.selected_signal_plan {
        let still_exists = active_signal_plans
            .iter()
            .flatten()
            .any(|p| p.key() == sel_key);
        if !still_exists {
            state.selected_signal_plan = None;
            if matches!(state.active_reason, Some(ActiveSignalReason::Plan(k)) if k == sel_key) {
                state.active_reason = None;
            }
        }
    }

    if multi_touch.is_none() {
        if is_selecting_replay {
            if plot_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if plot_resp.dragged() {
                let delta = plot_resp.drag_delta();
                if delta != Vec2::ZERO {
                    transform.pan(delta.x, delta.y);
                    if transform.viewport.auto_fit_y {
                        transform.fit_y_to_candles(candles);
                    }
                    if let Some(first) = candles.first() {
                        if transform.viewport.t_min <= (first.open_time + interval_ms * 20) as f64 {
                            out.need_older_history = true;
                        }
                    }
                }
            }
            if plot_resp.clicked() && !candles.is_empty() {
                if let Some(pos) = plot_resp.interact_pointer_pos() {
                    let target_ts = transform.x_to_time(pos.x) as i64;
                    let idx = match candles.binary_search_by_key(&target_ts, |c| c.open_time) {
                        Ok(i) => i,
                        Err(0) => 0,
                        Err(i) if i >= candles.len() => candles.len() - 1,
                        Err(i) => {
                            if (candles[i].open_time - target_ts).abs()
                                < (target_ts - candles[i - 1].open_time).abs()
                            {
                                i
                            } else {
                                i - 1
                            }
                        }
                    };
                    out.replay_picked_index = Some(idx);
                }
            }
        } else {
            handle_plot_mouse(
                &plot_resp,
                plot_rect,
                symbol,
                tf,
                interval_ms,
                candles,
                default_risk_usdt,
                stay_in_drawing_mode,
                effective_shift,
                raw_pointer_pos,
                pointer_pos,
                primary_pressed,
                primary_released,
                touch_ui,
                positions,
                open_orders,
                &active_signal_plans,
                &mut transform,
                active_tool,
                drawings,
                state,
                &resolve_anchor,
                &mut snapped_ring,
                &mut out,
            );
        }
    }

    *viewport = transform.viewport;

    // Render backgrounds
    let painter = ui.painter();
    painter.rect_filled(plot_rect, 0.0, palette.plot_bg);
    painter.rect_filled(price_axis_rect, 0.0, palette.panel_bg);
    painter.rect_filled(time_axis_rect, 0.0, palette.panel_bg);
    painter.rect_filled(corner_rect, 0.0, palette.panel_bg);

    let plot_painter = painter.with_clip_rect(plot_rect);

    draw_price_grid_and_axis(
        &plot_painter,
        painter,
        plot_rect,
        price_axis_rect,
        &transform,
        show_grid,
        palette,
    );
    draw_time_grid_and_axis(
        &plot_painter,
        painter,
        plot_rect,
        time_axis_rect,
        &transform,
        show_grid,
        palette,
    );

    plot_painter.text(
        plot_rect.center(),
        Align2::CENTER_CENTER,
        format!("{symbol} · {}", tf.as_str()),
        FontId::proportional(38.0),
        palette.watermark,
    );

    let ema_series = if candles.is_empty() {
        let msg = match status {
            ConnectionStatus::Connecting => format!("正在加载 {symbol} 永续合约行情..."),
            ConnectionStatus::Error(_) => {
                "连接失败，请点击右上角「设置 → 网络与代理」配置后重连".to_string()
            }
            _ => format!("暂无 {symbol} K 线数据"),
        };
        plot_painter.text(
            Pos2::new(plot_rect.center().x, plot_rect.center().y + 38.0),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(13.0),
            palette.text_muted,
        );
        Vec::new()
    } else {
        draw_fvg_zones(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            fvg_config,
            &mut state.fvg_cache,
            palette,
        );
        draw_candles_and_volume(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            candle_style,
            candle_colors,
            palette,
        );
        let ema_series = draw_ema_lines(&plot_painter, candles, &transform, ema_config);
        let mut signal_slots: HashMap<(i64, bool), usize> = HashMap::new();
        state.last_signal_hits.clear();
        let reason_open_for_plan = matches!(
            (&state.active_reason, state.selected_signal_plan),
            (Some(ActiveSignalReason::Plan(k)), Some(sel)) if *k == sel
        );
        draw_price_action(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            pa_config,
            &mut state.pa_cache,
            state.selected_signal_plan,
            reason_open_for_plan,
            pointer_pos,
            touch_ui,
            &mut signal_slots,
            &mut state.last_signal_hits,
            palette,
        );
        draw_smc(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            smc_config,
            fvg_config,
            &mut state.smc_cache,
            state.selected_signal_plan,
            reason_open_for_plan,
            pointer_pos,
            touch_ui,
            &mut signal_slots,
            &mut state.last_signal_hits,
            palette,
        );
        ema_series
    };

    // Live price dashed line + right-axis badge + countdown
    if let Some(last) = candles.last() {
        let live_y = transform.price_to_y(last.close);
        let live_color = if last.close >= last.open {
            candle_colors.live_bull
        } else {
            candle_colors.live_bear
        };
        if live_y >= plot_rect.top() && live_y <= plot_rect.bottom() {
            draw_dashed_segment(
                &plot_painter,
                Pos2::new(plot_rect.left(), live_y),
                Pos2::new(plot_rect.right(), live_y),
                Stroke::new(1.0_f32, live_color.linear_multiply(0.8)),
                4.0,
                4.0,
            );
            if is_replay_active {
                draw_price_badge(
                    painter,
                    price_axis_rect,
                    live_y,
                    &format!("{}\n回放", format_price(last.close)),
                    palette.accent,
                    contrast_fg(palette.accent),
                    28.0,
                );
            } else {
                let now_ms = Local::now().timestamp_millis() + server_time_offset_ms;
                let rem_secs = (last.close_time - now_ms).max(0) / 1000;
                let countdown = if rem_secs >= 86_400 {
                    format!("{}d {:02}h", rem_secs / 86_400, (rem_secs % 86_400) / 3600)
                } else if rem_secs >= 3600 {
                    format!(
                        "{:02}:{:02}:{:02}",
                        rem_secs / 3600,
                        (rem_secs % 3600) / 60,
                        rem_secs % 60
                    )
                } else {
                    format!("{:02}:{:02}", rem_secs / 60, rem_secs % 60)
                };
                draw_price_badge(
                    painter,
                    price_axis_rect,
                    live_y,
                    &format!("{}\n{}", format_price(last.close), countdown),
                    live_color,
                    contrast_fg(live_color),
                    28.0,
                );
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
        }
    }

    // Drawings & rubber-band preview (skip while candles are not loaded so viewport is uninitialized)
    if !candles.is_empty() {
        let dragging_id = state.dragging.as_ref().map(|d| d.id);
        for d in &drawings.items {
            if d.is_visible_on(symbol, tf) {
                let is_selected = state.selected_id == Some(d.id);
                let is_hovered = state.hovered_drawing.is_some_and(|(id, _)| id == d.id);
                let hovered_handle = state.hovered_drawing.and_then(|(id, part)| match part {
                    HitPart::Handle(idx) if id == d.id => Some(idx),
                    _ => None,
                });
                let show_live_metrics = dragging_id == Some(d.id);
                draw_single_drawing(
                    &plot_painter,
                    painter,
                    plot_rect,
                    price_axis_rect,
                    d,
                    &transform,
                    interval_ms,
                    is_selected,
                    is_hovered,
                    hovered_handle,
                    show_live_metrics,
                    touch_ui,
                    palette,
                );
            }
        }
    }

    // 水平线工具就绪时的轻量虚线预览（桌面端悬停即可先看准价格再落点）
    if !candles.is_empty()
        && *active_tool == ToolKind::HorizontalLine
        && state.placing.is_none()
        && !touch_ui
    {
        if let Some(pos) = pointer_pos.filter(|p| plot_rect.contains(*p)) {
            let preview_anchor = resolve_anchor(pos, &transform, &mut snapped_ring);
            let preview_col = state
                .last_line_style
                .as_ref()
                .map(DrawingStyle::color32)
                .unwrap_or_else(|| Color32::from_rgb(255, 193, 7));
            draw_hline_hover_preview(
                &plot_painter,
                painter,
                plot_rect,
                price_axis_rect,
                preview_anchor.price,
                &transform,
                preview_col,
            );
        }
    }

    if let (Some(placing), Some(pos)) = (&state.placing, pointer_pos) {
        let clamped = clamp_pos_to_rect(pos, plot_rect);
        let end = resolve_anchor(clamped, &transform, &mut snapped_ring);
        let drag_commit_px = drag_commit_threshold(placing.tool, touch_ui);
        let is_drag =
            raw_pointer_pos.is_some_and(|rp| rp.distance(placing.press_screen) >= drag_commit_px);
        let (preview_kind, preview_style) = build_drawing_from_gesture(
            placing.tool,
            placing.start,
            end,
            is_drag,
            effective_shift,
            &transform,
            interval_ms,
            default_risk_usdt,
            state.last_line_style.as_ref(),
        );
        let preview = Drawing {
            id: 0,
            symbol: String::new(),
            kind: preview_kind,
            style: preview_style,
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        draw_single_drawing(
            &plot_painter,
            painter,
            plot_rect,
            price_axis_rect,
            &preview,
            &transform,
            interval_ms,
            true,
            false,
            None,
            true,
            touch_ui,
            palette,
        );
    }

    draw_exchange_overlays(
        &plot_painter,
        painter,
        plot_rect,
        price_axis_rect,
        symbol,
        positions,
        open_orders,
        state.dragging_order.as_ref(),
        &transform,
        palette,
    );

    if let Some((start, end)) = state.measure {
        draw_measure_overlay(&plot_painter, start, end, &transform, interval_ms, palette);
    }

    if let Some(ring_pos) = snapped_ring {
        plot_painter.circle_stroke(ring_pos, 5.5, Stroke::new(1.5_f32, palette.magnet_ring));
    }

    // Guide line from finger to lifted anchor point during precision touch drawing/editing
    if should_lift_touch {
        if let (Some(raw_p), Some(lifted_p)) = (raw_pointer_pos, pointer_pos) {
            if plot_rect.contains(lifted_p) {
                draw_dashed_segment(
                    &plot_painter,
                    raw_p,
                    lifted_p,
                    Stroke::new(1.0_f32, palette.accent.linear_multiply(0.55)),
                    3.0,
                    3.0,
                );
                plot_painter.circle_stroke(lifted_p, 4.0, Stroke::new(1.5_f32, palette.accent));
            }
        }
    }

    // Replay cut-point preview (vertical dashed line + right-side dim mask)
    if is_selecting_replay && !candles.is_empty() {
        let preview_pos = pointer_pos
            .filter(|p| plot_rect.contains(*p))
            .unwrap_or_else(|| plot_rect.center());
        let hover_ts = transform.x_to_time(preview_pos.x) as i64;
        if let Some(c) = find_nearest_candle(candles, hover_ts) {
            let cut_x = transform
                .time_to_x(c.open_time as f64)
                .clamp(plot_rect.left(), plot_rect.right());
            let is_dark = palette.plot_bg.r() < 128;
            let dim_rect = Rect::from_min_max(Pos2::new(cut_x, plot_rect.top()), plot_rect.max);
            plot_painter.rect_filled(
                dim_rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 105 } else { 42 }),
            );
            draw_dashed_segment(
                &plot_painter,
                Pos2::new(cut_x, plot_rect.top()),
                Pos2::new(cut_x, plot_rect.bottom()),
                Stroke::new(1.8_f32, palette.accent),
                5.0,
                4.0,
            );
            let lbl_g = plot_painter.layout_no_wrap(
                "从此处开始回放".to_string(),
                FontId::proportional(11.0),
                contrast_fg(palette.accent),
            );
            let badge_sz = lbl_g.size() + Vec2::new(12.0, 6.0);
            let bx = (cut_x - badge_sz.x * 0.5)
                .clamp(plot_rect.left() + 6.0, plot_rect.right() - badge_sz.x - 6.0);
            let badge_r = Rect::from_min_size(Pos2::new(bx, plot_rect.top() + 8.0), badge_sz);
            plot_painter.rect_filled(badge_r, egui::Rounding::same(5.0), palette.accent);
            plot_painter.galley(
                badge_r.center() - lbl_g.size() * 0.5,
                lbl_g,
                contrast_fg(palette.accent),
            );
            draw_time_badge(painter, time_axis_rect, cut_x, c.open_time, palette);
        }
    }

    // Crosshair & Top-left OHLC HUD
    let mut hud_candle = candles.last().copied();
    if let Some(pos) = pointer_pos {
        if plot_rect.contains(pos) && !is_selecting_replay {
            let hover_ts = transform.x_to_time(pos.x) as i64;
            let (cross_x, cross_ts) = if let Some(c) = find_nearest_candle(candles, hover_ts) {
                hud_candle = Some(c);
                (transform.time_to_x(c.open_time as f64), c.open_time)
            } else {
                (pos.x, hover_ts)
            };
            let cross_stroke = Stroke::new(1.0_f32, palette.crosshair);
            draw_dashed_segment(
                &plot_painter,
                Pos2::new(cross_x, plot_rect.top()),
                Pos2::new(cross_x, plot_rect.bottom()),
                cross_stroke,
                4.0,
                4.0,
            );
            draw_dashed_segment(
                &plot_painter,
                Pos2::new(plot_rect.left(), pos.y),
                Pos2::new(plot_rect.right(), pos.y),
                cross_stroke,
                4.0,
                4.0,
            );
            draw_price_badge(
                painter,
                price_axis_rect,
                pos.y,
                &format_price(transform.y_to_price(pos.y)),
                palette.crosshair_badge_bg,
                palette.crosshair_badge_fg,
                18.0,
            );
            draw_time_badge(painter, time_axis_rect, cross_x, cross_ts, palette);
        }
    }

    let hud_rect = draw_ohlc_hud(
        &plot_painter,
        plot_rect,
        symbol,
        tf,
        hud_candle,
        is_replay_active,
        candle_colors,
        palette,
    );
    draw_ema_hud(
        &plot_painter,
        Pos2::new(hud_rect.left(), hud_rect.bottom() + 4.0),
        candles,
        hud_candle,
        &ema_series,
        palette,
    );

    let border_stroke = Stroke::new(1.0_f32, palette.border);
    painter.line_segment(
        [
            Pos2::new(plot_rect.right(), total_rect.top()),
            Pos2::new(plot_rect.right(), total_rect.bottom()),
        ],
        border_stroke,
    );
    painter.line_segment(
        [
            Pos2::new(total_rect.left(), plot_rect.bottom()),
            Pos2::new(total_rect.right(), plot_rect.bottom()),
        ],
        border_stroke,
    );

    // Draw corner A / L buttons (TradingView classic style)
    for (rect, label, active, hovered) in [
        (
            auto_rect,
            "A",
            transform.viewport.auto_fit_y,
            auto_btn_resp.hovered(),
        ),
        (
            log_rect,
            "L",
            transform.viewport.log_scale,
            log_btn_resp.hovered(),
        ),
    ] {
        let bg = if active {
            palette.active_fill
        } else if hovered {
            palette.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, egui::Rounding::same(3.0), bg);
        }
        let fg = if active {
            palette.active_text
        } else if hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.5),
            fg,
        );
    }

    if let Some(edit_id) = state.edit_popup_id {
        if render_drawing_popup(
            ui.ctx(),
            edit_id,
            state.edit_popup_pos,
            state.edit_popup_ts_ms,
            drawings,
            &mut state.last_line_style,
            palette,
            &mut out,
        ) {
            state.edit_popup_id = None;
            if drawings.get(edit_id).is_none() {
                state.selected_id = None;
            }
        }
    }

    if !candles.is_empty() && !is_selecting_replay {
        out.touch_bottom_bar_visible = render_drawing_bars(
            ui.ctx(),
            plot_rect,
            symbol,
            tf,
            interval_ms,
            &transform,
            active_tool,
            stay_in_drawing_mode,
            touch_ui,
            drawings,
            state,
            palette,
            &mut out,
        );
    }

    // 渲染信号原因解释浮窗（来自盈亏比框右上角「!」按钮或点击单个 PA / ICT 信号标签）
    let resolved_reason: Option<(bool, &'static str, Pos2, Arc<SignalReason>)> =
        match &state.active_reason {
            Some(ActiveSignalReason::Plan(key)) => active_signal_plans
                .iter()
                .flatten()
                .find(|p| p.key() == *key)
                .map(|p| {
                    let anchor = p
                        .info_btn_rect(plot_rect, &transform, interval_ms, touch_ui)
                        .map(|r| r.center())
                        .unwrap_or_else(|| plot_rect.center());
                    (p.is_long, p.strategy_badge, anchor, Arc::clone(&p.reason))
                }),
            Some(ActiveSignalReason::Pill {
                is_long,
                badge,
                signal_time,
                anchor_pos,
                reason,
            }) => {
                let live_pos = state
                    .last_signal_hits
                    .iter()
                    .find(|h| {
                        h.signal_time == *signal_time && h.badge == *badge && h.is_long == *is_long
                    })
                    .map(|h| h.rect.center())
                    .unwrap_or(*anchor_pos);
                Some((*is_long, *badge, live_pos, Arc::clone(reason)))
            }
            None => None,
        };
    if let Some((is_long, badge, anchor_pos, reason)) = resolved_reason {
        match render_signal_reason_popover(ui.ctx(), anchor_pos, is_long, badge, &reason, palette) {
            SignalReasonAction::None => {}
            SignalReasonAction::Close => {
                state.active_reason = None;
            }
            SignalReasonAction::OpenGlossary(term_id) => {
                out.open_glossary_term = Some(term_id);
                state.active_reason = None;
            }
        }
    } else if state.active_reason.is_some() {
        state.active_reason = None;
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn handle_shortcuts(
    ctx: &egui::Context,
    candles: &[Candle],
    interval_ms: i64,
    transform: &mut ChartTransform,
    active_tool: &mut ToolKind,
    magnet_enabled: &mut bool,
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
    out: &mut ChartRenderOutput,
) {
    if ctx.wants_keyboard_input() {
        return;
    }
    let (esc, del, undo, redo, toggle_m, toggle_l, reset_r, tool_key) = ctx.input(|i| {
        let ctrl = i.modifiers.ctrl || i.modifiers.command;
        let shift = i.modifiers.shift;
        let tool = [
            (egui::Key::Num1, ToolKind::Cursor),
            (egui::Key::Num2, ToolKind::HorizontalLine),
            (egui::Key::Num3, ToolKind::TrendLine),
            (egui::Key::Num4, ToolKind::Rectangle),
            (egui::Key::Num5, ToolKind::LongPosition),
            (egui::Key::Num6, ToolKind::ShortPosition),
        ]
        .into_iter()
        .find_map(|(k, t)| i.key_pressed(k).then_some(t));
        (
            i.key_pressed(egui::Key::Escape),
            i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
            ctrl && !shift && i.key_pressed(egui::Key::Z),
            (ctrl && i.key_pressed(egui::Key::Y)) || (ctrl && shift && i.key_pressed(egui::Key::Z)),
            i.key_pressed(egui::Key::M),
            i.key_pressed(egui::Key::L),
            i.key_pressed(egui::Key::R),
            tool,
        )
    });

    if esc {
        state.cancel_placing();
        state.measure = None;
        state.selected_id = None;
        state.selected_signal_plan = None;
        state.active_reason = None;
        state.edit_popup_id = None;
        *active_tool = ToolKind::Cursor;
    }
    if del {
        if let Some(id) = state.selected_id.take() {
            if drawings.remove(id) {
                out.drawings_dirty = true;
            }
            if state.edit_popup_id == Some(id) {
                state.edit_popup_id = None;
            }
        }
    }
    if undo && drawings.undo() {
        out.drawings_dirty = true;
    }
    if redo && drawings.redo() {
        out.drawings_dirty = true;
    }
    if toggle_m {
        *magnet_enabled = !*magnet_enabled;
        out.config_dirty = true;
    }
    if toggle_l {
        transform.set_log_scale(!transform.viewport.log_scale);
        if transform.viewport.auto_fit_y {
            transform.fit_y_to_candles(candles);
        }
        out.config_dirty = true;
    }
    if reset_r {
        transform.reset_view(candles, interval_ms);
    }
    if let Some(t) = tool_key {
        *active_tool = t;
        state.cancel_placing();
    }
}

fn clamp_pos_to_rect(pos: Pos2, rect: Rect) -> Pos2 {
    Pos2::new(
        pos.x.clamp(rect.left(), rect.right()),
        pos.y.clamp(rect.top(), rect.bottom()),
    )
}

fn drag_commit_threshold(tool: ToolKind, touch_ui: bool) -> f32 {
    let is_two_point = matches!(
        tool,
        ToolKind::TrendLine | ToolKind::Rectangle | ToolKind::Measure
    );
    if is_two_point {
        if touch_ui {
            22.0
        } else {
            16.0
        }
    } else if touch_ui {
        10.0
    } else {
        6.0
    }
}

#[allow(clippy::too_many_arguments)]
fn build_drawing_from_gesture(
    tool: ToolKind,
    start: Anchor,
    mut end: Anchor,
    is_drag: bool,
    shift_held: bool,
    transform: &ChartTransform,
    interval_ms: i64,
    default_risk_usdt: f64,
    remembered_style: Option<&DrawingStyle>,
) -> (DrawingKind, DrawingStyle) {
    match tool {
        ToolKind::HorizontalLine => (
            DrawingKind::HorizontalLine {
                price: if is_drag { end.price } else { start.price },
                start_ts_ms: None,
            },
            remembered_style.cloned().unwrap_or_else(|| DrawingStyle {
                color: [255, 193, 7, 255],
                ..Default::default()
            }),
        ),
        ToolKind::TrendLine => {
            if shift_held {
                end.price = start.price;
            }
            (
                DrawingKind::TrendLine {
                    start,
                    end,
                    extend_right: false,
                },
                remembered_style.cloned().unwrap_or_default(),
            )
        }
        ToolKind::LongPosition | ToolKind::ShortPosition => {
            let is_long = tool == ToolKind::LongPosition;
            let (stop_price, target_price, end_ts_ms) = if is_drag {
                let min_dist = (start.price * 0.001).max(1e-9);
                let delta = end.price - start.price;
                let (sl, tp) = if is_long {
                    if delta >= min_dist {
                        ((start.price - delta * 0.5).max(1e-9), end.price)
                    } else if delta <= -min_dist {
                        (end.price.max(1e-9), start.price + (-delta) * 2.0)
                    } else {
                        let span = (transform.viewport.p_max - transform.viewport.p_min).max(1e-6);
                        let sl_dist = (span * 0.08).max(start.price * 0.005);
                        (
                            (start.price - sl_dist).max(1e-9),
                            start.price + sl_dist * 2.0,
                        )
                    }
                } else if delta <= -min_dist {
                    (start.price + (-delta) * 0.5, end.price.max(1e-9))
                } else if delta >= min_dist {
                    (end.price, (start.price - delta * 2.0).max(1e-9))
                } else {
                    let span = (transform.viewport.p_max - transform.viewport.p_min).max(1e-6);
                    let sl_dist = (span * 0.08).max(start.price * 0.005);
                    (
                        start.price + sl_dist,
                        (start.price - sl_dist * 2.0).max(1e-9),
                    )
                };
                let width = (end.ts_ms - start.ts_ms).abs().max(interval_ms * 4);
                (sl, tp, start.ts_ms + width)
            } else {
                let span = (transform.viewport.p_max - transform.viewport.p_min).max(1e-6);
                let sl_dist = (span * 0.08).max(start.price * 0.005);
                let tp_dist = sl_dist * 2.0;
                let (sl, tp) = if is_long {
                    ((start.price - sl_dist).max(1e-9), start.price + tp_dist)
                } else {
                    (start.price + sl_dist, (start.price - tp_dist).max(1e-9))
                };
                (sl, tp, start.ts_ms + interval_ms * 18)
            };
            (
                DrawingKind::PositionBox {
                    is_long,
                    entry: start,
                    stop_price,
                    target_price,
                    end_ts_ms,
                    risk_usdt: default_risk_usdt,
                },
                DrawingStyle::default(),
            )
        }
        _ => (
            DrawingKind::Rectangle {
                start,
                end,
                show_midline: true,
            },
            remembered_style.cloned().unwrap_or_default(),
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_plot_mouse(
    plot_resp: &egui::Response,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    interval_ms: i64,
    candles: &[Candle],
    default_risk_usdt: f64,
    stay_in_drawing_mode: bool,
    shift_held: bool,
    raw_pointer_pos: Option<Pos2>,
    pointer_pos: Option<Pos2>,
    primary_pressed: bool,
    primary_released: bool,
    touch_ui: bool,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    signal_plans: &[Option<SignalTradePlan>],
    transform: &mut ChartTransform,
    active_tool: &mut ToolKind,
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
    resolve_anchor: &impl Fn(Pos2, &ChartTransform, &mut Option<Pos2>) -> Anchor,
    snapped_ring: &mut Option<Pos2>,
    out: &mut ChartRenderOutput,
) {
    if candles.is_empty() {
        return;
    }

    let mut just_finished_placing = false;

    if plot_resp.secondary_clicked() {
        if state.placing.is_some() || state.measuring_active || *active_tool != ToolKind::Cursor {
            state.cancel_placing();
            *active_tool = ToolKind::Cursor;
        } else if let Some(pos) = plot_resp.interact_pointer_pos() {
            if let Some((id, _)) =
                hit_test_topmost(drawings, symbol, tf, pos, transform, state.selected_id)
            {
                state.selected_id = Some(id);
                state.selected_signal_plan = None;
                state.active_reason = None;
                state.edit_popup_id = Some(id);
                state.edit_popup_pos = pos;
                state.edit_popup_ts_ms = transform.x_to_time(pos.x) as i64;
            } else {
                state.edit_popup_id = None;
            }
        }
    }

    // TradingView-style drawing: press immediately starts, drag previews, release commits;
    // short click on TrendLine/Rectangle/Measure transitions into click-move-click mode.
    if *active_tool != ToolKind::Cursor {
        state.hovered_drawing = None;
        if primary_pressed && plot_resp.is_pointer_button_down_on() {
            if let (Some(raw_pos), Some(draw_pos)) = (raw_pointer_pos, pointer_pos) {
                if plot_rect.contains(raw_pos) {
                    let anchor = resolve_anchor(
                        clamp_pos_to_rect(draw_pos, plot_rect),
                        transform,
                        snapped_ring,
                    );
                    if *active_tool == ToolKind::Measure {
                        if state.measuring_active && state.measure_awaiting_second {
                            state.measure_press_pos = None;
                        } else {
                            state.measure = Some((anchor, anchor));
                            state.measuring_active = true;
                            state.measure_awaiting_second = false;
                            state.measure_press_pos = Some(raw_pos);
                        }
                    } else if let Some(ref mut placing) = state.placing {
                        if placing.mode == PlacingMode::AwaitSecondClick {
                            placing.mode = PlacingMode::SecondPress;
                        }
                    } else {
                        state.edit_popup_id = None;
                        state.active_reason = None;
                        state.placing = Some(PlacingState {
                            tool: *active_tool,
                            start: anchor,
                            press_screen: raw_pos,
                            mode: PlacingMode::InitialPress,
                        });
                    }
                }
            }
        }

        if primary_released {
            if let Some(mut placing) = state.placing.take() {
                let raw_pos = raw_pointer_pos.or_else(|| plot_resp.interact_pointer_pos());
                let draw_pos = pointer_pos
                    .or(raw_pos)
                    .map(|p| clamp_pos_to_rect(p, plot_rect));
                let drag_commit_px = drag_commit_threshold(placing.tool, touch_ui);
                match placing.mode {
                    PlacingMode::SecondPress => {
                        if let Some(pos) = draw_pos {
                            let end = resolve_anchor(pos, transform, snapped_ring);
                            let (kind, style) = build_drawing_from_gesture(
                                placing.tool,
                                placing.start,
                                end,
                                true,
                                shift_held,
                                transform,
                                interval_ms,
                                default_risk_usdt,
                                state.last_line_style.as_ref(),
                            );
                            let id = drawings.add(symbol, kind, style);
                            state.selected_id = Some(id);
                            out.drawings_dirty = true;
                        }
                        if !stay_in_drawing_mode {
                            *active_tool = ToolKind::Cursor;
                        }
                        just_finished_placing = true;
                    }
                    PlacingMode::InitialPress => {
                        let moved = raw_pos
                            .is_some_and(|rp| rp.distance(placing.press_screen) >= drag_commit_px);
                        let is_two_point =
                            matches!(placing.tool, ToolKind::TrendLine | ToolKind::Rectangle);
                        if moved || !is_two_point {
                            let end = draw_pos
                                .map(|p| resolve_anchor(p, transform, snapped_ring))
                                .unwrap_or(placing.start);
                            let (kind, style) = build_drawing_from_gesture(
                                placing.tool,
                                placing.start,
                                end,
                                moved,
                                shift_held,
                                transform,
                                interval_ms,
                                default_risk_usdt,
                                state.last_line_style.as_ref(),
                            );
                            let id = drawings.add(symbol, kind, style);
                            state.selected_id = Some(id);
                            if !stay_in_drawing_mode {
                                *active_tool = ToolKind::Cursor;
                            }
                            just_finished_placing = true;
                            out.drawings_dirty = true;
                        } else {
                            placing.mode = PlacingMode::AwaitSecondClick;
                            state.placing = Some(placing);
                        }
                    }
                    PlacingMode::AwaitSecondClick => {
                        state.placing = Some(placing);
                    }
                }
            } else if *active_tool == ToolKind::Measure && state.measuring_active {
                let raw_pos = raw_pointer_pos.or_else(|| plot_resp.interact_pointer_pos());
                let drag_commit_px = drag_commit_threshold(ToolKind::Measure, touch_ui);
                let moved = match (state.measure_press_pos, raw_pos) {
                    (Some(start_p), Some(cur_p)) => cur_p.distance(start_p) >= drag_commit_px,
                    _ => false,
                };
                if moved || state.measure_awaiting_second {
                    if let (Some((start, _)), Some(pos)) = (state.measure, pointer_pos) {
                        let end = resolve_anchor(
                            clamp_pos_to_rect(pos, plot_rect),
                            transform,
                            snapped_ring,
                        );
                        state.measure = Some((start, end));
                    }
                    state.measuring_active = false;
                    state.measure_awaiting_second = false;
                    state.measure_press_pos = None;
                    just_finished_placing = true;
                } else {
                    state.measure_awaiting_second = true;
                }
            }
        }
    }

    if plot_resp.double_clicked() && *active_tool == ToolKind::Cursor {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            if let Some((id, _)) =
                hit_test_topmost(drawings, symbol, tf, pos, transform, state.selected_id)
            {
                state.selected_id = Some(id);
                state.selected_signal_plan = None;
                state.active_reason = None;
                state.edit_popup_id = Some(id);
                state.edit_popup_pos = pos;
                state.edit_popup_ts_ms = transform.x_to_time(pos.x) as i64;
            } else if state.selected_id.is_none() && state.selected_signal_plan.is_none() {
                transform.reset_view(candles, interval_ms);
            }
        }
    }

    if plot_resp.clicked() && *active_tool == ToolKind::Cursor && !just_finished_placing {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            state.edit_popup_id = None;
            if let Some(act) =
                hit_test_trade_buttons(symbol, positions, open_orders, pos, plot_rect, transform)
            {
                out.trade_action = Some(act);
                return;
            }
            state.measure = None;

            // 1. 优先检测已选中信号盈亏比框右上角的「!」原因按钮
            if let Some(sel_key) = state.selected_signal_plan {
                if let Some(plan) = signal_plans.iter().flatten().find(|p| p.key() == sel_key) {
                    if plan.hit_test_info_btn(pos, plot_rect, transform, interval_ms, touch_ui) {
                        state.active_reason = match state.active_reason {
                            Some(ActiveSignalReason::Plan(k)) if k == sel_key => None,
                            _ => Some(ActiveSignalReason::Plan(sel_key)),
                        };
                        return;
                    }
                }
            }

            // 2. 检测手动画线选中
            if let Some((id, _)) =
                hit_test_topmost(drawings, symbol, tf, pos, transform, state.selected_id)
            {
                state.selected_id = Some(id);
                state.selected_signal_plan = None;
                state.active_reason = None;
                return;
            }

            // 3. 检测点击单个 PA / ICT 信号胶囊，直接弹出对应信号原因卡片
            let pill_expand = if touch_ui { 6.0 } else { 2.0 };
            if let Some(hit) = state
                .last_signal_hits
                .iter()
                .rev()
                .find(|h| h.rect.expand(pill_expand).contains(pos))
            {
                state.selected_id = None;
                let same_open = matches!(
                    &state.active_reason,
                    Some(ActiveSignalReason::Pill {
                        signal_time,
                        badge,
                        is_long,
                        ..
                    }) if *signal_time == hit.signal_time
                        && *badge == hit.badge
                        && *is_long == hit.is_long
                );
                state.active_reason = if same_open {
                    None
                } else {
                    Some(ActiveSignalReason::Pill {
                        is_long: hit.is_long,
                        badge: hit.badge,
                        signal_time: hit.signal_time,
                        anchor_pos: hit.rect.center(),
                        reason: Arc::clone(&hit.reason),
                    })
                };
                return;
            }

            // 4. 检测信号盈亏比框点击选中/取消选中
            state.selected_id = None;
            let hit_plan = signal_plans
                .iter()
                .flatten()
                .find(|p| p.hit_test(pos, plot_rect, transform, interval_ms, touch_ui))
                .map(|p| p.key());
            state.selected_signal_plan = match hit_plan {
                Some(key) if state.selected_signal_plan == Some(key) => {
                    state.active_reason = None;
                    None
                }
                Some(key) => {
                    if !matches!(state.active_reason, Some(ActiveSignalReason::Plan(k)) if k == key)
                    {
                        state.active_reason = None;
                    }
                    Some(key)
                }
                None => {
                    state.active_reason = None;
                    None
                }
            };
        }
    }

    // Hover state & cursor feedback for drawings, active tools, signal pills & info `!` button
    state.hovered_drawing = None;
    if plot_resp.hovered() {
        if *active_tool != ToolKind::Cursor {
            plot_resp.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        } else if state.dragging.is_some() {
            plot_resp.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if state.dragging_order.is_some() {
            plot_resp
                .ctx
                .set_cursor_icon(egui::CursorIcon::ResizeVertical);
        } else if let Some(pos) = pointer_pos {
            let over_info_btn = state.selected_signal_plan.is_some_and(|sel_key| {
                signal_plans
                    .iter()
                    .flatten()
                    .find(|p| p.key() == sel_key)
                    .is_some_and(|p| {
                        p.hit_test_info_btn(pos, plot_rect, transform, interval_ms, touch_ui)
                    })
            });
            if over_info_btn {
                plot_resp
                    .ctx
                    .set_cursor_icon(egui::CursorIcon::PointingHand);
            } else if let Some((id, part)) =
                hit_test_topmost(drawings, symbol, tf, pos, transform, state.selected_id)
            {
                state.hovered_drawing = Some((id, part));
                let is_selected = state.selected_id == Some(id);
                let drawing_ref = drawings.get(id);
                let is_locked = drawing_ref.is_some_and(|d| d.locked);
                let can_direct_drag = !touch_ui
                    && !is_locked
                    && drawing_ref.is_some_and(|d| d.hit_priority(part, pos, transform) >= 2);
                if (is_selected && !is_locked) || can_direct_drag {
                    let icon = match part {
                        HitPart::Handle(_) => egui::CursorIcon::Grab,
                        HitPart::Body => egui::CursorIcon::Move,
                    };
                    plot_resp.ctx.set_cursor_icon(icon);
                } else {
                    plot_resp
                        .ctx
                        .set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            } else if hit_test_order_line(symbol, open_orders, pos, plot_rect, transform).is_some()
            {
                plot_resp
                    .ctx
                    .set_cursor_icon(egui::CursorIcon::ResizeVertical);
            } else if state
                .last_signal_hits
                .iter()
                .any(|h| h.rect.expand(2.0).contains(pos))
                || signal_plans
                    .iter()
                    .flatten()
                    .any(|p| p.hit_test(pos, plot_rect, transform, interval_ms, touch_ui))
            {
                plot_resp
                    .ctx
                    .set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    if plot_resp.drag_started() && *active_tool == ToolKind::Cursor {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            if shift_held {
                let anchor = resolve_anchor(pos, transform, snapped_ring);
                state.measure = Some((anchor, anchor));
                state.measuring_active = true;
            } else {
                // 优先拖拽当前已选中的画线；桌面端支持直接拖拽控制点/线条/边框，一步选中并拖动
                let mut drag_target: Option<(u64, HitPart)> = None;
                if let Some(sel_id) = state.selected_id {
                    if let Some(d) = drawings
                        .get(sel_id)
                        .filter(|d| !d.locked && d.is_visible_on(symbol, tf))
                    {
                        if let Some(part) = d.hit_test(pos, transform) {
                            drag_target = Some((sel_id, part));
                        }
                    }
                }
                if drag_target.is_none() && !touch_ui {
                    if let Some((id, part)) =
                        hit_test_topmost(drawings, symbol, tf, pos, transform, state.selected_id)
                    {
                        if let Some(d) = drawings
                            .get(id)
                            .filter(|d| !d.locked && d.hit_priority(part, pos, transform) >= 2)
                        {
                            let _ = d;
                            state.selected_id = Some(id);
                            state.selected_signal_plan = None;
                            state.active_reason = None;
                            drag_target = Some((id, part));
                        }
                    }
                }
                if let Some((id, part)) = drag_target {
                    if let Some(d) = drawings.get(id) {
                        state.dragging = Some(DragState {
                            id,
                            part,
                            initial: d.clone(),
                            start_anchor: Anchor {
                                ts_ms: transform.x_to_time(pos.x) as i64,
                                price: transform.y_to_price(pos.y).max(1e-9),
                            },
                            pushed_undo: false,
                        });
                    }
                }
                if state.dragging.is_none() {
                    if let Some(ord) =
                        hit_test_order_line(symbol, open_orders, pos, plot_rect, transform)
                    {
                        state.dragging_order = Some((ord.clone(), ord.display_price()));
                    }
                }
            }
        }
    }

    if plot_resp.dragged() {
        if state.measuring_active {
            if let (Some((start, _)), Some(pos)) = (state.measure, pointer_pos) {
                state.measure = Some((
                    start,
                    resolve_anchor(clamp_pos_to_rect(pos, plot_rect), transform, snapped_ring),
                ));
            }
        } else if let Some(drag) = &mut state.dragging {
            if let Some(pos) = pointer_pos {
                if !drag.pushed_undo {
                    drawings.push_undo_snapshot();
                    drag.pushed_undo = true;
                }
                let is_hline = matches!(drag.initial.kind, DrawingKind::HorizontalLine { .. });
                let anchor = match drag.part {
                    HitPart::Handle(_) => resolve_anchor(pos, transform, snapped_ring),
                    HitPart::Body if is_hline => resolve_anchor(pos, transform, snapped_ring),
                    HitPart::Body => Anchor {
                        ts_ms: transform.x_to_time(pos.x) as i64,
                        price: transform.y_to_price(pos.y).max(1e-9),
                    },
                };
                let mut updated = drag.initial.clone();
                match drag.part {
                    HitPart::Handle(idx) => {
                        updated.move_handle(idx, anchor, shift_held, transform.viewport.log_scale)
                    }
                    HitPart::Body if is_hline => {
                        if let DrawingKind::HorizontalLine {
                            ref mut price,
                            ref mut start_ts_ms,
                        } = updated.kind
                        {
                            *price = anchor.price.max(1e-9);
                            if let Some(ts) = start_ts_ms {
                                *ts += anchor.ts_ms - drag.start_anchor.ts_ms;
                            }
                        }
                    }
                    HitPart::Body => updated.translate(
                        anchor.ts_ms - drag.start_anchor.ts_ms,
                        drag.start_anchor.price,
                        anchor.price,
                        transform.viewport.log_scale,
                    ),
                }
                if let Some(target) = drawings.get_mut(drag.id) {
                    *target = updated;
                }
            }
        } else if let Some((_, ref mut preview_price)) = state.dragging_order {
            if let Some(pos) = pointer_pos {
                *preview_price = transform.y_to_price(pos.y).max(1e-9);
            }
        } else if *active_tool == ToolKind::Cursor {
            let delta = plot_resp.drag_delta();
            if delta != Vec2::ZERO {
                transform.pan(delta.x, delta.y);
                if transform.viewport.auto_fit_y {
                    transform.fit_y_to_candles(candles);
                }
                if let Some(first) = candles.first() {
                    if transform.viewport.t_min <= (first.open_time + interval_ms * 20) as f64 {
                        out.need_older_history = true;
                    }
                }
            }
        }
    }

    if plot_resp.drag_stopped() {
        if state.measuring_active && *active_tool == ToolKind::Cursor {
            state.measuring_active = false;
        }
        if let Some(drag) = state.dragging.take() {
            if drag.pushed_undo {
                out.drawings_dirty = true;
            }
        }
        if let Some((order, new_price)) = state.dragging_order.take() {
            if (new_price - order.display_price()).abs() > 1e-9 {
                out.trade_action = Some(ChartTradeAction::ModifyOrder { order, new_price });
            }
        }
    }

    if state.measuring_active && *active_tool == ToolKind::Measure {
        if let (Some((start, _)), Some(pos)) = (state.measure, pointer_pos) {
            state.measure = Some((
                start,
                resolve_anchor(clamp_pos_to_rect(pos, plot_rect), transform, snapped_ring),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_drawing_bars(
    ctx: &egui::Context,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    interval_ms: i64,
    transform: &ChartTransform,
    active_tool: &mut ToolKind,
    stay_in_drawing_mode: bool,
    touch_ui: bool,
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
    palette: &ThemePalette,
    out: &mut ChartRenderOutput,
) -> bool {
    let pill_frame = egui::Frame::none()
        .fill(palette.panel_bg.linear_multiply(0.96))
        .stroke(Stroke::new(1.0_f32, palette.border_strong))
        .rounding(egui::Rounding::same(9.0))
        .inner_margin(egui::Margin::symmetric(10.0, 5.0));

    if *active_tool != ToolKind::Cursor {
        let hint = if touch_ui {
            match *active_tool {
                ToolKind::HorizontalLine => "水平线：点击或拖动放置",
                ToolKind::TrendLine => "趋势线：按住拖动或点两点",
                ToolKind::Rectangle => "矩形：按住拖动或点两点",
                ToolKind::LongPosition => "做多仓位盒：点击或拖动绘制",
                ToolKind::ShortPosition => "做空仓位盒：点击或拖动绘制",
                ToolKind::Measure => "测距尺：按住拖动或点两点",
                ToolKind::Cursor => "",
            }
        } else {
            match *active_tool {
                ToolKind::HorizontalLine => "水平线 · 点击放置 · 右键/Esc 退出",
                ToolKind::TrendLine => "趋势线 · 拖动或两点放置 · Shift 水平 · 右键/Esc 退出",
                ToolKind::Rectangle => "矩形 · 拖动或两点放置 · 右键/Esc 退出",
                ToolKind::LongPosition => "做多仓位盒 · 点击或拖动放置 · 右键/Esc 退出",
                ToolKind::ShortPosition => "做空仓位盒 · 点击或拖动放置 · 右键/Esc 退出",
                ToolKind::Measure => "测距尺 · 拖动或两点测距 · Esc 退出",
                ToolKind::Cursor => "",
            }
        };
        let top_y = plot_rect.top() + if touch_ui { 8.0 } else { 34.0 };
        egui::Area::new(egui::Id::new("drawing_tool_hint_bar"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(plot_rect.center().x, top_y))
            .show(ctx, |ui| {
                pill_frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        ui.label(
                            egui::RichText::new(hint)
                                .size(11.5)
                                .color(palette.text_primary),
                        );
                        if stay_in_drawing_mode {
                            egui::Frame::none()
                                .fill(palette.active_fill)
                                .rounding(egui::Rounding::same(4.0))
                                .inner_margin(egui::Margin::symmetric(5.0, 1.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("连续")
                                            .size(10.5)
                                            .strong()
                                            .color(palette.active_text),
                                    );
                                });
                        }
                        if touch_ui && *active_tool == ToolKind::TrendLine {
                            let resp = ui.add(
                                egui::Button::new(egui::RichText::new("水平锁").size(11.0).color(
                                    if state.horizontal_lock {
                                        palette.active_text
                                    } else {
                                        palette.text_secondary
                                    },
                                ))
                                .fill(if state.horizontal_lock {
                                    palette.active_fill
                                } else {
                                    palette.surface_bg
                                })
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if resp.clicked() {
                                state.horizontal_lock = !state.horizontal_lock;
                            }
                        }
                        let exit_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new("退出")
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            )
                            .fill(palette.surface_bg)
                            .rounding(egui::Rounding::same(5.0)),
                        );
                        if exit_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if exit_resp.clicked() {
                            *active_tool = ToolKind::Cursor;
                            state.cancel_placing();
                        }
                    });
                });
            });
        return false;
    }

    let Some(sel_id) = state.selected_id else {
        return false;
    };
    if state.edit_popup_id.is_some() {
        return false;
    }
    let Some(sel_snapshot) = drawings
        .get(sel_id)
        .filter(|d| d.is_visible_on(symbol, tf))
        .cloned()
    else {
        return false;
    };

    let cur_color = sel_snapshot.style.color;
    let cur_width = sel_snapshot.style.stroke_width;
    let cur_dashed = sel_snapshot.style.dashed;
    let is_locked = sel_snapshot.locked;
    let is_pos_box = matches!(sel_snapshot.kind, DrawingKind::PositionBox { .. });

    let bar_anchor = Pos2::new(
        plot_rect.center().x,
        (plot_rect.bottom() - 12.0).max(plot_rect.top() + 46.0),
    );
    let max_bar_w = (plot_rect.width() - 16.0).max(220.0);

    egui::Area::new(egui::Id::new("selected_drawing_floating_bar"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(bar_anchor)
        .show(ctx, |ui| {
            pill_frame.show(ui, |ui| {
                ui.set_max_width(max_bar_w);
                egui::ScrollArea::horizontal()
                    .id_salt("drawing_bar_hscroll")
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            if !is_pos_box {
                                const PRESETS: [[u8; 4]; 6] = [
                                    [41, 98, 255, 255],
                                    [255, 193, 7, 255],
                                    [8, 153, 129, 255],
                                    [242, 54, 69, 255],
                                    [186, 104, 200, 255],
                                    [209, 212, 220, 255],
                                ];
                                for c in PRESETS {
                                    let c32 =
                                        Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                                    let sz = if touch_ui { 22.0 } else { 19.0 };
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::splat(sz), Sense::click());
                                    ui.painter().rect_filled(
                                        r.shrink(2.5),
                                        egui::Rounding::same(4.5),
                                        c32,
                                    );
                                    if cur_color == c {
                                        ui.painter().rect_stroke(
                                            r,
                                            egui::Rounding::same(5.5),
                                            Stroke::new(1.5_f32, palette.text_primary),
                                        );
                                    }
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() && cur_color != c {
                                        drawings.push_undo_snapshot();
                                        if let Some(d) = drawings.get_mut(sel_id) {
                                            d.style.color = c;
                                            state.last_line_style = Some(d.style.clone());
                                        }
                                        out.drawings_dirty = true;
                                    }
                                }

                                // 线宽快捷循环 (1.5 / 2.5 / 3.5)
                                let width_lbl = if cur_width < 2.0 {
                                    "细"
                                } else if cur_width < 3.0 {
                                    "中"
                                } else {
                                    "粗"
                                };
                                let w_resp = ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(width_lbl)
                                                .size(11.0)
                                                .color(palette.text_primary),
                                        )
                                        .fill(palette.surface_bg)
                                        .rounding(egui::Rounding::same(5.0)),
                                    )
                                    .on_hover_text("切换线宽 (1.5 / 2.5 / 3.5)");
                                if w_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if w_resp.clicked() {
                                    let next_w = if cur_width < 2.0 {
                                        2.5
                                    } else if cur_width < 3.0 {
                                        3.5
                                    } else {
                                        1.5
                                    };
                                    drawings.push_undo_snapshot();
                                    if let Some(d) = drawings.get_mut(sel_id) {
                                        d.style.stroke_width = next_w;
                                        state.last_line_style = Some(d.style.clone());
                                    }
                                    out.drawings_dirty = true;
                                }

                                // 虚线/实线快捷切换
                                let dash_resp = ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(if cur_dashed {
                                                "虚线"
                                            } else {
                                                "实线"
                                            })
                                            .size(11.0)
                                            .color(
                                                if cur_dashed {
                                                    palette.active_text
                                                } else {
                                                    palette.text_primary
                                                },
                                            ),
                                        )
                                        .fill(if cur_dashed {
                                            palette.active_fill
                                        } else {
                                            palette.surface_bg
                                        })
                                        .rounding(egui::Rounding::same(5.0)),
                                    )
                                    .on_hover_text("切换实线 / 虚线");
                                if dash_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if dash_resp.clicked() {
                                    drawings.push_undo_snapshot();
                                    if let Some(d) = drawings.get_mut(sel_id) {
                                        d.style.dashed = !d.style.dashed;
                                        state.last_line_style = Some(d.style.clone());
                                    }
                                    out.drawings_dirty = true;
                                }
                            }

                            // 工具专属快捷开关（射线 / 延长 / 中轴 / 仓位盒下单）
                            match &sel_snapshot.kind {
                                DrawingKind::HorizontalLine { start_ts_ms, .. } => {
                                    let is_ray = start_ts_ms.is_some();
                                    let r = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("射线").size(11.0).color(
                                                if is_ray {
                                                    palette.active_text
                                                } else {
                                                    palette.text_primary
                                                },
                                            ),
                                        )
                                        .fill(if is_ray {
                                            palette.active_fill
                                        } else {
                                            palette.surface_bg
                                        })
                                        .rounding(egui::Rounding::same(5.0)),
                                    );
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        let fallback_ts =
                                            transform.x_to_time(plot_rect.center().x) as i64;
                                        drawings.push_undo_snapshot();
                                        if let Some(d) = drawings.get_mut(sel_id) {
                                            if let DrawingKind::HorizontalLine {
                                                start_ts_ms, ..
                                            } = &mut d.kind
                                            {
                                                *start_ts_ms =
                                                    if is_ray { None } else { Some(fallback_ts) };
                                            }
                                        }
                                        out.drawings_dirty = true;
                                    }
                                }
                                DrawingKind::TrendLine { extend_right, .. } => {
                                    let r = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("延长").size(11.0).color(
                                                if *extend_right {
                                                    palette.active_text
                                                } else {
                                                    palette.text_primary
                                                },
                                            ),
                                        )
                                        .fill(if *extend_right {
                                            palette.active_fill
                                        } else {
                                            palette.surface_bg
                                        })
                                        .rounding(egui::Rounding::same(5.0)),
                                    );
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        drawings.push_undo_snapshot();
                                        if let Some(d) = drawings.get_mut(sel_id) {
                                            if let DrawingKind::TrendLine { extend_right, .. } =
                                                &mut d.kind
                                            {
                                                *extend_right = !*extend_right;
                                            }
                                        }
                                        out.drawings_dirty = true;
                                    }
                                }
                                DrawingKind::Rectangle { show_midline, .. } => {
                                    let r = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("中轴").size(11.0).color(
                                                if *show_midline {
                                                    palette.active_text
                                                } else {
                                                    palette.text_primary
                                                },
                                            ),
                                        )
                                        .fill(if *show_midline {
                                            palette.active_fill
                                        } else {
                                            palette.surface_bg
                                        })
                                        .rounding(egui::Rounding::same(5.0)),
                                    );
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        drawings.push_undo_snapshot();
                                        if let Some(d) = drawings.get_mut(sel_id) {
                                            if let DrawingKind::Rectangle { show_midline, .. } =
                                                &mut d.kind
                                            {
                                                *show_midline = !*show_midline;
                                            }
                                        }
                                        out.drawings_dirty = true;
                                    }
                                }
                                DrawingKind::PositionBox {
                                    is_long,
                                    entry,
                                    stop_price,
                                    target_price,
                                    risk_usdt,
                                    ..
                                } => {
                                    let r = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("下单")
                                                .size(11.0)
                                                .strong()
                                                .color(contrast_fg(palette.accent)),
                                        )
                                        .fill(palette.accent)
                                        .rounding(egui::Rounding::same(5.0)),
                                    );
                                    if r.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if r.clicked() {
                                        let m = calc_position_metrics(
                                            *is_long,
                                            entry.price,
                                            *stop_price,
                                            *target_price,
                                            *risk_usdt,
                                        );
                                        out.trade_action =
                                            Some(ChartTradeAction::OrderFromPositionBox {
                                                is_long: *is_long,
                                                entry_price: entry.price,
                                                stop_price: *stop_price,
                                                target_price: *target_price,
                                                qty: m.qty,
                                            });
                                    }
                                }
                            }

                            // 复制画线
                            let dup_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("复制")
                                        .size(11.0)
                                        .color(palette.text_primary),
                                )
                                .fill(palette.surface_bg)
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if dup_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if dup_resp.clicked() {
                                let p_offset =
                                    (transform.viewport.p_max - transform.viewport.p_min) * 0.03;
                                if let Some(new_id) =
                                    drawings.duplicate(sel_id, interval_ms * 3, p_offset)
                                {
                                    state.selected_id = Some(new_id);
                                    out.drawings_dirty = true;
                                }
                            }

                            let lock_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(if is_locked {
                                        "解锁"
                                    } else {
                                        "锁定"
                                    })
                                    .size(11.0)
                                    .color(if is_locked {
                                        palette.active_text
                                    } else {
                                        palette.text_primary
                                    }),
                                )
                                .fill(if is_locked {
                                    palette.active_fill
                                } else {
                                    palette.surface_bg
                                })
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if lock_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if lock_resp.clicked() {
                                drawings.push_undo_snapshot();
                                if let Some(d) = drawings.get_mut(sel_id) {
                                    d.locked = !d.locked;
                                }
                                out.drawings_dirty = true;
                            }

                            let prop_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("属性")
                                        .size(11.0)
                                        .color(palette.text_primary),
                                )
                                .fill(palette.surface_bg)
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if prop_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if prop_resp.clicked() {
                                let center = plot_rect.center();
                                state.edit_popup_id = Some(sel_id);
                                state.edit_popup_pos =
                                    Pos2::new(center.x - 125.0, plot_rect.top() + 12.0);
                                state.edit_popup_ts_ms = transform.x_to_time(center.x) as i64;
                            }

                            let del_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("删除").size(11.0).color(palette.bear),
                                )
                                .fill(Color32::from_rgba_unmultiplied(
                                    palette.bear.r(),
                                    palette.bear.g(),
                                    palette.bear.b(),
                                    26,
                                ))
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if del_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if del_resp.clicked() {
                                if drawings.remove(sel_id) {
                                    out.drawings_dirty = true;
                                }
                                state.selected_id = None;
                            }

                            let close_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("×")
                                        .size(12.0)
                                        .color(palette.text_secondary),
                                )
                                .fill(palette.surface_bg)
                                .rounding(egui::Rounding::same(5.0)),
                            );
                            if close_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if close_resp.clicked() {
                                state.selected_id = None;
                            }
                        });
                    });
            });
        });
    true
}

fn hit_test_topmost(
    drawings: &DrawingStore,
    symbol: &str,
    tf: Timeframe,
    pos: Pos2,
    transform: &ChartTransform,
    selected_id: Option<u64>,
) -> Option<(u64, HitPart)> {
    // 已选中画线的控制点始终拥有最高优先级，避免被其它重叠画线抢占
    if let Some(sel) = selected_id {
        if let Some(d) = drawings.get(sel).filter(|d| d.is_visible_on(symbol, tf)) {
            if let Some(part @ HitPart::Handle(_)) = d.hit_test(pos, transform) {
                return Some((sel, part));
            }
        }
    }
    let mut best: Option<(u64, HitPart, u8)> = None;
    for d in drawings
        .items
        .iter()
        .rev()
        .filter(|d| d.is_visible_on(symbol, tf))
    {
        if let Some(part) = d.hit_test(pos, transform) {
            let prio = d.hit_priority(part, pos, transform);
            if best.is_none_or(|b| prio > b.2) {
                best = Some((d.id, part, prio));
                if prio >= 4 {
                    break;
                }
            }
        }
    }
    best.map(|(id, part, _)| (id, part))
}

fn hit_test_trade_buttons(
    symbol: &str,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    pos: Pos2,
    plot_rect: Rect,
    transform: &ChartTransform,
) -> Option<ChartTradeAction> {
    if let Some(p) = positions.iter().find(|p| {
        if !p.symbol.eq_ignore_ascii_case(symbol) || p.entry_price <= 0.0 {
            return false;
        }
        let y = transform.price_to_y(p.entry_price);
        y >= plot_rect.top()
            && y <= plot_rect.bottom()
            && position_close_btn_rect(plot_rect, y).contains(pos)
    }) {
        return Some(ChartTradeAction::ClosePosition(p.clone()));
    }
    open_orders
        .iter()
        .find(|o| {
            let price = o.display_price();
            if !o.symbol.eq_ignore_ascii_case(symbol) || price <= 0.0 {
                return false;
            }
            let y = transform.price_to_y(price);
            y >= plot_rect.top()
                && y <= plot_rect.bottom()
                && order_cancel_btn_rect(plot_rect, y).contains(pos)
        })
        .map(|o| ChartTradeAction::CancelOrder(o.clone()))
}

fn hit_test_order_line(
    symbol: &str,
    open_orders: &[OpenOrder],
    pos: Pos2,
    plot_rect: Rect,
    transform: &ChartTransform,
) -> Option<OpenOrder> {
    open_orders
        .iter()
        .find(|o| {
            let price = o.display_price();
            if !o.symbol.eq_ignore_ascii_case(symbol) || price <= 0.0 {
                return false;
            }
            let y = transform.price_to_y(price);
            y >= plot_rect.top()
                && y <= plot_rect.bottom()
                && !order_cancel_btn_rect(plot_rect, y).contains(pos)
                && (pos.y - y).abs() <= 6.5
        })
        .cloned()
}
