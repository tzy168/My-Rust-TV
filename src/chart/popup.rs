use crate::chart::ChartRenderOutput;
use crate::drawing::{calc_position_metrics, DrawingKind, DrawingStore, DrawingStyle};
use crate::model::Timeframe;
use crate::theme::{accent_button, ghost_button, tv_input_field, ThemePalette};
use egui::{Color32, Pos2, RichText, Rounding, Sense, Stroke, Vec2};

use super::ChartTradeAction;

#[allow(clippy::too_many_arguments)]
pub fn render_drawing_popup(
    ctx: &egui::Context,
    edit_id: u64,
    pos: Pos2,
    default_ray_ts_ms: i64,
    drawings: &mut DrawingStore,
    last_line_style: &mut Option<DrawingStyle>,
    palette: &ThemePalette,
    out: &mut ChartRenderOutput,
) -> bool {
    let mut close = false;
    let mut delete_now = false;
    let mut changed = false;
    let mut push_undo = false;
    let Some(mut draft) = drawings.get(edit_id).cloned() else {
        return true;
    };

    let screen = ctx.screen_rect();
    let popup_w = 250.0_f32.min((screen.width() - 16.0).max(200.0));
    let max_body_h = (screen.height() - 68.0).clamp(150.0, 360.0);
    let clamped_pos = Pos2::new(
        pos.x.clamp(
            screen.left() + 8.0,
            (screen.right() - popup_w - 16.0).max(screen.left() + 8.0),
        ),
        pos.y.clamp(
            screen.top() + 8.0,
            (screen.bottom() - max_body_h - 48.0).max(screen.top() + 8.0),
        ),
    );

    egui::Window::new(RichText::new("画线属性").size(13.0).strong())
        .id(egui::Id::new("drawing_props_window"))
        .fixed_pos(clamped_pos)
        .default_width(popup_w)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(max_body_h)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("颜色")
                                .size(12.0)
                                .color(palette.text_secondary),
                        );
                        ui.add_space(6.0);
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
                            let selected = draft.style.color == c;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                            ui.painter()
                                .rect_filled(rect.shrink(2.0), Rounding::same(5.0), c32);
                            if selected {
                                ui.painter().rect_stroke(
                                    rect,
                                    Rounding::same(6.0),
                                    Stroke::new(1.5_f32, palette.text_primary),
                                );
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() && draft.style.color != c {
                                draft.style.color = c;
                                push_undo = true;
                                changed = true;
                            }
                        }
                    });

                    let width_resp = ui.add(
                        egui::Slider::new(&mut draft.style.stroke_width, 1.0..=5.0).text("线宽"),
                    );
                    if width_resp.drag_started() || width_resp.gained_focus() {
                        push_undo = true;
                    }
                    if width_resp.changed() {
                        changed = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut draft.style.dashed, "虚线").changed() {
                            push_undo = true;
                            changed = true;
                        }
                        if ui.checkbox(&mut draft.locked, "锁定位置").changed() {
                            push_undo = true;
                            changed = true;
                        }
                    });

                    match &mut draft.kind {
                        DrawingKind::HorizontalLine { start_ts_ms, .. } => {
                            let mut is_ray = start_ts_ms.is_some();
                            if ui.checkbox(&mut is_ray, "向右射线").changed() {
                                *start_ts_ms = is_ray.then_some(default_ray_ts_ms);
                                push_undo = true;
                                changed = true;
                            }
                        }
                        DrawingKind::TrendLine { extend_right, .. } => {
                            if ui.checkbox(extend_right, "向右延长").changed() {
                                push_undo = true;
                                changed = true;
                            }
                        }
                        DrawingKind::Rectangle { show_midline, .. } => {
                            if ui.checkbox(show_midline, "显示 50% 中轴线").changed() {
                                push_undo = true;
                                changed = true;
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
                                ui.label(
                                    RichText::new("单笔风险 (U)")
                                        .size(12.0)
                                        .color(palette.text_secondary),
                                );
                                let risk_resp = ui.add(
                                    egui::DragValue::new(risk_usdt)
                                        .speed(5.0)
                                        .range(1.0..=1_000_000.0),
                                );
                                if risk_resp.drag_started() || risk_resp.gained_focus() {
                                    push_undo = true;
                                }
                                if risk_resp.changed() {
                                    changed = true;
                                }
                            });
                            if accent_button(
                                ui,
                                "按此仓位盒下单",
                                ui.available_width(),
                                28.0,
                                palette,
                            )
                            .clicked()
                            {
                                let m = calc_position_metrics(
                                    *is_long,
                                    entry.price,
                                    *stop_price,
                                    *target_price,
                                    *risk_usdt,
                                );
                                out.trade_action = Some(ChartTradeAction::OrderFromPositionBox {
                                    is_long: *is_long,
                                    entry_price: entry.price,
                                    stop_price: *stop_price,
                                    target_price: *target_price,
                                    qty: m.qty,
                                });
                                close = true;
                            }
                        }
                    }

                    ui.label(
                        RichText::new("备注")
                            .size(11.5)
                            .color(palette.text_secondary),
                    );
                    let note_resp = tv_input_field(
                        ui,
                        "drawing_note_input",
                        &mut draft.note,
                        "输入画线备注…",
                        false,
                        false,
                        palette,
                    );
                    if note_resp.gained_focus() {
                        push_undo = true;
                    }
                    if note_resp.changed() {
                        changed = true;
                    }

                    ui.collapsing(
                        RichText::new("可见周期")
                            .size(12.0)
                            .color(palette.text_secondary),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for tf in Timeframe::ALL {
                                    let mut vis = (draft.visible_tfs & tf.bit()) != 0;
                                    if ui.checkbox(&mut vis, tf.as_str()).changed() {
                                        if vis {
                                            draft.visible_tfs |= tf.bit();
                                        } else {
                                            draft.visible_tfs &= !tf.bit();
                                        }
                                        push_undo = true;
                                        changed = true;
                                    }
                                }
                            });
                        },
                    );

                    ui.separator();
                    ui.horizontal(|ui| {
                        let del_resp = ui.add_sized(
                            Vec2::new(64.0, 26.0),
                            egui::Button::new(RichText::new("删除").size(12.0).color(palette.bear))
                                .fill(Color32::from_rgba_unmultiplied(
                                    palette.bear.r(),
                                    palette.bear.g(),
                                    palette.bear.b(),
                                    24,
                                ))
                                .stroke(Stroke::new(1.0_f32, palette.bear.linear_multiply(0.5)))
                                .rounding(Rounding::same(7.0)),
                        );
                        if del_resp.clicked() {
                            delete_now = true;
                            close = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ghost_button(ui, "关闭", 64.0, 26.0, palette).clicked() {
                                close = true;
                            }
                        });
                    });
                });
        });

    if delete_now {
        if drawings.remove(edit_id) {
            out.drawings_dirty = true;
        }
    } else if push_undo || changed {
        if push_undo {
            drawings.push_undo_snapshot();
        }
        if changed {
            if !matches!(draft.kind, DrawingKind::PositionBox { .. }) {
                *last_line_style = Some(draft.style.clone());
            }
            if let Some(d) = drawings.get_mut(edit_id) {
                *d = draft;
            }
            out.drawings_dirty = true;
        }
    }
    close
}
