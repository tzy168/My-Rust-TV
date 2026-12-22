use crate::drawing::{
    calc_position_metrics, snap_to_ohlc, Anchor, Drawing, DrawingKind, DrawingStore, DrawingStyle,
    HitPart, ToolKind,
};
use crate::model::{format_price, format_volume, Candle, ConnectionStatus, Timeframe};
use crate::theme::{contrast_fg, CandleStyle, ThemePalette};
use crate::trading::{OpenOrder, PositionInfo};
use crate::transform::{nice_step, ChartTransform, Viewport};
use chrono::{DateTime, Local, TimeZone};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Shape, Stroke, Ui, Vec2};

const PRICE_AXIS_W: f32 = 76.0;
const TIME_AXIS_H: f32 = 26.0;

#[derive(Debug, Clone)]
struct PlacingState {
    tool: ToolKind,
    start: Anchor,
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
    ModifyOrder { order: OpenOrder, new_price: f64 },
    OrderFromPositionBox {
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
    placing: Option<PlacingState>,
    dragging: Option<DragState>,
    dragging_order: Option<(OpenOrder, f64)>,
    measure: Option<(Anchor, Anchor)>,
    measuring_active: bool,
}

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
    palette: &ThemePalette,
    status: &ConnectionStatus,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    drawings: &mut DrawingStore,
    state: &mut ChartInteractionState,
) -> ChartRenderOutput {
    let mut out = ChartRenderOutput {
        need_older_history: false,
        drawings_dirty: false,
        config_dirty: false,
        trade_action: None,
    };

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

    let plot_resp = ui.allocate_rect(plot_rect, Sense::click_and_drag());
    let price_resp = ui.allocate_rect(price_axis_rect, Sense::click_and_drag());
    let time_resp = ui.allocate_rect(time_axis_rect, Sense::click_and_drag());

    let mut transform = ChartTransform::new(plot_rect, *viewport);
    let interval_ms = tf.interval_ms();

    // 1. Keyboard shortcuts (when not typing in text fields)
    if !ui.ctx().wants_keyboard_input() {
        let (esc, del, undo, redo, toggle_m, toggle_l, reset_r, tool_key) =
            ui.ctx().input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.command;
                let shift = i.modifiers.shift;
                let tool = if i.key_pressed(egui::Key::Num1) {
                    Some(ToolKind::Cursor)
                } else if i.key_pressed(egui::Key::Num2) {
                    Some(ToolKind::HorizontalLine)
                } else if i.key_pressed(egui::Key::Num3) {
                    Some(ToolKind::TrendLine)
                } else if i.key_pressed(egui::Key::Num4) {
                    Some(ToolKind::Rectangle)
                } else if i.key_pressed(egui::Key::Num5) {
                    Some(ToolKind::LongPosition)
                } else if i.key_pressed(egui::Key::Num6) {
                    Some(ToolKind::ShortPosition)
                } else {
                    None
                };
                (
                    i.key_pressed(egui::Key::Escape),
                    i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                    ctrl && !shift && i.key_pressed(egui::Key::Z),
                    (ctrl && i.key_pressed(egui::Key::Y))
                        || (ctrl && shift && i.key_pressed(egui::Key::Z)),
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
            transform.viewport.log_scale = !transform.viewport.log_scale;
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

    // 2. Axis zoom & reset interactions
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
    if time_resp.dragged() {
        let dx = time_resp.drag_delta().x;
        if dx.abs() > 0.0 {
            let factor = (1.0 - dx as f64 * 0.005).clamp(0.5, 2.0);
            transform.zoom_x(plot_rect.center().x, factor, interval_ms);
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
        }
    }

    // 3. Scroll wheel & trackpad pinch zoom on plot
    let (scroll_y, zoom_delta, ctrl_held, shift_held, pointer_pos) = ui.ctx().input(|i| {
        (
            i.smooth_scroll_delta.y,
            i.zoom_delta(),
            i.modifiers.ctrl || i.modifiers.command,
            i.modifiers.shift,
            i.pointer.hover_pos(),
        )
    });
    if plot_resp.hovered() {
        let zoom_factor = if (zoom_delta - 1.0).abs() > 1e-4 {
            Some((1.0 / zoom_delta as f64).clamp(0.5, 2.0))
        } else if scroll_y.abs() > 0.0 {
            Some((-scroll_y as f64 * 0.0025).exp().clamp(0.75, 1.33))
        } else {
            None
        };
        if let Some(factor) = zoom_factor {
            let anchor_x = pointer_pos
                .map(|p| p.x)
                .unwrap_or_else(|| plot_rect.center().x);
            transform.zoom_x(anchor_x, factor, interval_ms);
            if transform.viewport.auto_fit_y {
                transform.fit_y_to_candles(candles);
            }
        }
    }

    // 4. Magnet snapping
    let use_magnet = (*magnet_enabled ^ ctrl_held)
        && (*active_tool != ToolKind::Cursor || state.dragging.is_some());
    let mut snapped_ring: Option<Pos2> = None;
    let resolve_anchor = |pos: Pos2, tf: &ChartTransform, ring: &mut Option<Pos2>| -> Anchor {
        if use_magnet {
            if let Some((a, sp)) = snap_to_ohlc(pos, candles, tf, interval_ms, 24.0) {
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

    // 5. Plot mouse interactions (drawing placement, selection, drag, pan, right-click)
    if plot_resp.double_clicked() && *active_tool == ToolKind::Cursor && state.selected_id.is_none()
    {
        transform.reset_view(candles, interval_ms);
    }

    if plot_resp.secondary_clicked() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            let hit = hit_test_topmost(drawings, symbol, tf, pos, &transform);
            if let Some((id, _)) = hit {
                state.selected_id = Some(id);
                state.edit_popup_id = Some(id);
                state.edit_popup_pos = pos;
            } else {
                state.edit_popup_id = None;
            }
        }
    }

    if plot_resp.clicked() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            state.edit_popup_id = None;
            if let Some(act) =
                hit_test_trade_buttons(symbol, positions, open_orders, pos, plot_rect, &transform)
            {
                out.trade_action = Some(act);
            } else {
                let anchor = resolve_anchor(pos, &transform, &mut snapped_ring);
                match *active_tool {
                ToolKind::Cursor => {
                    state.measure = None;
                    state.selected_id =
                        hit_test_topmost(drawings, symbol, tf, pos, &transform).map(|(id, _)| id);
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
                    let end_ts_ms = anchor.ts_ms + interval_ms * 18;
                    let id = drawings.add(
                        symbol,
                        DrawingKind::PositionBox {
                            is_long,
                            entry: anchor,
                            stop_price,
                            target_price,
                            end_ts_ms,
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
                        });
                    }
                }
                ToolKind::Measure => {
                    if let Some((start, _)) = state.measure {
                        if state.measuring_active {
                            state.measure = Some((start, anchor));
                            state.measuring_active = false;
                        } else {
                            state.measure = Some((anchor, anchor));
                            state.measuring_active = true;
                        }
                    } else {
                        state.measure = Some((anchor, anchor));
                        state.measuring_active = true;
                    }
                }
            }
            }
        }
    }

    // Drag start / update / stop
    if plot_resp.drag_started() {
        if let Some(pos) = plot_resp.interact_pointer_pos() {
            if *active_tool == ToolKind::Cursor && shift_held {
                let anchor = resolve_anchor(pos, &transform, &mut snapped_ring);
                state.measure = Some((anchor, anchor));
                state.measuring_active = true;
            } else if *active_tool == ToolKind::Cursor {
                if let Some((id, part)) = hit_test_topmost(drawings, symbol, tf, pos, &transform) {
                    state.selected_id = Some(id);
                    if let Some(d) = drawings.get(id) {
                        if !d.locked {
                            let start_anchor = Anchor {
                                ts_ms: transform.x_to_time(pos.x) as i64,
                                price: transform.y_to_price(pos.y).max(1e-9),
                            };
                            state.dragging = Some(DragState {
                                id,
                                part,
                                initial: d.clone(),
                                start_anchor,
                                pushed_undo: false,
                            });
                        }
                    }
                } else if let Some(ord) = hit_test_order_line(symbol, open_orders, pos, &transform) {
                    state.dragging_order = Some((ord.clone(), ord.display_price()));
                }
            }
        }
    }

    if plot_resp.dragged() {
        if state.measuring_active {
            if let (Some((start, _)), Some(pos)) = (state.measure, pointer_pos) {
                let end = resolve_anchor(pos, &transform, &mut snapped_ring);
                state.measure = Some((start, end));
            }
        } else if let Some(drag) = &mut state.dragging {
            if let Some(pos) = pointer_pos {
                if !drag.pushed_undo {
                    drawings.push_undo_snapshot();
                    drag.pushed_undo = true;
                }
                let anchor = match drag.part {
                    HitPart::Handle(_) => resolve_anchor(pos, &transform, &mut snapped_ring),
                    HitPart::Body => Anchor {
                        ts_ms: transform.x_to_time(pos.x) as i64,
                        price: transform.y_to_price(pos.y).max(1e-9),
                    },
                };
                let mut updated = drag.initial.clone();
                match drag.part {
                    HitPart::Handle(idx) => updated.move_handle(idx, anchor, shift_held),
                    HitPart::Body => {
                        let dt = anchor.ts_ms - drag.start_anchor.ts_ms;
                        updated.translate(
                            dt,
                            drag.start_anchor.price,
                            anchor.price,
                            transform.viewport.log_scale,
                        );
                    }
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

    // Live update for active measure tool on hover
    if state.measuring_active && *active_tool == ToolKind::Measure {
        if let (Some((start, _)), Some(pos)) = (state.measure, pointer_pos) {
            if plot_rect.contains(pos) {
                let end = resolve_anchor(pos, &transform, &mut snapped_ring);
                state.measure = Some((start, end));
            }
        }
    }

    *viewport = transform.viewport;

    // 6. Render backgrounds
    let painter = ui.painter();
    painter.rect_filled(plot_rect, 0.0, palette.plot_bg);
    painter.rect_filled(price_axis_rect, 0.0, palette.panel_bg);
    painter.rect_filled(time_axis_rect, 0.0, palette.panel_bg);
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(plot_rect.right(), plot_rect.bottom()),
            total_rect.max,
        ),
        0.0,
        palette.panel_bg,
    );

    let plot_painter = painter.with_clip_rect(plot_rect);

    // 7. Gridlines, Watermark & Axis Ticks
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
        format!("{} · {}", symbol, tf.as_str()),
        FontId::proportional(38.0),
        palette.watermark,
    );

    // 8. Volume & Candlesticks (or clean empty state)
    if candles.is_empty() {
        let msg = match status {
            ConnectionStatus::Connecting => format!("正在加载 {symbol} 永续合约行情..."),
            ConnectionStatus::Error(_) => "连接失败，请点击右上角「代理」配置后重连".to_string(),
            _ => format!("暂无 {symbol} K 线数据"),
        };
        plot_painter.text(
            Pos2::new(plot_rect.center().x, plot_rect.center().y + 38.0),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(13.0),
            palette.text_muted,
        );
    } else {
        draw_candles_and_volume(
            &plot_painter,
            plot_rect,
            candles,
            &transform,
            interval_ms,
            candle_style,
            palette,
        );
    }

    // 9. Live price horizontal dashed line + right-axis badge + countdown
    if let Some(last) = candles.last() {
        let live_y = transform.price_to_y(last.close);
        let live_color = if last.close >= last.open {
            palette.bull
        } else {
            palette.bear
        };
        if live_y >= plot_rect.top() && live_y <= plot_rect.bottom() {
            plot_painter.extend(Shape::dashed_line(
                &[
                    Pos2::new(plot_rect.left(), live_y),
                    Pos2::new(plot_rect.right(), live_y),
                ],
                Stroke::new(1.0_f32, live_color.linear_multiply(0.8)),
                4.0,
                4.0,
            ));
            let now_ms = Local::now().timestamp_millis();
            let rem_secs = ((last.close_time - now_ms).max(0) / 1000) as i64;
            let countdown = format!("{:02}:{:02}", rem_secs / 60, rem_secs % 60);
            draw_price_badge(
                painter,
                price_axis_rect,
                live_y,
                &format!("{}\n{}", format_price(last.close), countdown),
                live_color,
                Color32::WHITE,
                28.0,
            );
        }
    }

    // 10. Drawings & rubber-band preview & measure overlay
    for d in &drawings.items {
        if !d.is_visible_on(symbol, tf) {
            continue;
        }
        let selected = state.selected_id == Some(d.id);
        draw_single_drawing(
            &plot_painter,
            painter,
            plot_rect,
            price_axis_rect,
            d,
            &transform,
            selected,
            palette,
        );
    }

    if let (Some(placing), Some(pos)) = (&state.placing, pointer_pos) {
        if plot_rect.contains(pos) {
            let mut end = resolve_anchor(pos, &transform, &mut snapped_ring);
            if placing.tool == ToolKind::TrendLine && shift_held {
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
                symbol: symbol.to_string(),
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

    // 11. Crosshair & Top-left OHLC HUD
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
            let cross_price = transform.y_to_price(pos.y);

            plot_painter.extend(Shape::dashed_line(
                &[
                    Pos2::new(cross_x, plot_rect.top()),
                    Pos2::new(cross_x, plot_rect.bottom()),
                ],
                Stroke::new(1.0_f32, palette.crosshair),
                4.0,
                4.0,
            ));
            plot_painter.extend(Shape::dashed_line(
                &[
                    Pos2::new(plot_rect.left(), pos.y),
                    Pos2::new(plot_rect.right(), pos.y),
                ],
                Stroke::new(1.0_f32, palette.crosshair),
                4.0,
                4.0,
            ));

            draw_price_badge(
                painter,
                price_axis_rect,
                pos.y,
                &format_price(cross_price),
                palette.crosshair_badge_bg,
                palette.crosshair_badge_fg,
                18.0,
            );
            draw_time_badge(painter, time_axis_rect, cross_x, cross_ts, palette);
        }
    }

    draw_ohlc_hud(&plot_painter, plot_rect, symbol, tf, hud_candle, palette);

    // Axis separator lines
    painter.line_segment(
        [
            Pos2::new(plot_rect.right(), total_rect.top()),
            Pos2::new(plot_rect.right(), total_rect.bottom()),
        ],
        Stroke::new(1.0_f32, palette.border),
    );
    painter.line_segment(
        [
            Pos2::new(total_rect.left(), plot_rect.bottom()),
            Pos2::new(total_rect.right(), plot_rect.bottom()),
        ],
        Stroke::new(1.0_f32, palette.border),
    );

    // 12. Right-click drawing property popup
    if let Some(edit_id) = state.edit_popup_id {
        if render_drawing_popup(ui.ctx(), edit_id, state.edit_popup_pos, drawings, &mut out) {
            state.edit_popup_id = None;
            if drawings.get(edit_id).is_none() {
                state.selected_id = None;
            }
        }
    }

    out
}

fn hit_test_topmost(
    drawings: &DrawingStore,
    symbol: &str,
    tf: Timeframe,
    pos: Pos2,
    transform: &ChartTransform,
) -> Option<(u64, HitPart)> {
    for d in drawings.items.iter().rev() {
        if !d.is_visible_on(symbol, tf) {
            continue;
        }
        if let Some(part) = d.hit_test(pos, transform) {
            return Some((d.id, part));
        }
    }
    None
}

fn find_nearest_candle(candles: &[Candle], ts_ms: i64) -> Option<Candle> {
    if candles.is_empty() {
        return None;
    }
    let idx = match candles.binary_search_by_key(&ts_ms, |c| c.open_time) {
        Ok(i) => i,
        Err(i) => {
            if i == 0 {
                0
            } else if i >= candles.len() {
                candles.len() - 1
            } else if (candles[i].open_time - ts_ms).abs() < (ts_ms - candles[i - 1].open_time).abs()
            {
                i
            } else {
                i - 1
            }
        }
    };
    Some(candles[idx])
}

fn draw_price_grid_and_axis(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    axis_rect: Rect,
    transform: &ChartTransform,
    palette: &ThemePalette,
) {
    let range = (transform.viewport.p_max - transform.viewport.p_min).max(1e-9);
    let step = nice_step(range, (plot_rect.height() / 65.0).max(3.0) as usize);
    let start = (transform.viewport.p_min / step).floor() * step;
    let mut price = start;
    let mut guard = 0;
    while price <= transform.viewport.p_max && guard < 100 {
        guard += 1;
        if price > 0.0 {
            let y = transform.price_to_y(price);
            if y >= plot_rect.top() + 8.0 && y <= plot_rect.bottom() - 8.0 {
                plot_painter.line_segment(
                    [Pos2::new(plot_rect.left(), y), Pos2::new(plot_rect.right(), y)],
                    Stroke::new(1.0_f32, palette.grid),
                );
                painter.text(
                    Pos2::new(axis_rect.left() + 6.0, y),
                    Align2::LEFT_CENTER,
                    format_price(price),
                    FontId::monospace(11.0),
                    palette.text_secondary,
                );
            }
        }
        price += step;
    }
}

fn draw_time_grid_and_axis(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    axis_rect: Rect,
    transform: &ChartTransform,
    palette: &ThemePalette,
) {
    let span_ms = (transform.viewport.t_max - transform.viewport.t_min).max(60_000.0);
    let target = (plot_rect.width() / 115.0).max(3.0);
    let rough = span_ms / target as f64;
    const STEPS: [f64; 14] = [
        60_000.0,
        300_000.0,
        900_000.0,
        1_800_000.0,
        3_600_000.0,
        7_200_000.0,
        14_400_000.0,
        28_800_000.0,
        43_200_000.0,
        86_400_000.0,
        259_200_000.0,
        604_800_000.0,
        2_592_000_000.0,
        7_776_000_000.0,
    ];
    let step = STEPS
        .iter()
        .copied()
        .find(|&s| s >= rough)
        .unwrap_or(*STEPS.last().unwrap());
    let mut ts = (transform.viewport.t_min / step).floor() * step;
    let mut guard = 0;
    while ts <= transform.viewport.t_max && guard < 100 {
        guard += 1;
        let x = transform.time_to_x(ts);
        if x >= plot_rect.left() + 24.0 && x <= plot_rect.right() - 24.0 {
            plot_painter.line_segment(
                [Pos2::new(x, plot_rect.top()), Pos2::new(x, plot_rect.bottom())],
                Stroke::new(1.0_f32, palette.grid),
            );
            let label = format_axis_time(ts as i64, span_ms);
            painter.text(
                Pos2::new(x, axis_rect.center().y),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(11.0),
                palette.text_secondary,
            );
        }
        ts += step;
    }
}

fn format_axis_time(ts_ms: i64, span_ms: f64) -> String {
    let dt: DateTime<Local> = match Local.timestamp_millis_opt(ts_ms).single() {
        Some(d) => d,
        None => return String::new(),
    };
    if span_ms <= 86_400_000.0 * 1.5 {
        dt.format("%H:%M").to_string()
    } else if span_ms <= 86_400_000.0 * 45.0 {
        dt.format("%m-%d %H:%M").to_string()
    } else {
        dt.format("%Y-%m-%d").to_string()
    }
}

fn draw_candles_and_volume(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    candle_style: CandleStyle,
    palette: &ThemePalette,
) {
    if candles.is_empty() {
        return;
    }
    let bar_px = (transform.time_to_x(transform.viewport.t_min + interval_ms as f64)
        - transform.time_to_x(transform.viewport.t_min))
    .abs();
    let half_w = (bar_px * 0.36).clamp(1.0, 14.0);

    let mut max_vol = 0.0f64;
    for c in candles {
        let t = c.open_time as f64;
        if t >= transform.viewport.t_min - interval_ms as f64
            && t <= transform.viewport.t_max + interval_ms as f64
        {
            max_vol = max_vol.max(c.volume);
        }
    }
    let vol_max_h = plot_rect.height() * 0.16;

    for c in candles {
        let t = c.open_time as f64;
        if t < transform.viewport.t_min - interval_ms as f64
            || t > transform.viewport.t_max + interval_ms as f64
        {
            continue;
        }
        let x = transform.time_to_x(t);
        let is_bull = c.close >= c.open;
        let color = if is_bull { palette.bull } else { palette.bear };

        if max_vol > 0.0 {
            let vh = ((c.volume / max_vol) as f32 * vol_max_h).max(1.0);
            let vol_rect = Rect::from_min_max(
                Pos2::new(x - half_w, plot_rect.bottom() - vh),
                Pos2::new(x + half_w, plot_rect.bottom()),
            );
            let vol_color = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 56);
            painter.rect_filled(vol_rect, 0.0, vol_color);
        }

        let y_high = transform.price_to_y(c.high);
        let y_low = transform.price_to_y(c.low);
        let y_open = transform.price_to_y(c.open);
        let y_close = transform.price_to_y(c.close);

        let top = y_open.min(y_close);
        let bottom = y_open.max(y_close).max(top + 1.0);
        let body = Rect::from_min_max(Pos2::new(x - half_w, top), Pos2::new(x + half_w, bottom));

        let hollow =
            candle_style == CandleStyle::Hollow && is_bull && half_w >= 1.5 && (bottom - top) >= 2.0;
        if hollow {
            if y_high < top {
                painter.line_segment(
                    [Pos2::new(x, y_high), Pos2::new(x, top)],
                    Stroke::new(1.0_f32, color),
                );
            }
            if y_low > bottom {
                painter.line_segment(
                    [Pos2::new(x, bottom), Pos2::new(x, y_low)],
                    Stroke::new(1.0_f32, color),
                );
            }
            painter.rect_filled(body, 0.0, palette.plot_bg);
            painter.rect_stroke(body, 0.0, Stroke::new(1.2_f32, color));
        } else {
            painter.line_segment(
                [Pos2::new(x, y_high), Pos2::new(x, y_low)],
                Stroke::new(1.0_f32, color),
            );
            painter.rect_filled(body, 0.0, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_single_drawing(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    price_axis_rect: Rect,
    d: &Drawing,
    transform: &ChartTransform,
    selected: bool,
    palette: &ThemePalette,
) {
    let color = d.style.color32();
    let stroke = Stroke::new(
        if selected {
            d.style.stroke_width + 0.7
        } else {
            d.style.stroke_width
        },
        color,
    );

    match &d.kind {
        DrawingKind::HorizontalLine { price, start_ts_ms } => {
            let y = transform.price_to_y(*price);
            let x0 = start_ts_ms
                .map(|ts| transform.time_to_x(ts as f64).max(plot_rect.left()))
                .unwrap_or(plot_rect.left());
            let p1 = Pos2::new(x0, y);
            let p2 = Pos2::new(plot_rect.right(), y);
            draw_styled_line(plot_painter, p1, p2, stroke, d.style.dashed);
            if !d.note.is_empty() {
                plot_painter.text(
                    Pos2::new(x0 + 8.0, y - 4.0),
                    Align2::LEFT_BOTTOM,
                    &d.note,
                    FontId::proportional(12.0),
                    color,
                );
            }
            if y >= plot_rect.top() && y <= plot_rect.bottom() {
                draw_price_badge(
                    painter,
                    price_axis_rect,
                    y,
                    &format_price(*price),
                    color,
                    contrast_fg(color),
                    18.0,
                );
            }
        }
        DrawingKind::TrendLine {
            start,
            end,
            extend_right,
        } => {
            let a = transform.data_to_screen(start.ts_ms, start.price);
            let mut b = transform.data_to_screen(end.ts_ms, end.price);
            if *extend_right {
                let dir = b - a;
                if dir.x.abs() > 1e-3 && dir.x > 0.0 {
                    let t = (plot_rect.right() - a.x) / dir.x;
                    if t > 1.0 {
                        b = a + dir * t;
                    }
                }
            }
            draw_styled_line(plot_painter, a, b, stroke, d.style.dashed);
            if !d.note.is_empty() {
                plot_painter.text(
                    Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - 6.0),
                    Align2::CENTER_BOTTOM,
                    &d.note,
                    FontId::proportional(12.0),
                    color,
                );
            }
        }
        DrawingKind::Rectangle {
            start,
            end,
            show_midline,
        } => {
            let a = transform.data_to_screen(start.ts_ms, start.price);
            let b = transform.data_to_screen(end.ts_ms, end.price);
            let rect = Rect::from_two_pos(a, b);
            plot_painter.rect_filled(rect, 0.0, d.style.fill32());
            plot_painter.rect_stroke(rect, 0.0, stroke);
            if *show_midline {
                let mid_y = rect.center().y;
                plot_painter.extend(Shape::dashed_line(
                    &[Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)],
                    Stroke::new(1.0_f32, color.linear_multiply(0.8)),
                    4.0,
                    4.0,
                ));
            }
            if !d.note.is_empty() {
                plot_painter.text(
                    Pos2::new(rect.left() + 6.0, rect.top() + 4.0),
                    Align2::LEFT_TOP,
                    &d.note,
                    FontId::proportional(12.0),
                    color,
                );
            }
        }
        DrawingKind::PositionBox {
            is_long,
            entry,
            stop_price,
            target_price,
            end_ts_ms,
            risk_usdt,
        } => {
            let x0 = transform.time_to_x(entry.ts_ms as f64);
            let x1 = transform.time_to_x(*end_ts_ms as f64);
            let y_entry = transform.price_to_y(entry.price);
            let y_tp = transform.price_to_y(*target_price);
            let y_sl = transform.price_to_y(*stop_price);

            let tp_rect = Rect::from_two_pos(Pos2::new(x0, y_entry), Pos2::new(x1, y_tp));
            let sl_rect = Rect::from_two_pos(Pos2::new(x0, y_entry), Pos2::new(x1, y_sl));

            plot_painter.rect_filled(
                tp_rect,
                0.0,
                Color32::from_rgba_unmultiplied(palette.bull.r(), palette.bull.g(), palette.bull.b(), 44),
            );
            plot_painter.rect_filled(
                sl_rect,
                0.0,
                Color32::from_rgba_unmultiplied(palette.bear.r(), palette.bear.g(), palette.bear.b(), 44),
            );
            plot_painter.rect_stroke(tp_rect, 0.0, Stroke::new(1.0_f32, palette.bull));
            plot_painter.rect_stroke(sl_rect, 0.0, Stroke::new(1.0_f32, palette.bear));
            plot_painter.line_segment(
                [Pos2::new(x0, y_entry), Pos2::new(x1, y_entry)],
                Stroke::new(1.4_f32, palette.position_entry_line),
            );

            let m = calc_position_metrics(*is_long, entry.price, *stop_price, *target_price, *risk_usdt);
            let side = if *is_long { "做多" } else { "做空" };
            let label = format!(
                "{side} | R:R {:.2} | TP +{:.2}% | SL -{:.2}% | 建议仓位 {:.0} U ({:.4})",
                m.rr_ratio, m.target_pct, m.stop_pct, m.position_usdt, m.qty
            );
            let galley = plot_painter.layout_no_wrap(
                label,
                FontId::proportional(11.5),
                palette.position_label_fg,
            );
            let pill_min = Pos2::new(x0.min(x1) + 4.0, y_entry - galley.size().y - 8.0);
            let pill_rect = Rect::from_min_size(pill_min, galley.size() + Vec2::new(10.0, 4.0));
            plot_painter.rect_filled(pill_rect, Rounding::same(4.0), palette.position_label_bg);
            plot_painter.galley(pill_rect.min + Vec2::new(5.0, 2.0), galley, palette.position_label_fg);
        }
    }

    if selected {
        for h in d.handles(transform) {
            plot_painter.circle_filled(h, 4.5, palette.handle_fill);
            plot_painter.circle_stroke(h, 4.5, Stroke::new(1.5_f32, palette.handle_stroke));
        }
    }
}

fn draw_styled_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, dashed: bool) {
    if dashed {
        painter.extend(Shape::dashed_line(&[a, b], stroke, 6.0, 4.0));
    } else {
        painter.line_segment([a, b], stroke);
    }
}

fn draw_measure_overlay(
    painter: &egui::Painter,
    start: Anchor,
    end: Anchor,
    transform: &ChartTransform,
    interval_ms: i64,
    palette: &ThemePalette,
) {
    let a = transform.data_to_screen(start.ts_ms, start.price);
    let b = transform.data_to_screen(end.ts_ms, end.price);
    let rect = Rect::from_two_pos(a, b);
    let dp = end.price - start.price;
    let pct = (dp / start.price.max(1e-9)) * 100.0;
    let is_up = dp >= 0.0;
    let accent = if is_up { palette.bull } else { palette.bear };
    painter.rect_filled(
        rect,
        0.0,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36),
    );
    painter.rect_stroke(rect, 0.0, Stroke::new(1.2_f32, accent));

    let dt_ms = (end.ts_ms - start.ts_ms).abs();
    let bars = (dt_ms / interval_ms.max(1)).max(0);
    let mins = dt_ms / 60_000;
    let dur = if mins >= 1440 {
        format!("{}天{}小时", mins / 1440, (mins % 1440) / 60)
    } else if mins >= 60 {
        format!("{}小时{}分", mins / 60, mins % 60)
    } else {
        format!("{mins}分")
    };
    let text = format!(
        "{:+} ({:+.2}%)\n{} 根K线 · {}",
        format_price(dp),
        pct,
        bars,
        dur
    );
    let box_pos = Pos2::new(rect.center().x, rect.bottom() + 14.0);
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), Color32::WHITE);
    let bg = Rect::from_center_size(box_pos, galley.size() + Vec2::new(12.0, 8.0));
    painter.rect_filled(bg, Rounding::same(5.0), accent);
    painter.galley(bg.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
}

