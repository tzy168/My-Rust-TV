use crate::chart::render::draw_dashed_segment;
use crate::model::format_price;
use crate::theme::{contrast_fg, draw_close_icon, top_icon_button, ThemePalette};
use crate::transform::ChartTransform;
use egui::{Align2, Color32, FontId, Frame, Margin, Pos2, Rect, RichText, Rounding, Stroke, Vec2};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalReason {
    /// 信号标题（如 "PA · 20 根均线缺口做多"）
    pub title: String,
    /// 市场周期与背景（Al Brooks Context / Market Cycle）
    pub context: String,
    /// 触发形态与核心理由（Setup）
    pub setup: String,
    /// 信号 K 线质量评估（Signal Bar）
    pub signal_bar: String,
    /// 止损 / 目标与交易者方程说明
    pub management: String,
    /// 关联 PA 术语 ID（可选，用于一键跳转术语速查）
    pub glossary_id: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalReasonAction {
    None,
    Close,
    OpenGlossary(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradePlanStatus {
    Active,
    TargetHit,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignalPlanSource {
    Pa,
    Smc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SignalPlanKey {
    pub source: SignalPlanSource,
    pub signal_time: i64,
    pub is_long: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignalTradePlan {
    pub source: SignalPlanSource,
    /// 右上角常驻策略来源简称（如 "PA · 20GB"、"ICT · 2022"）
    pub strategy_badge: &'static str,
    pub label: &'static str,
    pub target_reason: &'static str,
    pub is_long: bool,
    pub signal_time: i64,
    pub end_time: i64,
    pub entry: f64,
    pub stop: f64,
    pub target: f64,
    pub rr_ratio: f64,
    pub quality: u8,
    pub status: TradePlanStatus,
    pub reason: Arc<SignalReason>,
}

impl SignalTradePlan {
    pub fn key(&self) -> SignalPlanKey {
        SignalPlanKey {
            source: self.source,
            signal_time: self.signal_time,
            is_long: self.is_long,
        }
    }

    /// 计算盈亏比框在图表上的可见边界（用于命中检测与绘制）
    pub fn screen_rect(
        &self,
        plot_rect: Rect,
        transform: &ChartTransform,
        interval_ms: i64,
    ) -> Option<Rect> {
        let ext_bars = if self.status == TradePlanStatus::Active {
            5.0
        } else {
            1.5
        };
        let end_t = self.end_time as f64 + interval_ms as f64 * ext_bars;
        let start_t = self.signal_time as f64;
        if end_t < transform.viewport.t_min || start_t > transform.viewport.t_max {
            return None;
        }
        let x1 = transform.time_to_x(start_t).max(plot_rect.left());
        let x2 = transform.time_to_x(end_t).min(plot_rect.right());
        if x2 <= x1 + 4.0 {
            return None;
        }
        let y_entry = transform.price_to_y(self.entry);
        let y_stop = transform.price_to_y(self.stop);
        let y_target = transform.price_to_y(self.target);
        let raw = Rect::from_min_max(
            Pos2::new(x1, y_entry.min(y_stop).min(y_target)),
            Pos2::new(x2, y_entry.max(y_stop).max(y_target)),
        );
        let visible = raw.intersect(plot_rect);
        visible.is_positive().then_some(visible)
    }

    /// 选中后右上角感叹号按钮的可视绘制区域
    pub fn info_btn_rect(
        &self,
        plot_rect: Rect,
        transform: &ChartTransform,
        interval_ms: i64,
        touch_ui: bool,
    ) -> Option<Rect> {
        let total_rect = self.screen_rect(plot_rect, transform, interval_ms)?;
        let size = if touch_ui { 20.0 } else { 16.0 };
        let right = (total_rect.right() - 3.0)
            .min(plot_rect.right() - 4.0)
            .max(plot_rect.left() + size + 4.0);
        let top = (total_rect.top() + 3.0).clamp(
            plot_rect.top() + 3.0,
            (plot_rect.bottom() - size - 3.0).max(plot_rect.top() + 3.0),
        );
        Some(Rect::from_min_size(
            Pos2::new(right - size, top),
            Vec2::splat(size),
        ))
    }

    /// 感叹号按钮命中测试（触控模式下自动放宽热区）
    pub fn hit_test_info_btn(
        &self,
        pos: Pos2,
        plot_rect: Rect,
        transform: &ChartTransform,
        interval_ms: i64,
        touch_ui: bool,
    ) -> bool {
        let Some(rect) = self.info_btn_rect(plot_rect, transform, interval_ms, touch_ui) else {
            return false;
        };
        let pad = if touch_ui { 8.0 } else { 4.0 };
        rect.expand(pad).contains(pos)
    }

    pub fn hit_test(
        &self,
        pos: Pos2,
        plot_rect: Rect,
        transform: &ChartTransform,
        interval_ms: i64,
        touch_ui: bool,
    ) -> bool {
        let Some(rect) = self.screen_rect(plot_rect, transform, interval_ms) else {
            return false;
        };
        let pad_x = if touch_ui { 6.0 } else { 2.0 };
        let min_h = if touch_ui { 28.0 } else { 18.0 };
        let pad_y = ((min_h - rect.height()) * 0.5).max(if touch_ui { 4.0 } else { 2.0 });
        rect.expand2(Vec2::new(pad_x, pad_y)).contains(pos)
    }
}

fn draw_exclamation_badge(
    painter: &egui::Painter,
    rect: Rect,
    hovered: bool,
    reason_open: bool,
    palette: &ThemePalette,
) {
    let center = rect.center();
    let radius = rect.width() * 0.5;
    if reason_open || hovered {
        painter.circle_filled(
            center,
            radius + 2.5,
            Color32::from_rgba_unmultiplied(
                palette.accent.r(),
                palette.accent.g(),
                palette.accent.b(),
                if reason_open { 72 } else { 48 },
            ),
        );
    }
    let bg = if reason_open || hovered {
        palette.accent
    } else {
        Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            225,
        )
    };
    painter.circle_filled(center, radius, bg);
    let fg = contrast_fg(palette.accent);
    // 矢量绘制感叹号（竖杠 + 圆点），确保各平台字体下清晰锐利
    let stem_top = center.y - radius * 0.48;
    let stem_bot = center.y + radius * 0.14;
    painter.line_segment(
        [Pos2::new(center.x, stem_top), Pos2::new(center.x, stem_bot)],
        Stroke::new((radius * 0.24).clamp(1.6, 2.2), fg),
    );
    painter.circle_filled(
        Pos2::new(center.x, center.y + radius * 0.46),
        (radius * 0.14).clamp(1.1, 1.5),
        fg,
    );
}

fn draw_plan_tag(
    painter: &egui::Painter,
    right_x: f32,
    y: f32,
    text: &str,
    bg: Color32,
    plot_rect: Rect,
) {
    if y < plot_rect.top() + 8.0 || y > plot_rect.bottom() - 8.0 {
        return;
    }
    let galley = painter.layout_no_wrap(
        text.to_string(),
        FontId::proportional(10.0),
        Color32::PLACEHOLDER,
    );
    let w = galley.size().x + 10.0;
    let h = 15.5_f32;
    let right = right_x.min(plot_rect.right() - 4.0);
    let left = (right - w).max(plot_rect.left() + 4.0);
    let rect = Rect::from_min_size(Pos2::new(left, y - h * 0.5), Vec2::new(w, h));
    painter.rect_filled(rect, Rounding::same(3.5), bg);
    painter.galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        contrast_fg(bg),
    );
}

/// 绘制只读信号盈亏比框：
/// - 不可删除、不可拖拽；
/// - 未选中时保持清爽无边框色块 + 入场中线 + 右上角常驻小巧策略角标；
/// - 点击选中后高亮柔和边框、右上角展示 `!` 原因感叹号按钮并展开完整入场 / 止盈 / 止损 / 盈亏比详情。
#[allow(clippy::too_many_arguments)]
pub fn draw_signal_trade_plan(
    painter: &egui::Painter,
    plot_rect: Rect,
    transform: &ChartTransform,
    interval_ms: i64,
    plan: &SignalTradePlan,
    selected: bool,
    reason_open: bool,
    info_hovered: bool,
    touch_ui: bool,
    is_dark: bool,
    palette: &ThemePalette,
) {
    let Some(total_rect) = plan.screen_rect(plot_rect, transform, interval_ms) else {
        return;
    };

    let x1 = total_rect.left();
    let x2 = total_rect.right();
    let y_entry = transform.price_to_y(plan.entry);
    let y_stop = transform.price_to_y(plan.stop);
    let y_target = transform.price_to_y(plan.target);

    let (tp_alpha, sl_alpha, line_alpha) = if plan.status == TradePlanStatus::Active {
        let sel_boost = if selected { 10u8 } else { 0u8 };
        let quality_bonus = if plan.quality >= 3 {
            5u8
        } else if plan.quality == 2 {
            2u8
        } else {
            0u8
        };
        if is_dark {
            (
                24u8 + quality_bonus + sel_boost,
                22u8 + sel_boost,
                if selected { 225u8 } else { 175u8 },
            )
        } else {
            (
                22u8 + quality_bonus + sel_boost,
                20u8 + sel_boost,
                if selected { 230u8 } else { 185u8 },
            )
        }
    } else if is_dark {
        (
            if selected { 22u8 } else { 13u8 },
            if selected { 20u8 } else { 12u8 },
            if selected { 175u8 } else { 115u8 },
        )
    } else {
        (
            if selected { 20u8 } else { 12u8 },
            if selected { 18u8 } else { 11u8 },
            if selected { 180u8 } else { 120u8 },
        )
    };

    let tp_rect = Rect::from_min_max(
        Pos2::new(x1, y_entry.min(y_target)),
        Pos2::new(x2, y_entry.max(y_target)),
    )
    .intersect(plot_rect);
    if tp_rect.is_positive() {
        painter.rect_filled(
            tp_rect,
            0.0,
            Color32::from_rgba_unmultiplied(
                palette.bull.r(),
                palette.bull.g(),
                palette.bull.b(),
                tp_alpha,
            ),
        );
    }

    let sl_rect = Rect::from_min_max(
        Pos2::new(x1, y_entry.min(y_stop)),
        Pos2::new(x2, y_entry.max(y_stop)),
    )
    .intersect(plot_rect);
    if sl_rect.is_positive() {
        painter.rect_filled(
            sl_rect,
            0.0,
            Color32::from_rgba_unmultiplied(
                palette.bear.r(),
                palette.bear.g(),
                palette.bear.b(),
                sl_alpha,
            ),
        );
    }

    let tp_col = Color32::from_rgba_unmultiplied(
        palette.bull.r(),
        palette.bull.g(),
        palette.bull.b(),
        line_alpha,
    );
    let sl_col = Color32::from_rgba_unmultiplied(
        palette.bear.r(),
        palette.bear.g(),
        palette.bear.b(),
        line_alpha,
    );
    let entry_col = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        line_alpha,
    );

    // 入场基准线常驻（精致轻量）
    if y_entry >= plot_rect.top() && y_entry <= plot_rect.bottom() {
        draw_dashed_segment(
            painter,
            Pos2::new(x1, y_entry),
            Pos2::new(x2, y_entry),
            Stroke::new(if selected { 1.25_f32 } else { 1.0_f32 }, entry_col),
            4.0,
            3.0,
        );
    }

    // 选中时显示柔和边框与 TP/SL 细线，强化焦点反馈
    if selected {
        let outline_col = Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            if is_dark { 155u8 } else { 165u8 },
        );
        painter.rect_stroke(
            total_rect,
            Rounding::same(2.0),
            Stroke::new(1.0_f32, outline_col),
        );
        if y_target >= plot_rect.top() && y_target <= plot_rect.bottom() {
            painter.line_segment(
                [Pos2::new(x1, y_target), Pos2::new(x2, y_target)],
                Stroke::new(1.1_f32, tp_col),
            );
        }
        if y_stop >= plot_rect.top() && y_stop <= plot_rect.bottom() {
            painter.line_segment(
                [Pos2::new(x1, y_stop), Pos2::new(x2, y_stop)],
                Stroke::new(1.1_f32, sl_col),
            );
        }
    }

    // 选中后右上角感叹号按钮（点击展开信号原因）
    let info_rect = if selected {
        plan.info_btn_rect(plot_rect, transform, interval_ms, touch_ui)
    } else {
        None
    };

    // 右上角常驻小巧策略角标（选中时自动避让感叹号按钮，置于其左侧）
    let mut top_guard_rect: Option<Rect> = info_rect;
    if total_rect.width() >= 28.0 && total_rect.height() >= 14.0 {
        let badge_galley = painter.layout_no_wrap(
            plan.strategy_badge.to_string(),
            FontId::proportional(9.0),
            Color32::PLACEHOLDER,
        );
        let bw = badge_galley.size().x + 8.0;
        let bh = 14.0_f32;
        let bright = if let Some(ir) = info_rect {
            (ir.left() - 4.0).max(plot_rect.left() + bw + 3.0)
        } else {
            (total_rect.right() - 3.0).min(plot_rect.right() - 3.0)
        };
        let bleft = (bright - bw).max(plot_rect.left() + 3.0);
        let btop = if let Some(ir) = info_rect {
            (ir.center().y - bh * 0.5).clamp(plot_rect.top() + 2.0, plot_rect.bottom() - bh - 2.0)
        } else {
            (total_rect.top() + 3.0).clamp(plot_rect.top() + 2.0, plot_rect.bottom() - bh - 2.0)
        };
        let brect = Rect::from_min_size(Pos2::new(bleft, btop), Vec2::new(bw, bh));

        let badge_bg = if is_dark {
            Color32::from_rgba_unmultiplied(15, 23, 42, if selected { 215 } else { 165 })
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, if selected { 225 } else { 185 })
        };
        let badge_border = Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            if selected { 170 } else { 95 },
        );
        let badge_fg = if plan.status == TradePlanStatus::Active || selected {
            palette.text_primary
        } else {
            palette.text_secondary
        };

        painter.rect_filled(brect, Rounding::same(3.0), badge_bg);
        painter.rect_stroke(
            brect,
            Rounding::same(3.0),
            Stroke::new(0.8_f32, badge_border),
        );
        painter.galley(
            Pos2::new(
                brect.center().x - badge_galley.size().x * 0.5,
                brect.center().y - badge_galley.size().y * 0.5,
            ),
            badge_galley,
            badge_fg,
        );
        top_guard_rect = Some(match top_guard_rect {
            Some(prev) => prev.union(brect),
            None => brect,
        });
    }

    if let Some(ir) = info_rect {
        draw_exclamation_badge(painter, ir, info_hovered, reason_open, palette);
    }

    if !selected {
        return;
    }

    // 选中后展开详细信息：方向、策略、价位、百分比与动态盈亏比
    let dir_txt = if plan.is_long { "做多" } else { "做空" };
    let quality_suffix = if plan.quality >= 3 { " [强]" } else { "" };
    let tp_pct = ((plan.target - plan.entry).abs() / plan.entry.max(1e-9)) * 100.0;
    let sl_pct = ((plan.entry - plan.stop).abs() / plan.entry.max(1e-9)) * 100.0;
    let tp_text = match plan.status {
        TradePlanStatus::TargetHit => {
            format!(
                "已止盈 {:.1}R · {}",
                plan.rr_ratio,
                format_price(plan.target)
            )
        }
        _ => format!(
            "TP {} {:.1}R · {} (+{:.2}%)",
            plan.target_reason,
            plan.rr_ratio,
            format_price(plan.target),
            tp_pct
        ),
    };
    let sl_text = match plan.status {
        TradePlanStatus::Stopped => format!("已止损 · {}", format_price(plan.stop)),
        _ => format!("SL · {} (-{:.2}%)", format_price(plan.stop), sl_pct),
    };
    let entry_text = format!(
        "{dir_txt} {}{} · {}",
        plan.label,
        quality_suffix,
        format_price(plan.entry)
    );

    let default_right = x2 - 3.0;
    let min_gap = 17.0_f32;

    // 避免与右上角策略角标及感叹号按钮重叠：自动左移至其左侧
    let right_avoiding_badge = |y: f32| -> f32 {
        if let Some(gr) = top_guard_rect {
            if (y - gr.center().y).abs() < 16.0 {
                return (gr.left() - 4.0).max(plot_rect.left() + 40.0);
            }
        }
        default_right
    };

    draw_plan_tag(
        painter,
        right_avoiding_badge(y_entry),
        y_entry,
        &entry_text,
        entry_col,
        plot_rect,
    );
    if (y_target - y_entry).abs() >= min_gap {
        draw_plan_tag(
            painter,
            right_avoiding_badge(y_target),
            y_target,
            &tp_text,
            tp_col,
            plot_rect,
        );
    }
    if (y_stop - y_entry).abs() >= min_gap {
        draw_plan_tag(
            painter,
            right_avoiding_badge(y_stop),
            y_stop,
            &sl_text,
            sl_col,
            plot_rect,
        );
    }

    // 右下角轻量只读提示，让用户明确该计划框为策略生成不可删除
    if total_rect.width() >= 90.0 && total_rect.height() >= 42.0 {
        let hint_col = Color32::from_rgba_unmultiplied(
            palette.text_muted.r(),
            palette.text_muted.g(),
            palette.text_muted.b(),
            175,
        );
        let hint_y = (total_rect.bottom() - 4.0).min(plot_rect.bottom() - 4.0);
        if (hint_y - y_stop).abs() > 14.0 && (hint_y - y_target).abs() > 14.0 {
            painter.text(
                Pos2::new(total_rect.left() + 5.0, hint_y),
                Align2::LEFT_BOTTOM,
                "策略参考 · 点右上角 ! 查看原因",
                FontId::proportional(9.0),
                hint_col,
            );
        }
    }
}

