mod ema;
mod fvg;
mod popup;
mod price_action;
mod render;

pub use ema::{EmaConfig, EmaLine, MAX_EMA_LINES};
pub use fvg::{FvgConfig, FvgMitigationMode, FvgThresholdMode};
pub use price_action::{PaRiskReward, PaSensitivity, PriceActionConfig};

use crate::drawing::{
    snap_to_ohlc, Anchor, Drawing, DrawingKind, DrawingStore, DrawingStyle, HitPart, ToolKind,
};
use crate::model::{find_nearest_candle, format_price, Candle, ConnectionStatus, Timeframe};
use crate::theme::{CandleStyle, ThemePalette};
use crate::trading::{OpenOrder, PositionInfo};
use crate::transform::{ChartTransform, Viewport};
use chrono::Local;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::time::Duration;

use ema::{draw_ema_hud, draw_ema_lines};
use fvg::draw_fvg_zones;
use popup::render_drawing_popup;
use price_action::{draw_price_action, PriceActionCache};
use render::{
    draw_candles_and_volume, draw_dashed_segment, draw_exchange_overlays, draw_measure_overlay,
    draw_ohlc_hud, draw_price_badge, draw_price_grid_and_axis, draw_single_drawing,
    draw_time_badge, draw_time_grid_and_axis, order_cancel_btn_rect, position_close_btn_rect,
};

const PRICE_AXIS_W: f32 = 78.0;
const TIME_AXIS_H: f32 = 26.0;
const TOUCH_LIFT_Y: f32 = 28.0;

#[derive(Debug, Clone)]
struct PlacingState {
    tool: ToolKind,
    start: Anchor,
    drag_started: bool,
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

#[derive(Default)]
pub struct ChartInteractionState {
    pub selected_id: Option<u64>,
    pub edit_popup_id: Option<u64>,
    pub edit_popup_pos: Pos2,
    edit_popup_ts_ms: i64,
    placing: Option<PlacingState>,
    dragging: Option<DragState>,
    dragging_order: Option<(OpenOrder, f64)>,
    measure: Option<(Anchor, Anchor)>,
    measuring_active: bool,
    horizontal_lock: bool,
    touch_mode: bool,
    pa_cache: PriceActionCache,
}

impl ChartInteractionState {
    pub fn reset_transient(&mut self) {
        self.selected_id = None;
        self.edit_popup_id = None;
        self.placing = None;
        self.dragging = None;
        self.dragging_order = None;
        self.measure = None;
        self.measuring_active = false;
    }

