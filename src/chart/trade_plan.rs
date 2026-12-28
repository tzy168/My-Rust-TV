use crate::chart::render::draw_dashed_segment;
use crate::model::format_price;
use crate::theme::{contrast_fg, ThemePalette};
use crate::transform::ChartTransform;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};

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

#[derive(Debug, Clone, Copy, PartialEq)]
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
/// - 点击选中后高亮柔和边框并展开完整入场 / 止盈 / 止损 / 盈亏比详情。
#[allow(clippy::too_many_arguments)]
pub fn draw_signal_trade_plan(
    painter: &egui::Painter,
    plot_rect: Rect,
    transform: &ChartTransform,
    interval_ms: i64,
    plan: &SignalTradePlan,
    selected: bool,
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

    // 右上角常驻小巧策略角标（例如 "ICT · 2022" / "PA · 20GB"）
    let mut top_badge_rect: Option<Rect> = None;
    if total_rect.width() >= 28.0 && total_rect.height() >= 14.0 {
        let badge_galley = painter.layout_no_wrap(
            plan.strategy_badge.to_string(),
            FontId::proportional(9.0),
            Color32::PLACEHOLDER,
        );
        let bw = badge_galley.size().x + 8.0;
        let bh = 13.5_f32;
        let bright = (total_rect.right() - 3.0).min(plot_rect.right() - 3.0);
        let bleft = (bright - bw).max(plot_rect.left() + 3.0);
        let btop =
            (total_rect.top() + 3.0).clamp(plot_rect.top() + 2.0, plot_rect.bottom() - bh - 2.0);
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
        top_badge_rect = Some(brect);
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

    // 避免与右上角策略角标发生重叠：若顶部价位标签在角标垂直区间内，自动左移至角标左侧
    let right_avoiding_badge = |y: f32| -> f32 {
        if let Some(br) = top_badge_rect {
            if (y - br.center().y).abs() < 15.0 {
                return (br.left() - 4.0).max(plot_rect.left() + 40.0);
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
                "策略参考 · 不可删除",
                FontId::proportional(9.0),
                hint_col,
            );
        }
    }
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
        };

        let rect = plan
            .screen_rect(plot_rect, &tf, 1_000)
            .expect("visible plan rect");
        assert!(plan.hit_test(rect.center(), plot_rect, &tf, 1_000, false));
        assert!(!plan.hit_test(Pos2::new(10.0, 10.0), plot_rect, &tf, 1_000, false));
        assert_eq!(plan.key().source, SignalPlanSource::Smc);
    }
}