fn draw_price_badge(
    painter: &egui::Painter,
    axis_rect: Rect,
    y: f32,
    text: &str,
    bg: Color32,
    fg: Color32,
    height: f32,
) {
    let rect = Rect::from_min_max(
        Pos2::new(axis_rect.left() + 2.0, y - height * 0.5),
        Pos2::new(axis_rect.right() - 2.0, y + height * 0.5),
    );
    painter.rect_filled(rect, Rounding::same(3.0), bg);
    painter.text(
        Pos2::new(rect.left() + 5.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::monospace(10.5),
        fg,
    );
}

fn draw_time_badge(
    painter: &egui::Painter,
    axis_rect: Rect,
    x: f32,
    ts_ms: i64,
    palette: &ThemePalette,
) {
    let label = Local
        .timestamp_millis_opt(ts_ms)
        .single()
        .map(|d| d.format("%m-%d %H:%M").to_string())
        .unwrap_or_default();
    let rect = Rect::from_center_size(
        Pos2::new(x, axis_rect.center().y),
        Vec2::new(92.0, axis_rect.height() - 4.0),
    );
    painter.rect_filled(rect, Rounding::same(3.0), palette.crosshair_badge_bg);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(10.5),
        palette.crosshair_badge_fg,
    );
}

fn draw_ohlc_hud(
    painter: &egui::Painter,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    candle: Option<Candle>,
    palette: &ThemePalette,
) {
    let header = format!("{} · {} · Binance 永续", symbol, tf.as_str());
    let (metrics, val_color) = if let Some(c) = candle {
        let chg = ((c.close - c.open) / c.open.max(1e-9)) * 100.0;
        let col = if c.close >= c.open {
            palette.bull
        } else {
            palette.bear
        };
        (
            format!(
                "开 {}   高 {}   低 {}   收 {}  ({:+.2}%)   量 {}",
                format_price(c.open),
                format_price(c.high),
                format_price(c.low),
                format_price(c.close),
                chg,
                format_volume(c.volume)
            ),
            col,
        )
    } else {
        (String::new(), palette.text_secondary)
    };

    let head_galley =
        painter.layout_no_wrap(header, FontId::proportional(12.5), palette.text_primary);
    let metrics_galley =
        painter.layout_no_wrap(metrics, FontId::monospace(11.5), val_color);

    let gap = if metrics_galley.size().x > 0.0 { 12.0 } else { 0.0 };
    let total_w = head_galley.size().x + gap + metrics_galley.size().x + 20.0;
    let total_h = head_galley.size().y.max(metrics_galley.size().y) + 10.0;
    let bg_rect = Rect::from_min_size(
        Pos2::new(plot_rect.left() + 10.0, plot_rect.top() + 8.0),
        Vec2::new(total_w, total_h),
    );
    painter.rect_filled(bg_rect, Rounding::same(6.0), palette.hud_bg);
    painter.rect_stroke(bg_rect, Rounding::same(6.0), Stroke::new(1.0_f32, palette.border));

    let head_pos = Pos2::new(
        bg_rect.left() + 10.0,
        bg_rect.center().y - head_galley.size().y * 0.5,
    );
    let metrics_pos = Pos2::new(
        head_pos.x + head_galley.size().x + gap,
        bg_rect.center().y - metrics_galley.size().y * 0.5,
    );
    painter.galley(head_pos, head_galley, palette.text_primary);
    if gap > 0.0 {
        painter.galley(metrics_pos, metrics_galley, val_color);
    }
}