    pub fn cancel_placing(&mut self) {
        self.placing = None;
        self.measuring_active = false;
    }
}

#[derive(Default)]
pub struct ChartRenderOutput {
    pub need_older_history: bool,
    pub drawings_dirty: bool,
    pub config_dirty: bool,
    pub trade_action: Option<ChartTradeAction>,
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
    default_risk_usdt: f64,
    candle_style: CandleStyle,
    fvg_config: &FvgConfig,
    ema_config: &EmaConfig,
    pa_config: &PriceActionConfig,
    palette: &ThemePalette,
    status: &ConnectionStatus,
    server_time_offset_ms: i64,
    block_shortcuts: bool,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
) -> ChartRenderOutput {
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
        if state.placing.as_ref().is_some_and(|p| p.drag_started) {
            state.placing = None;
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

    if multi_touch.is_none() {
        handle_plot_mouse(
            &plot_resp,
            plot_rect,
            symbol,
            tf,
            interval_ms,
            candles,
            default_risk_usdt,
            effective_shift,
            pointer_pos,
            touch_ui,
            is_touch_active,
            positions,
            open_orders,
            &mut transform,
            active_tool,
            drawings,
            state,
            &resolve_anchor,
            &mut snapped_ring,
            &mut out,
        );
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
        palette,
    );
    draw_time_grid_and_axis(
        &plot_painter,
        painter,
        plot_rect,
        time_axis_rect,
        &transform,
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
            palette,
        );
        draw_candles_and_volume(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            candle_style,
            palette,
        );
        let ema_series = draw_ema_lines(&plot_painter, candles, &transform, ema_config);
        draw_price_action(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            pa_config,
            &mut state.pa_cache,
            palette,
        );
        ema_series
    };

    // Live price dashed line + right-axis badge + countdown
    if let Some(last) = candles.last() {
        let live_y = transform.price_to_y(last.close);
        let live_color = if last.close >= last.open {
            palette.bull
        } else {
            palette.bear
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
                Color32::WHITE,
                28.0,
            );
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    // Drawings & rubber-band preview (skip while candles are not loaded so viewport is uninitialized)
    if !candles.is_empty() {
        for d in &drawings.items {
            if d.is_visible_on(symbol, tf) {
                draw_single_drawing(
                    &plot_painter,
                    painter,
                    plot_rect,
                    price_axis_rect,
                    d,
                    &transform,
                    state.selected_id == Some(d.id),
                    palette,
                );
            }
        }
    }

    if let (Some(placing), Some(pos)) = (&state.placing, pointer_pos) {
        if plot_rect.contains(pos) {
            let mut end = resolve_anchor(pos, &transform, &mut snapped_ring);
            if placing.tool == ToolKind::TrendLine && effective_shift {
                end.price = placing.start.price;
            }
            let preview_kind = match placing.tool {
                ToolKind::TrendLine => DrawingKind::TrendLine {
                    start: placing.start,
                    end,
                    extend_right: false,
                },
                _ => DrawingKind::Rectangle {
                    start: placing.start,
                    end,
                    show_midline: true,
                },
            };
            let preview = Drawing {
                id: 0,
                symbol: String::new(),
                kind: preview_kind,
                style: DrawingStyle::default(),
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
                true,
                palette,
            );
        }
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

    // Crosshair & Top-left OHLC HUD
    let mut hud_candle = candles.last().copied();
    if let Some(pos) = pointer_pos {
        if plot_rect.contains(pos) {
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

    let hud_rect = draw_ohlc_hud(&plot_painter, plot_rect, symbol, tf, hud_candle, palette);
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
            palette,
            &mut out,
        ) {
            state.edit_popup_id = None;
            if drawings.get(edit_id).is_none() {
                state.selected_id = None;
            }
        }
    }

    if touch_ui && !candles.is_empty() {
        render_touch_bars(
            ui.ctx(),
            plot_rect,
            symbol,
            tf,
            &transform,
            active_tool,
            drawings,
            state,
            palette,
            &mut out,
        );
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
        state.placing = None;
        state.measure = None;
        state.measuring_active = false;
        state.selected_id = None;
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
        state.placing = None;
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
    shift_held: bool,
    pointer_pos: Option<Pos2>,
    touch_ui: bool,
    is_touch_active: bool,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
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

    if plot_resp.double_clicked() && *active_tool == ToolKind::Cursor && state.selected_id.is_none()
    {
        transform.reset_view(candles, interval_ms);
    }

    if plot_resp.secondary_clicked() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            if let Some((id, _)) = hit_test_topmost(drawings, symbol, tf, pos, transform) {
                state.selected_id = Some(id);
                state.edit_popup_id = Some(id);
                state.edit_popup_pos = pos;
                state.edit_popup_ts_ms = transform.x_to_time(pos.x) as i64;
            } else {
                state.edit_popup_id = None;
            }
        }
    }

    if plot_resp.clicked() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            state.edit_popup_id = None;
            if *active_tool == ToolKind::Cursor {
                if let Some(act) = hit_test_trade_buttons(
                    symbol,
                    positions,
                    open_orders,
                    pos,
                    plot_rect,
                    transform,
                ) {
                    out.trade_action = Some(act);
                    return;
                }
            }
            {
                let anchor = resolve_anchor(pos, transform, snapped_ring);
                match *active_tool {
                    ToolKind::Cursor => {
                        state.measure = None;
                        state.selected_id = hit_test_topmost(drawings, symbol, tf, pos, transform)
                            .map(|(id, _)| id);
                    }
                    ToolKind::HorizontalLine => {
                        let id = drawings.add(
                            symbol,
                            DrawingKind::HorizontalLine {
                                price: anchor.price,
                                start_ts_ms: None,
                            },
                            DrawingStyle {
                                color: [255, 193, 7, 255],
                                ..Default::default()
                            },
                        );
                        state.selected_id = Some(id);
                        *active_tool = ToolKind::Cursor;
                        out.drawings_dirty = true;
                    }
                    ToolKind::LongPosition | ToolKind::ShortPosition => {
                        let is_long = *active_tool == ToolKind::LongPosition;
                        let span = (transform.viewport.p_max - transform.viewport.p_min).max(1e-6);
                        let sl_dist = (span * 0.08).max(anchor.price * 0.005);
                        let tp_dist = sl_dist * 2.0;
                        let (stop_price, target_price) = if is_long {
                            ((anchor.price - sl_dist).max(1e-9), anchor.price + tp_dist)
                        } else {
                            (anchor.price + sl_dist, (anchor.price - tp_dist).max(1e-9))
                        };
                        let id = drawings.add(
                            symbol,
                            DrawingKind::PositionBox {
                                is_long,
                                entry: anchor,
                                stop_price,
                                target_price,
                                end_ts_ms: anchor.ts_ms + interval_ms * 18,
                                risk_usdt: default_risk_usdt,
                            },
                            DrawingStyle::default(),
                        );
                        state.selected_id = Some(id);
                        *active_tool = ToolKind::Cursor;
                        out.drawings_dirty = true;
                    }
                    ToolKind::TrendLine | ToolKind::Rectangle => {
                        if let Some(placing) = state.placing.take() {
                            let mut end = anchor;
                            if placing.tool == ToolKind::TrendLine && shift_held {
                                end.price = placing.start.price;
                            }
                            let kind = match placing.tool {
                                ToolKind::TrendLine => DrawingKind::TrendLine {
                                    start: placing.start,
                                    end,
                                    extend_right: false,
                                },
                                _ => DrawingKind::Rectangle {
                                    start: placing.start,
                                    end,
                                    show_midline: true,
                                },
                            };
                            let id = drawings.add(symbol, kind, DrawingStyle::default());
                            state.selected_id = Some(id);
                            *active_tool = ToolKind::Cursor;
                            out.drawings_dirty = true;
                        } else {
                            state.placing = Some(PlacingState {
                                tool: *active_tool,
                                start: anchor,
                                drag_started: false,
                            });
                        }
                    }
                    ToolKind::Measure => {
                        if let Some((start, _)) = state.measure.filter(|_| state.measuring_active) {
                            state.measure = Some((start, anchor));
                            state.measuring_active = false;
                        } else {
                            state.measure = Some((anchor, anchor));
                            state.measuring_active = true;
                        }
                    }
                }
            }
        }
    }