/// 渲染信号原因悬浮卡片（供点击盈亏比框右上角 `!` 按钮或任意信号胶囊时展示）
pub fn render_signal_reason_popover(
    ctx: &egui::Context,
    anchor_pos: Pos2,
    is_long: bool,
    badge: &str,
    reason: &SignalReason,
    palette: &ThemePalette,
) -> SignalReasonAction {
    let mut action = SignalReasonAction::None;
    let screen = ctx.screen_rect();
    let card_w = 310.0_f32.min((screen.width() - 24.0).max(230.0));
    let max_body_h = (screen.height() - 120.0).clamp(150.0, 340.0);
    let est_h = (max_body_h + 76.0).min(screen.height() - 24.0);

    // 优先贴在锚点右侧或左下角，严格钳制在屏幕可视区内
    let preferred_x = if anchor_pos.x + 12.0 + card_w <= screen.right() - 10.0 {
        anchor_pos.x + 10.0
    } else {
        anchor_pos.x - card_w - 8.0
    };
    let pos = Pos2::new(
        preferred_x.clamp(
            screen.left() + 10.0,
            (screen.right() - card_w - 10.0).max(screen.left() + 10.0),
        ),
        (anchor_pos.y + 8.0).clamp(
            screen.top() + 10.0,
            (screen.bottom() - est_h - 10.0).max(screen.top() + 10.0),
        ),
    );

    let dir_col = if is_long { palette.bull } else { palette.bear };
    let dir_label = if is_long { "做多" } else { "做空" };
    let is_dark = palette.plot_bg.r() < 128;

    egui::Area::new(egui::Id::new("signal_reason_popover"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            Frame::none()
                .fill(palette.panel_bg)
                .stroke(Stroke::new(1.0_f32, palette.border_strong))
                .rounding(Rounding::same(10.0))
                .shadow(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 18.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, if is_dark { 115 } else { 32 }),
                })
                .inner_margin(Margin::symmetric(12.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width(card_w - 24.0);
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

                    // Header
                    ui.horizontal(|ui| {
                        Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(
                                dir_col.r(),
                                dir_col.g(),
                                dir_col.b(),
                                if is_dark { 42 } else { 26 },
                            ))
                            .rounding(Rounding::same(4.0))
                            .inner_margin(Margin::symmetric(5.0, 1.5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(dir_label).size(10.5).strong().color(dir_col),
                                );
                            });
                        Frame::none()
                            .fill(palette.active_fill)
                            .rounding(Rounding::same(4.0))
                            .inner_margin(Margin::symmetric(5.0, 1.5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(badge)
                                        .size(10.2)
                                        .strong()
                                        .color(palette.active_text),
                                );
                            });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if top_icon_button(ui, false, "关闭 (Esc)", palette, draw_close_icon)
                                .clicked()
                            {
                                action = SignalReasonAction::Close;
                            }
                        });
                    });

                    ui.label(
                        RichText::new(&reason.title)
                            .size(12.8)
                            .strong()
                            .color(palette.text_primary),
                    );

                    let (div_r, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 1.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(div_r, 0.0, palette.border);

                    egui::ScrollArea::vertical()
                        .id_salt("signal_reason_body_scroll")
                        .max_height(max_body_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for (section, content) in [
                                ("市场背景", reason.context.as_str()),
                                ("触发逻辑", reason.setup.as_str()),
                                ("信号 K 线", reason.signal_bar.as_str()),
                                ("风控与目标", reason.management.as_str()),
                            ] {
                                if content.is_empty() {
                                    continue;
                                }
                                Frame::none()
                                    .fill(palette.surface_bg)
                                    .rounding(Rounding::same(7.0))
                                    .inner_margin(Margin::symmetric(9.0, 6.5))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(section)
                                                .size(10.5)
                                                .strong()
                                                .color(palette.text_secondary),
                                        );
                                        ui.label(
                                            RichText::new(content)
                                                .size(11.5)
                                                .color(palette.text_primary),
                                        );
                                    });
                            }
                        });

                    if let Some(term_id) = reason.glossary_id {
                        ui.add_space(2.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let btn = ui.add(
                                egui::Button::new(
                                    RichText::new("查看对应术语解析 →")
                                        .size(11.0)
                                        .color(palette.active_text),
                                )
                                .fill(palette.active_fill)
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(0.0, 24.0)),
                            );
                            if btn.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if btn.clicked() {
                                action = SignalReasonAction::OpenGlossary(term_id);
                            }
                        });
                    }
                });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::Viewport;

    #[test]
    fn test_signal_trade_plan_screen_rect_and_hit_test() {
        let plot_rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(800.0, 400.0));
        let vp = Viewport {
            t_min: 0.0,
            t_max: 10_000.0,
            p_min: 90.0,
            p_max: 120.0,
            log_scale: false,
            auto_fit_y: false,
        };
        let tf = ChartTransform::new(plot_rect, vp);
        let plan = SignalTradePlan {
            source: SignalPlanSource::Smc,
            strategy_badge: "ICT · 2022",
            label: "2022",
            target_reason: "DOL前高",
            is_long: true,
            signal_time: 2_000,
            end_time: 4_000,
            entry: 100.0,
            stop: 96.0,
            target: 112.0,
            rr_ratio: 3.0,
            quality: 2,
            status: TradePlanStatus::Active,
            reason: Arc::new(SignalReason {
                title: "ICT 2022 做多模型".into(),
                context: "扫荡卖方流动性 SSL 后向上突破结构".into(),
                setup: "位移腿形成 FVG，价格回踩折价区 FVG 企稳".into(),
                signal_bar: "确认阳线收高".into(),
                management: "目标锚定 DOL 前高，盈亏比 3.0R".into(),
                glossary_id: None,
            }),
        };

        let rect = plan
            .screen_rect(plot_rect, &tf, 1_000)
            .expect("visible plan rect");
        assert!(plan.hit_test(rect.center(), plot_rect, &tf, 1_000, false));
        assert!(!plan.hit_test(Pos2::new(10.0, 10.0), plot_rect, &tf, 1_000, false));
        let info_r = plan
            .info_btn_rect(plot_rect, &tf, 1_000, false)
            .expect("info exclamation button rect");
        assert!(plan.hit_test_info_btn(info_r.center(), plot_rect, &tf, 1_000, false));
        assert_eq!(plan.key().source, SignalPlanSource::Smc);
    }
}