fn render_drawing_popup(
    ctx: &egui::Context,
    edit_id: u64,
    pos: Pos2,
    drawings: &mut DrawingStore,
    out: &mut ChartRenderOutput,
) -> bool {
    let mut close = false;
    let mut delete_now = false;
    let Some(drawing) = drawings.get_mut(edit_id) else {
        return true;
    };

    egui::Window::new("画线属性")
        .id(egui::Id::new("drawing_props_window"))
        .fixed_pos(pos)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("颜色:");
                const PRESETS: [[u8; 4]; 6] = [
                    [41, 98, 255, 255],
                    [255, 193, 7, 255],
                    [38, 166, 154, 255],
                    [239, 83, 80, 255],
                    [186, 104, 200, 255],
                    [224, 224, 224, 255],
                ];
                for c in PRESETS {
                    let c32 = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                    ui.painter().rect_filled(rect, 3.0, c32);
                    if resp.clicked() {
                        drawing.style.color = c;
                        out.drawings_dirty = true;
                    }
                }
            });

            if ui
                .add(egui::Slider::new(&mut drawing.style.stroke_width, 1.0..=5.0).text("线宽"))
                .changed()
            {
                out.drawings_dirty = true;
            }
            if ui.checkbox(&mut drawing.style.dashed, "虚线").changed() {
                out.drawings_dirty = true;
            }
            if ui.checkbox(&mut drawing.locked, "锁定位置").changed() {
                out.drawings_dirty = true;
            }

            match &mut drawing.kind {
                DrawingKind::HorizontalLine { start_ts_ms, .. } => {
                    let mut is_ray = start_ts_ms.is_some();
                    if ui.checkbox(&mut is_ray, "向右射线").changed() {
                        *start_ts_ms = if is_ray {
                            Some(Local::now().timestamp_millis())
                        } else {
                            None
                        };
                        out.drawings_dirty = true;
                    }
                }
                DrawingKind::TrendLine { extend_right, .. } => {
                    if ui.checkbox(extend_right, "向右延长").changed() {
                        out.drawings_dirty = true;
                    }
                }
                DrawingKind::Rectangle { show_midline, .. } => {
                    if ui.checkbox(show_midline, "显示 50% 中轴线").changed() {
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
                    ui.horizontal(|ui| {
                        ui.label("单笔风险 (USDT):");
                        if ui
                            .add(egui::DragValue::new(risk_usdt).speed(5.0).range(1.0..=1_000_000.0))
                            .changed()
                        {
                            out.drawings_dirty = true;
                        }
                    });
                    if ui.button("按此仓位盒下单").clicked() {
                        let m = calc_position_metrics(
                            *is_long,
                            entry.price,
                            *stop_price,
                            *target_price,
                            *risk_usdt,
                        );
                        out.trade_action = Some(ChartTradeAction::OrderFromPositionBox {
                            entry_price: entry.price,
                            stop_price: *stop_price,
                            target_price: *target_price,
                            qty: m.qty,
                        });
                        close = true;
                    }
                }
            }

            ui.horizontal(|ui| {
                ui.label("备注:");
                if ui.text_edit_singleline(&mut drawing.note).changed() {
                    out.drawings_dirty = true;
                }
            });

            ui.collapsing("可见周期", |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tf in Timeframe::ALL {
                        let mut vis = (drawing.visible_tfs & tf.bit()) != 0;
                        if ui.checkbox(&mut vis, tf.as_str()).changed() {
                            if vis {
                                drawing.visible_tfs |= tf.bit();
                            } else {
                                drawing.visible_tfs &= !tf.bit();
                            }
                            out.drawings_dirty = true;
                        }
                    }
                });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("删除").clicked() {
                    delete_now = true;
                    close = true;
                }
                if ui.button("关闭").clicked() {
                    close = true;
                }
            });
        });

    if delete_now {
        if drawings.remove(edit_id) {
            out.drawings_dirty = true;
        }
    }
    close
}