    // Cursor feedback for drawings & draggable order lines when using the Cursor tool
    if *active_tool == ToolKind::Cursor && plot_resp.hovered() {
        if state.dragging.is_some() {
            plot_resp.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if state.dragging_order.is_some() {
            plot_resp
                .ctx
                .set_cursor_icon(egui::CursorIcon::ResizeVertical);
        } else if let Some(pos) = pointer_pos {
            if let Some((id, part)) = hit_test_topmost(drawings, symbol, tf, pos, transform) {
                let is_selected = state.selected_id == Some(id);
                let is_locked = drawings.get(id).is_some_and(|d| d.locked);
                if is_selected && !is_locked {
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
            }
        }
    }

    if plot_resp.drag_started() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            let touch_draw_pos = if is_touch_active {
                Pos2::new(pos.x, (pos.y - TOUCH_LIFT_Y).max(plot_rect.top() + 2.0))
            } else {
                pos
            };
            if touch_ui
                && matches!(*active_tool, ToolKind::TrendLine | ToolKind::Rectangle)
                && state.placing.is_none()
            {
                let anchor = resolve_anchor(touch_draw_pos, transform, snapped_ring);
                state.placing = Some(PlacingState {
                    tool: *active_tool,
                    start: anchor,
                    drag_started: true,
                });
            } else if touch_ui && *active_tool == ToolKind::Measure {
                let anchor = resolve_anchor(touch_draw_pos, transform, snapped_ring);
                state.measure = Some((anchor, anchor));
                state.measuring_active = true;
            } else if *active_tool == ToolKind::Cursor && shift_held {
                let anchor = resolve_anchor(pos, transform, snapped_ring);
                state.measure = Some((anchor, anchor));
                state.measuring_active = true;
            } else if *active_tool == ToolKind::Cursor {
                // Only allow dragging the currently selected drawing (prevents accidental drags while panning)
                if let Some(sel_id) = state.selected_id {
                    if let Some(d) = drawings
                        .get(sel_id)
                        .filter(|d| !d.locked && d.is_visible_on(symbol, tf))
                    {
                        if let Some(part) = d.hit_test(pos, transform) {
                            state.dragging = Some(DragState {
                                id: sel_id,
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
                state.measure = Some((start, resolve_anchor(pos, transform, snapped_ring)));
            }
        } else if let Some(drag) = &mut state.dragging {
            if let Some(pos) = pointer_pos {
                if !drag.pushed_undo {
                    drawings.push_undo_snapshot();
                    drag.pushed_undo = true;
                }
                let anchor = match drag.part {
                    HitPart::Handle(_) => resolve_anchor(pos, transform, snapped_ring),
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
        if let Some(mut placing) = state.placing.take() {
            if placing.drag_started {
                let end_pos = pointer_pos.or_else(|| plot_resp.interact_pointer_pos());
                let start_screen =
                    transform.data_to_screen(placing.start.ts_ms, placing.start.price);
                if let Some(pos) = end_pos.filter(|p| start_screen.distance(*p) >= 10.0) {
                    let mut end = resolve_anchor(pos, transform, snapped_ring);
                    if placing.tool == ToolKind::TrendLine && shift_held {
                        end.price = placing.start.price;
                    }
                    let kind = match placing.tool {
                        ToolKind::TrendLine => DrawingKind::TrendLine {
                            start: placing.start,
                            end,
                            extend_right: false,
                        },
                        _ => DrawingKind::Rectangle {
                            start: placing.start,
                            end,
                            show_midline: true,
                        },
                    };
                    let id = drawings.add(symbol, kind, DrawingStyle::default());
                    state.selected_id = Some(id);
                    *active_tool = ToolKind::Cursor;
                    out.drawings_dirty = true;
                } else {
                    placing.drag_started = false;
                    state.placing = Some(placing);
                }
            } else {
                state.placing = Some(placing);
            }
        }
        if state.measuring_active
            && (*active_tool == ToolKind::Cursor || (touch_ui && *active_tool == ToolKind::Measure))
        {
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
            if plot_rect.contains(pos) {
                state.measure = Some((start, resolve_anchor(pos, transform, snapped_ring)));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_touch_bars(
    ctx: &egui::Context,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    transform: &ChartTransform,
    active_tool: &mut ToolKind,
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
    palette: &ThemePalette,
    out: &mut ChartRenderOutput,
) {
    let pill_frame = egui::Frame::none()
        .fill(palette.panel_bg.linear_multiply(0.95))
        .stroke(Stroke::new(1.0_f32, palette.border_strong))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(10.0, 5.0));

    if *active_tool != ToolKind::Cursor {
        let hint = match *active_tool {
            ToolKind::HorizontalLine => "水平线：点击图表放置",
            ToolKind::TrendLine => "趋势线：按住拖动或点两点",
            ToolKind::Rectangle => "矩形：按住拖动或点两点",
            ToolKind::LongPosition => "做多仓位盒：点击入场位",
            ToolKind::ShortPosition => "做空仓位盒：点击入场位",
            ToolKind::Measure => "测距尺：按住拖动测量",
            ToolKind::Cursor => "",
        };
        let top_pos = Pos2::new(
            (plot_rect.center().x - 130.0).max(plot_rect.left() + 8.0),
            plot_rect.top() + 8.0,
        );
        egui::Area::new(egui::Id::new("touch_tool_hint_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(top_pos)
            .show(ctx, |ui| {
                pill_frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            egui::RichText::new(hint)
                                .size(11.5)
                                .color(palette.text_primary),
                        );
                        if *active_tool == ToolKind::TrendLine {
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
                                .rounding(egui::Rounding::same(4.0)),
                            );
                            if resp.clicked() {
                                state.horizontal_lock = !state.horizontal_lock;
                            }
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("退出")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                )
                                .fill(palette.surface_bg)
                                .rounding(egui::Rounding::same(4.0)),
                            )
                            .clicked()
                        {
                            *active_tool = ToolKind::Cursor;
                            state.placing = None;
                            state.measuring_active = false;
                        }
                    });
                });
            });
        return;
    }

    let Some(sel_id) = state.selected_id else {
        return;
    };
    if state.edit_popup_id.is_some() {
        return;
    }
    let Some((cur_color, is_locked)) = drawings
        .get(sel_id)
        .filter(|d| d.is_visible_on(symbol, tf))
        .map(|d| (d.style.color, d.locked))
    else {
        return;
    };

    let bar_pos = Pos2::new(
        (plot_rect.center().x - 165.0).max(plot_rect.left() + 8.0),
        (plot_rect.bottom() - 46.0).max(plot_rect.top() + 8.0),
    );
    egui::Area::new(egui::Id::new("touch_selected_drawing_bar"))
        .order(egui::Order::Foreground)
        .fixed_pos(bar_pos)
        .show(ctx, |ui| {
            pill_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    const PRESETS: [[u8; 4]; 6] = [
                        [41, 98, 255, 255],
                        [255, 193, 7, 255],
                        [8, 153, 129, 255],
                        [242, 54, 69, 255],
                        [186, 104, 200, 255],
                        [209, 212, 220, 255],
                    ];
                    for c in PRESETS {
                        let c32 = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        ui.painter()
                            .rect_filled(r.shrink(3.0), egui::Rounding::same(4.0), c32);
                        if cur_color == c {
                            ui.painter().rect_stroke(
                                r,
                                egui::Rounding::same(5.0),
                                Stroke::new(1.5_f32, palette.text_primary),
                            );
                        }
                        if resp.clicked() && cur_color != c {
                            drawings.push_undo_snapshot();
                            if let Some(d) = drawings.get_mut(sel_id) {
                                d.style.color = c;
                            }
                            out.drawings_dirty = true;
                        }
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(if is_locked { "解锁" } else { "锁定" })
                                    .size(11.5)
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
                            .rounding(egui::Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        drawings.push_undo_snapshot();
                        if let Some(d) = drawings.get_mut(sel_id) {
                            d.locked = !d.locked;
                        }
                        out.drawings_dirty = true;
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("属性")
                                    .size(11.5)
                                    .color(palette.text_primary),
                            )
                            .fill(palette.surface_bg)
                            .rounding(egui::Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        let center = plot_rect.center();
                        state.edit_popup_id = Some(sel_id);
                        state.edit_popup_pos = Pos2::new(center.x - 125.0, plot_rect.top() + 12.0);
                        state.edit_popup_ts_ms = transform.x_to_time(center.x) as i64;
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("删除").size(11.5).color(palette.bear),
                            )
                            .fill(Color32::from_rgba_unmultiplied(
                                palette.bear.r(),
                                palette.bear.g(),
                                palette.bear.b(),
                                26,
                            ))
                            .rounding(egui::Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        if drawings.remove(sel_id) {
                            out.drawings_dirty = true;
                        }
                        state.selected_id = None;
                    }

                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(12.5)
                                    .color(palette.text_secondary),
                            )
                            .fill(palette.surface_bg)
                            .rounding(egui::Rounding::same(4.0)),
                        )
                        .clicked()
                    {
                        state.selected_id = None;
                    }
                });
            });
        });
}

fn hit_test_topmost(
    drawings: &DrawingStore,
    symbol: &str,
    tf: Timeframe,
    pos: Pos2,
    transform: &ChartTransform,
) -> Option<(u64, HitPart)> {
    drawings
        .items
        .iter()
        .rev()
        .filter(|d| d.is_visible_on(symbol, tf))
        .find_map(|d| d.hit_test(pos, transform).map(|part| (d.id, part)))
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
