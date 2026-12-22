use crate::chart::ChartRenderOutput;
use crate::drawing::{calc_position_metrics, DrawingKind, DrawingStore};
use crate::model::Timeframe;
use chrono::Local;
use egui::{Color32, Pos2, Sense, Vec2};

use super::ChartTradeAction;

pub fn render_drawing_popup(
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
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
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
                        *start_ts_ms = is_ray.then(|| Local::now().timestamp_millis());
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
                            .add(
                                egui::DragValue::new(risk_usdt)
                                    .speed(5.0)
                                    .range(1.0..=1_000_000.0),
                            )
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

    if delete_now && drawings.remove(edit_id) {
        out.drawings_dirty = true;
    }
    close
}