fn position_close_btn_rect(plot_rect: Rect, y: f32) -> Rect {
    Rect::from_min_size(Pos2::new(plot_rect.right() - 48.0, y - 10.0), Vec2::new(42.0, 20.0))
}

fn order_cancel_btn_rect(plot_rect: Rect, y: f32) -> Rect {
    Rect::from_min_size(Pos2::new(plot_rect.right() - 28.0, y - 10.0), Vec2::new(22.0, 20.0))
}

fn hit_test_trade_buttons(
    symbol: &str,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    pos: Pos2,
    plot_rect: Rect,
    transform: &ChartTransform,
) -> Option<ChartTradeAction> {
    for p in positions {
        if !p.symbol.eq_ignore_ascii_case(symbol) {
            continue;
        }
        let y = transform.price_to_y(p.entry_price);
        if position_close_btn_rect(plot_rect, y).contains(pos) {
            return Some(ChartTradeAction::ClosePosition(p.clone()));
        }
    }
    for o in open_orders {
        if !o.symbol.eq_ignore_ascii_case(symbol) {
            continue;
        }
        let y = transform.price_to_y(o.display_price());
        if order_cancel_btn_rect(plot_rect, y).contains(pos) {
            return Some(ChartTradeAction::CancelOrder(o.clone()));
        }
    }
    None
}

fn hit_test_order_line(
    symbol: &str,
    open_orders: &[OpenOrder],
    pos: Pos2,
    transform: &ChartTransform,
) -> Option<OpenOrder> {
    for o in open_orders {
        if !o.symbol.eq_ignore_ascii_case(symbol) {
            continue;
        }
        let y = transform.price_to_y(o.display_price());
        if (pos.y - y).abs() <= 6.5 {
            return Some(o.clone());
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn draw_exchange_overlays(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    price_axis_rect: Rect,
    symbol: &str,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    dragging_order: Option<&(OpenOrder, f64)>,
    transform: &ChartTransform,
    palette: &ThemePalette,
) {
    for pos in positions {
        if !pos.symbol.eq_ignore_ascii_case(symbol) {
            continue;
        }
        let is_long = pos.position_amt > 0.0;
        let color = if is_long { palette.bull } else { palette.bear };
        let y = transform.price_to_y(pos.entry_price);
        if y >= plot_rect.top() && y <= plot_rect.bottom() {
            plot_painter.line_segment(
                [Pos2::new(plot_rect.left(), y), Pos2::new(plot_rect.right(), y)],
                Stroke::new(1.3_f32, color),
            );
            let side_txt = if is_long { "多" } else { "空" };
            let pnl_color = if pos.unrealized_pnl >= 0.0 {
                palette.bull
            } else {
                palette.bear
            };
            let info = format!(
                "{side_txt} {}x | {:.4} | 均价 {} | {:+.2} U",
                pos.leverage,
                pos.position_amt.abs(),
                format_price(pos.entry_price),
                pos.unrealized_pnl
            );
            let galley = plot_painter.layout_no_wrap(info, FontId::monospace(11.0), Color32::WHITE);
            let close_btn = position_close_btn_rect(plot_rect, y);
            let tag_rect = Rect::from_min_size(
                Pos2::new(close_btn.left() - galley.size().x - 14.0, y - 10.0),
                Vec2::new(galley.size().x + 12.0, 20.0),
            );
            plot_painter.rect_filled(tag_rect, Rounding::same(3.0), pnl_color);
            plot_painter.galley(
                Pos2::new(tag_rect.left() + 6.0, tag_rect.center().y - galley.size().y * 0.5),
                galley,
                Color32::WHITE,
            );
            plot_painter.rect_filled(close_btn, Rounding::same(3.0), Color32::from_rgb(51, 65, 85));
            plot_painter.text(
                close_btn.center(),
                Align2::CENTER_CENTER,
                "平仓",
                FontId::proportional(11.0),
                Color32::WHITE,
            );
            draw_price_badge(
                painter,
                price_axis_rect,
                y,
                &format_price(pos.entry_price),
                color,
                Color32::WHITE,
                18.0,
            );
        }

        if pos.liquidation_price > 0.0 {
            let ly = transform.price_to_y(pos.liquidation_price);
            if ly >= plot_rect.top() && ly <= plot_rect.bottom() {
                let liq_color = Color32::from_rgb(245, 158, 11);
                plot_painter.extend(Shape::dashed_line(
                    &[Pos2::new(plot_rect.left(), ly), Pos2::new(plot_rect.right(), ly)],
                    Stroke::new(1.1_f32, liq_color),
                    5.0,
                    4.0,
                ));
                plot_painter.text(
                    Pos2::new(plot_rect.right() - 10.0, ly - 3.0),
                    Align2::RIGHT_BOTTOM,
                    format!("强平 {}", format_price(pos.liquidation_price)),
                    FontId::proportional(11.0),
                    liq_color,
                );
                draw_price_badge(
                    painter,
                    price_axis_rect,
                    ly,
                    &format_price(pos.liquidation_price),
                    liq_color,
                    Color32::BLACK,
                    18.0,
                );
            }
        }
    }

    for ord in open_orders {
        if !ord.symbol.eq_ignore_ascii_case(symbol) {
            continue;
        }
        let price = dragging_order
            .filter(|(d, _)| d.order_id == ord.order_id)
            .map(|(_, p)| *p)
            .unwrap_or_else(|| ord.display_price());
        if price <= 0.0 {
            continue;
        }
        let y = transform.price_to_y(price);
        if y < plot_rect.top() || y > plot_rect.bottom() {
            continue;
        }
        let color = match ord.order_type.as_str() {
            "STOP_MARKET" | "STOP" => Color32::from_rgb(245, 158, 11),
            "TAKE_PROFIT_MARKET" | "TAKE_PROFIT" => Color32::from_rgb(14, 165, 233),
            _ if ord.side == "BUY" => palette.bull,
            _ => palette.bear,
        };
        plot_painter.extend(Shape::dashed_line(
            &[Pos2::new(plot_rect.left(), y), Pos2::new(plot_rect.right(), y)],
            Stroke::new(1.2_f32, color),
            5.0,
            3.0,
        ));

        let side_cn = if ord.side == "BUY" { "买" } else { "卖" };
        let info = format!("{} {side_cn} {:.4}", ord.type_cn(), ord.orig_qty);
        let galley = plot_painter.layout_no_wrap(info, FontId::monospace(10.5), Color32::WHITE);
        let cancel_btn = order_cancel_btn_rect(plot_rect, y);
        let tag_rect = Rect::from_min_size(
            Pos2::new(cancel_btn.left() - galley.size().x - 12.0, y - 10.0),
            Vec2::new(galley.size().x + 10.0, 20.0),
        );
        plot_painter.rect_filled(tag_rect, Rounding::same(3.0), color);
        plot_painter.galley(
            Pos2::new(tag_rect.left() + 5.0, tag_rect.center().y - galley.size().y * 0.5),
            galley,
            Color32::WHITE,
        );
        plot_painter.rect_filled(cancel_btn, Rounding::same(3.0), Color32::from_rgb(51, 65, 85));
        plot_painter.text(
            cancel_btn.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(13.0),
            Color32::WHITE,
        );
        draw_price_badge(
            painter,
            price_axis_rect,
            y,
            &format_price(price),
            color,
            contrast_fg(color),
            18.0,
        );
    }
}
