use crate::drawing::{calc_position_metrics, Anchor, Drawing, DrawingKind};
use crate::model::{format_price, format_volume, visible_candle_slice, Candle, Timeframe};
use crate::theme::{contrast_fg, CandleColors, CandleStyle, ThemePalette};
use crate::trading::{OpenOrder, PositionInfo};
use crate::transform::{nice_step, ChartTransform};
use chrono::{DateTime, Local, TimeZone};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Shape, Stroke, Vec2};

fn clip_segment_to_rect(a: Pos2, b: Pos2, rect: Rect) -> Option<(Pos2, Pos2)> {
    if !a.x.is_finite() || !a.y.is_finite() || !b.x.is_finite() || !b.y.is_finite() {
        return None;
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    let checks = [
        (-dx, a.x - rect.left()),
        (dx, rect.right() - a.x),
        (-dy, a.y - rect.top()),
        (dy, rect.bottom() - a.y),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((
        Pos2::new(a.x + t0 * dx, a.y + t0 * dy),
        Pos2::new(a.x + t1 * dx, a.y + t1 * dy),
    ))
}

pub fn draw_dashed_segment(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let bounds = painter.clip_rect().expand(dash + gap + 16.0);
    let Some((ca, cb)) = clip_segment_to_rect(a, b, bounds) else {
        return;
    };
    if ca.distance(cb) < 0.5 {
        return;
    }
    painter.extend(Shape::dashed_line(&[ca, cb], stroke, dash, gap));
}

pub fn position_close_btn_rect(plot_rect: Rect, y: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(plot_rect.right() - 48.0, y - 10.0),
        Vec2::new(42.0, 20.0),
    )
}

pub fn order_cancel_btn_rect(plot_rect: Rect, y: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(plot_rect.right() - 28.0, y - 10.0),
        Vec2::new(22.0, 20.0),
    )
}

pub fn draw_price_grid_and_axis(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    axis_rect: Rect,
    transform: &ChartTransform,
    show_grid: bool,
    palette: &ThemePalette,
) {
    let range = (transform.viewport.p_max - transform.viewport.p_min).max(1e-9);
    let step = nice_step(range, (plot_rect.height() / 65.0).max(3.0) as usize);
    let mut price = (transform.viewport.p_min / step).floor() * step;
    let grid_stroke = Stroke::new(1.0_f32, palette.grid);
    let mut guard = 0;
    while price <= transform.viewport.p_max && guard < 100 {
        guard += 1;
        if price > 0.0 {
            let y = transform.price_to_y(price);
            if y >= plot_rect.top() + 8.0 && y <= plot_rect.bottom() - 8.0 {
                if show_grid {
                    plot_painter.line_segment(
                        [
                            Pos2::new(plot_rect.left(), y),
                            Pos2::new(plot_rect.right(), y),
                        ],
                        grid_stroke,
                    );
                }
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

pub fn draw_time_grid_and_axis(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    axis_rect: Rect,
    transform: &ChartTransform,
    show_grid: bool,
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
        .unwrap_or(STEPS[STEPS.len() - 1]);
    let mut ts = (transform.viewport.t_min / step).floor() * step;
    let grid_stroke = Stroke::new(1.0_f32, palette.grid);
    let mut guard = 0;
    while ts <= transform.viewport.t_max && guard < 100 {
        guard += 1;
        let x = transform.time_to_x(ts);
        if x >= plot_rect.left() + 24.0 && x <= plot_rect.right() - 24.0 {
            if show_grid {
                plot_painter.line_segment(
                    [
                        Pos2::new(x, plot_rect.top()),
                        Pos2::new(x, plot_rect.bottom()),
                    ],
                    grid_stroke,
                );
            }
            painter.text(
                Pos2::new(x, axis_rect.center().y),
                Align2::CENTER_CENTER,
                format_axis_time(ts as i64, span_ms),
                FontId::monospace(11.0),
                palette.text_secondary,
            );
        }
        ts += step;
    }
}

fn format_axis_time(ts_ms: i64, span_ms: f64) -> String {
    let Some(dt): Option<DateTime<Local>> = Local.timestamp_millis_opt(ts_ms).single() else {
        return String::new();
    };
    let fmt = if span_ms <= 86_400_000.0 * 1.5 {
        "%H:%M"
    } else if span_ms <= 86_400_000.0 * 45.0 {
        "%m-%d %H:%M"
    } else {
        "%Y-%m-%d"
    };
    dt.format(fmt).to_string()
}

#[allow(clippy::too_many_arguments)]
pub fn draw_candles_and_volume(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    candle_style: CandleStyle,
    candle_colors: CandleColors,
    palette: &ThemePalette,
) {
    let pad = interval_ms as f64;
    let visible = visible_candle_slice(
        candles,
        transform.viewport.t_min - pad,
        transform.viewport.t_max + pad,
    );
    if visible.is_empty() {
        return;
    }

    let bar_px = (transform.time_to_x(transform.viewport.t_min + pad)
        - transform.time_to_x(transform.viewport.t_min))
    .abs();
    let half_w = (bar_px * 0.36).clamp(1.0, 14.0);
    let max_vol = visible.iter().fold(0.0f64, |acc, c| acc.max(c.volume));
    let vol_max_h = plot_rect.height() * 0.16;

    let bull_wick = Stroke::new(1.0_f32, candle_colors.bull_stroke);
    let bear_wick = Stroke::new(1.0_f32, candle_colors.bear_stroke);
    const HOLLOW_STROKE_W: f32 = 1.0;
    let bull_outline_stroke = Stroke::new(HOLLOW_STROKE_W, candle_colors.bull_stroke);
    let can_hollow = candle_style == CandleStyle::Hollow && half_w >= 1.5;
    let bull_needs_outline = candle_colors.bull_fill != candle_colors.bull_stroke && half_w >= 1.5;

    for c in visible {
        let x = transform.time_to_x(c.open_time as f64);
        let is_bull = c.close >= c.open;
        let (fill_color, vol_color, wick_stroke) = if is_bull {
            (candle_colors.bull_fill, candle_colors.bull_vol, bull_wick)
        } else {
            (candle_colors.bear_fill, candle_colors.bear_vol, bear_wick)
        };

        if max_vol > 0.0 {
            let vh = ((c.volume / max_vol) as f32 * vol_max_h).max(1.0);
            let vol_rect = Rect::from_min_max(
                Pos2::new(x - half_w, plot_rect.bottom() - vh),
                Pos2::new(x + half_w, plot_rect.bottom()),
            );
            painter.rect_filled(vol_rect, 0.0, vol_color);
        }

        let y_high = transform.price_to_y(c.high);
        let y_low = transform.price_to_y(c.low);
        let y_open = transform.price_to_y(c.open);
        let y_close = transform.price_to_y(c.close);

        let top = y_open.min(y_close);
        let bottom = y_open.max(y_close).max(top + 1.0);
        let body = Rect::from_min_max(Pos2::new(x - half_w, top), Pos2::new(x + half_w, bottom));

        let draw_outlined_bull =
            is_bull && (bottom - top) >= 3.0 && (can_hollow || bull_needs_outline);
        if draw_outlined_bull {
            if y_high < top {
                painter.line_segment([Pos2::new(x, y_high), Pos2::new(x, top)], wick_stroke);
            }
            if y_low > bottom {
                painter.line_segment([Pos2::new(x, bottom), Pos2::new(x, y_low)], wick_stroke);
            }
            // egui 0.29 的 rect_stroke 为居中描边，向内缩半个线宽使外轮廓与实心 K 线严格等宽等高
            let outlined_rect = body.shrink(HOLLOW_STROKE_W * 0.5);
            let inner_fill = if can_hollow {
                palette.plot_bg
            } else {
                fill_color
            };
            painter.rect_filled(outlined_rect, 0.0, inner_fill);
            painter.rect_stroke(outlined_rect, 0.0, bull_outline_stroke);
        } else {
            painter.line_segment([Pos2::new(x, y_high), Pos2::new(x, y_low)], wick_stroke);
            painter.rect_filled(body, 0.0, fill_color);
            if is_bull && bull_needs_outline {
                painter.rect_stroke(body.shrink(HOLLOW_STROKE_W * 0.5), 0.0, bull_outline_stroke);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_hline_hover_preview(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    price_axis_rect: Rect,
    price: f64,
    transform: &ChartTransform,
    color: Color32,
) {
    let y = transform.price_to_y(price);
    if y < plot_rect.top() || y > plot_rect.bottom() {
        return;
    }
    let col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 150);
    draw_dashed_segment(
        plot_painter,
        Pos2::new(plot_rect.left(), y),
        Pos2::new(plot_rect.right(), y),
        Stroke::new(1.2_f32, col),
        5.0,
        4.0,
    );
    draw_price_badge(
        painter,
        price_axis_rect,
        y,
        &format_price(price),
        col,
        contrast_fg(color),
        18.0,
    );
}

fn draw_live_metric_pill(
    painter: &egui::Painter,
    plot_rect: Rect,
    anchor_pos: Pos2,
    text: String,
    palette: &ThemePalette,
) {
    let galley = painter.layout_no_wrap(text, FontId::monospace(11.0), palette.position_label_fg);
    let sz = galley.size() + Vec2::new(10.0, 5.0);
    let x = (anchor_pos.x + 10.0).clamp(
        plot_rect.left() + 6.0,
        (plot_rect.right() - sz.x - 6.0).max(plot_rect.left() + 6.0),
    );
    let y = (anchor_pos.y - sz.y - 8.0).clamp(
        plot_rect.top() + 6.0,
        (plot_rect.bottom() - sz.y - 6.0).max(plot_rect.top() + 6.0),
    );
    let rect = Rect::from_min_size(Pos2::new(x, y), sz);
    painter.rect_filled(rect, Rounding::same(5.0), palette.position_label_bg);
    painter.galley(
        rect.min + Vec2::new(5.0, 2.5),
        galley,
        palette.position_label_fg,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_single_drawing(
    plot_painter: &egui::Painter,
    painter: &egui::Painter,
    plot_rect: Rect,
    price_axis_rect: Rect,
    d: &Drawing,
    transform: &ChartTransform,
    interval_ms: i64,
    selected: bool,
    hovered: bool,
    hovered_handle: Option<usize>,
    show_live_metrics: bool,
    touch_ui: bool,
    palette: &ThemePalette,
) {
    let color = d.style.color32();
    let stroke = Stroke::new(
        d.style.stroke_width
            + if selected {
                0.7
            } else if hovered {
                0.4
            } else {
                0.0
            },
        color,
    );
    let hover_glow = Stroke::new(
        d.style.stroke_width + 3.4,
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 52),
    );

    match &d.kind {
        DrawingKind::HorizontalLine { price, start_ts_ms } => {
            let y = transform.price_to_y(*price);
            let x0 = start_ts_ms
                .map(|ts| transform.time_to_x(ts as f64).max(plot_rect.left()))
                .unwrap_or(plot_rect.left());
            let a = Pos2::new(x0, y);
            let b = Pos2::new(plot_rect.right(), y);
            if hovered && !selected {
                draw_styled_line(plot_painter, a, b, hover_glow, false);
            }
            draw_styled_line(plot_painter, a, b, stroke, d.style.dashed);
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
            let b = transform.data_to_screen(end.ts_ms, end.price);
            let (draw_a, mut draw_b) = if *extend_right && b.x < a.x {
                (b, a)
            } else {
                (a, b)
            };
            if *extend_right {
                let dir = draw_b - draw_a;
                if dir.x > 1e-3 {
                    let t = (plot_rect.right() - draw_a.x) / dir.x;
                    if t > 1.0 {
                        draw_b = draw_a + dir * t;
                    }
                }
            }
            if hovered && !selected {
                draw_styled_line(plot_painter, draw_a, draw_b, hover_glow, false);
            }
            draw_styled_line(plot_painter, draw_a, draw_b, stroke, d.style.dashed);
            if !d.note.is_empty() {
                plot_painter.text(
                    Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 - 6.0),
                    Align2::CENTER_BOTTOM,
                    &d.note,
                    FontId::proportional(12.0),
                    color,
                );
            }
            if show_live_metrics {
                let dp = end.price - start.price;
                let pct = (dp / start.price.abs().max(1e-9)) * 100.0;
                let bars = ((end.ts_ms - start.ts_ms).abs() / interval_ms.max(1)).max(0);
                let sign = if dp >= 0.0 { "+" } else { "-" };
                draw_live_metric_pill(
                    plot_painter,
                    plot_rect,
                    b,
                    format!("{sign}{} ({:+.2}%) · {bars}根", format_price(dp.abs()), pct),
                    palette,
                );
            }
        }
        DrawingKind::Rectangle {
            start,
            end,
            show_midline,
        } => {
            let raw_rect = Rect::from_two_pos(
                transform.data_to_screen(start.ts_ms, start.price),
                transform.data_to_screen(end.ts_ms, end.price),
            );
            let visible_bounds = plot_rect.expand(80.0);
            if !raw_rect.intersects(visible_bounds) {
                return;
            }
            let rect = raw_rect.intersect(visible_bounds);
            plot_painter.rect_filled(rect, 0.0, d.style.fill32());
            if selected {
                plot_painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(
                        (d.style.stroke_width * 0.75).clamp(1.1, 2.0),
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 210),
                    ),
                );
            } else if hovered {
                plot_painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 125),
                    ),
                );
            }
            if *show_midline {
                let mid_y = raw_rect.center().y;
                if mid_y >= plot_rect.top() && mid_y <= plot_rect.bottom() {
                    draw_dashed_segment(
                        plot_painter,
                        Pos2::new(rect.left(), mid_y),
                        Pos2::new(rect.right(), mid_y),
                        Stroke::new(1.0_f32, color.linear_multiply(0.8)),
                        4.0,
                        4.0,
                    );
                }
            }
            if !d.note.is_empty() {
                plot_painter.text(
                    Pos2::new(raw_rect.left() + 6.0, raw_rect.top() + 4.0),
                    Align2::LEFT_TOP,
                    &d.note,
                    FontId::proportional(12.0),
                    color,
                );
            }
            if show_live_metrics {
                let hi = start.price.max(end.price);
                let lo = start.price.min(end.price);
                let pct = ((hi - lo) / lo.abs().max(1e-9)) * 100.0;
                let bars = ((end.ts_ms - start.ts_ms).abs() / interval_ms.max(1)).max(0);
                draw_live_metric_pill(
                    plot_painter,
                    plot_rect,
                    Pos2::new(raw_rect.right(), raw_rect.top()),
                    format!("幅度 {pct:.2}% · {bars}根"),
                    palette,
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

            let visible_bounds = plot_rect.expand(80.0);
            let total_box = Rect::from_min_max(
                Pos2::new(x0.min(x1), y_tp.min(y_sl).min(y_entry)),
                Pos2::new(x0.max(x1), y_tp.max(y_sl).max(y_entry)),
            );
            if !total_box.intersects(visible_bounds) {
                return;
            }

            let tp_rect = Rect::from_two_pos(Pos2::new(x0, y_entry), Pos2::new(x1, y_tp))
                .intersect(visible_bounds);
            let sl_rect = Rect::from_two_pos(Pos2::new(x0, y_entry), Pos2::new(x1, y_sl))
                .intersect(visible_bounds);

            for (rect, col) in [(tp_rect, palette.bull), (sl_rect, palette.bear)] {
                if rect.is_positive() {
                    plot_painter.rect_filled(
                        rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(
                            col.r(),
                            col.g(),
                            col.b(),
                            if selected { 52 } else { 44 },
                        ),
                    );
                }
            }
            if selected {
                plot_painter.rect_stroke(
                    total_box.intersect(visible_bounds),
                    0.0,
                    Stroke::new(1.1_f32, palette.border_strong),
                );
            } else if hovered {
                plot_painter.rect_stroke(
                    total_box.intersect(visible_bounds),
                    0.0,
                    Stroke::new(1.0_f32, palette.border),
                );
            }
            if let Some((ea, eb)) = clip_segment_to_rect(
                Pos2::new(x0, y_entry),
                Pos2::new(x1, y_entry),
                visible_bounds,
            ) {
                plot_painter
                    .line_segment([ea, eb], Stroke::new(1.4_f32, palette.position_entry_line));
            }

            if selected {
                for (y_lvl, price_val, bg) in [
                    (y_tp, *target_price, palette.bull),
                    (y_sl, *stop_price, palette.bear),
                    (y_entry, entry.price, palette.position_entry_line),
                ] {
                    if y_lvl >= plot_rect.top() && y_lvl <= plot_rect.bottom() {
                        draw_price_badge(
                            painter,
                            price_axis_rect,
                            y_lvl,
                            &format_price(price_val),
                            bg,
                            contrast_fg(bg),
                            17.0,
                        );
                    }
                }
                let m = calc_position_metrics(
                    *is_long,
                    entry.price,
                    *stop_price,
                    *target_price,
                    *risk_usdt,
                );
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
                plot_painter.galley(
                    pill_rect.min + Vec2::new(5.0, 2.0),
                    galley,
                    palette.position_label_fg,
                );
            }
        }
    }

    if selected {
        let handle_r = if touch_ui { 7.5 } else { 5.0 };
        let handle_stroke = Stroke::new(
            1.6_f32,
            if d.locked {
                palette.text_muted
            } else {
                palette.handle_stroke
            },
        );
        for (idx, &h) in d.handles(transform).as_slice().iter().enumerate() {
            if touch_ui {
                plot_painter.circle_stroke(
                    h,
                    handle_r + 5.0,
                    Stroke::new(1.0_f32, palette.accent.linear_multiply(0.45)),
                );
            } else if hovered_handle == Some(idx) {
                plot_painter.circle_stroke(
                    h,
                    handle_r + 3.5,
                    Stroke::new(1.5_f32, palette.accent.linear_multiply(0.65)),
                );
            }
            plot_painter.circle_filled(h, handle_r, palette.handle_fill);
            plot_painter.circle_stroke(h, handle_r, handle_stroke);
        }
    }
}

fn draw_styled_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, dashed: bool) {
    if dashed {
        draw_dashed_segment(painter, a, b, stroke, 6.0, 4.0);
    } else if let Some((ca, cb)) = clip_segment_to_rect(a, b, painter.clip_rect().expand(24.0)) {
        painter.line_segment([ca, cb], stroke);
    }
}

pub fn draw_measure_overlay(
    painter: &egui::Painter,
    start: Anchor,
    end: Anchor,
    transform: &ChartTransform,
    interval_ms: i64,
    palette: &ThemePalette,
) {
    let rect = Rect::from_two_pos(
        transform.data_to_screen(start.ts_ms, start.price),
        transform.data_to_screen(end.ts_ms, end.price),
    );
    let dp = end.price - start.price;
    let pct = (dp / start.price.max(1e-9)) * 100.0;
    let accent = if dp >= 0.0 {
        palette.bull
    } else {
        palette.bear
    };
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
    let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), Color32::WHITE);
    let bg = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.bottom() + 14.0),
        galley.size() + Vec2::new(12.0, 8.0),
    );
    painter.rect_filled(bg, Rounding::same(5.0), accent);
    painter.galley(bg.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
}

pub fn draw_price_badge(
    painter: &egui::Painter,
    axis_rect: Rect,
    y: f32,
    text: &str,
    bg: Color32,
    fg: Color32,
    height: f32,
) {
    let clamped_y = y.clamp(
        axis_rect.top() + height * 0.5,
        axis_rect.bottom() - height * 0.5,
    );
    let rect = Rect::from_min_max(
        Pos2::new(axis_rect.left() + 1.0, clamped_y - height * 0.5),
        Pos2::new(axis_rect.right() - 1.0, clamped_y + height * 0.5),
    );
    painter.rect_filled(rect, Rounding::same(2.0), bg);
    painter.text(
        Pos2::new(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::monospace(10.5),
        fg,
    );
}

pub fn draw_time_badge(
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
    let w = 90.0_f32;
    let cx = x.clamp(
        axis_rect.left() + w * 0.5 + 1.0,
        axis_rect.right() - w * 0.5 - 1.0,
    );
    let rect = Rect::from_center_size(
        Pos2::new(cx, axis_rect.center().y),
        Vec2::new(w, axis_rect.height() - 4.0),
    );
    painter.rect_filled(rect, Rounding::same(2.0), palette.crosshair_badge_bg);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(10.5),
        palette.crosshair_badge_fg,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_ohlc_hud(
    painter: &egui::Painter,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    candle: Option<Candle>,
    is_replay: bool,
    candle_colors: CandleColors,
    palette: &ThemePalette,
) -> Rect {
    // TradingView-style clean translucent legend row with colored OHLC values
    let title = format!("{symbol} · {} · Binance 永续", tf.as_str());
    let title_g = painter.layout_no_wrap(title, FontId::proportional(13.0), palette.text_primary);
    let replay_g = is_replay.then(|| {
        painter.layout_no_wrap(
            "回放".to_string(),
            FontId::proportional(10.5),
            palette.active_text,
        )
    });

    let mut row_w = title_g.size().x;
    let mut row_h = title_g.size().y;
    if let Some(ref rg) = replay_g {
        row_w += 6.0 + rg.size().x + 10.0;
        row_h = row_h.max(rg.size().y + 3.0);
    }
    let mut segments: Vec<(std::sync::Arc<egui::Galley>, Color32, f32)> = Vec::new();
    let sep = 10.0_f32;

    if let Some(c) = candle {
        let chg = c.close - c.open;
        let pct = (chg / c.open.max(1e-9)) * 100.0;
        let val_col = if chg >= 0.0 {
            candle_colors.hud_bull
        } else {
            candle_colors.hud_bear
        };
        let pairs: Vec<(&str, String, Color32)> = vec![
            ("开 ", format_price(c.open), val_col),
            ("高 ", format_price(c.high), val_col),
            ("低 ", format_price(c.low), val_col),
            ("收 ", format_price(c.close), val_col),
            ("", format!("{:+.2}%", pct), val_col),
            ("量 ", format_volume(c.volume), palette.text_secondary),
        ];
        row_w += sep;
        let total_pairs = pairs.len();
        for (idx, (lbl, val, col)) in pairs.into_iter().enumerate() {
            let trail = if idx + 1 < total_pairs { 8.0 } else { 0.0 };
            if !lbl.is_empty() {
                let lg = painter.layout_no_wrap(
                    lbl.to_string(),
                    FontId::proportional(11.5),
                    palette.text_secondary,
                );
                row_w += lg.size().x;
                row_h = row_h.max(lg.size().y);
                segments.push((lg, palette.text_secondary, 0.0));
            }
            let vg = painter.layout_no_wrap(val, FontId::monospace(11.5), col);
            row_w += vg.size().x + trail;
            row_h = row_h.max(vg.size().y);
            segments.push((vg, col, trail));
        }
    }

    let bg_rect = Rect::from_min_size(
        Pos2::new(plot_rect.left() + 8.0, plot_rect.top() + 6.0),
        Vec2::new(row_w + 14.0, row_h + 6.0),
    );
    painter.rect_filled(bg_rect, Rounding::same(7.0), palette.hud_bg);

    let mut x = bg_rect.left() + 7.0;
    let cy = bg_rect.center().y;
    let title_w = title_g.size().x;
    painter.galley(
        Pos2::new(x, cy - title_g.size().y * 0.5),
        title_g,
        palette.text_primary,
    );
    x += title_w;
    if let Some(rg) = replay_g {
        x += 6.0;
        let badge_w = rg.size().x + 10.0;
        let badge_h = rg.size().y + 3.0;
        let badge_r = Rect::from_min_size(
            Pos2::new(x, cy - badge_h * 0.5),
            Vec2::new(badge_w, badge_h),
        );
        painter.rect_filled(badge_r, Rounding::same(4.0), palette.active_fill);
        painter.galley(badge_r.center() - rg.size() * 0.5, rg, palette.active_text);
        x += badge_w;
    }
    x += sep;

    for (g, col, trail) in segments {
        let gw = g.size().x;
        let gh = g.size().y;
        painter.galley(Pos2::new(x, cy - gh * 0.5), g, col);
        x += gw + trail;
    }
    bg_rect
}

#[allow(clippy::too_many_arguments)]
fn draw_labeled_action_tag(
    painter: &egui::Painter,
    y: f32,
    btn_rect: Rect,
    btn_label: &str,
    btn_font: f32,
    tag_text: String,
    tag_font: f32,
    tag_bg: Color32,
    pad_x: f32,
) {
    let galley = painter.layout_no_wrap(tag_text, FontId::monospace(tag_font), Color32::WHITE);
    let tag_rect = Rect::from_min_size(
        Pos2::new(
            btn_rect.left() - galley.size().x - pad_x * 2.0 - 2.0,
            y - 10.0,
        ),
        Vec2::new(galley.size().x + pad_x * 2.0, 20.0),
    );
    painter.rect_filled(tag_rect, Rounding::same(5.0), tag_bg);
    painter.galley(
        Pos2::new(
            tag_rect.left() + pad_x,
            tag_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::WHITE,
    );
    painter.rect_filled(btn_rect, Rounding::same(5.0), Color32::from_rgb(51, 65, 85));
    painter.text(
        btn_rect.center(),
        Align2::CENTER_CENTER,
        btn_label,
        FontId::proportional(btn_font),
        Color32::WHITE,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_exchange_overlays(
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
    for pos in positions
        .iter()
        .filter(|p| p.symbol.eq_ignore_ascii_case(symbol))
    {
        let is_long = pos.position_amt > 0.0;
        let color = if is_long { palette.bull } else { palette.bear };
        let y = transform.price_to_y(pos.entry_price);
        if y >= plot_rect.top() && y <= plot_rect.bottom() {
            plot_painter.line_segment(
                [
                    Pos2::new(plot_rect.left(), y),
                    Pos2::new(plot_rect.right(), y),
                ],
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
            draw_labeled_action_tag(
                plot_painter,
                y,
                position_close_btn_rect(plot_rect, y),
                "平仓",
                11.0,
                info,
                11.0,
                pnl_color,
                6.0,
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
                draw_dashed_segment(
                    plot_painter,
                    Pos2::new(plot_rect.left(), ly),
                    Pos2::new(plot_rect.right(), ly),
                    Stroke::new(1.1_f32, liq_color),
                    5.0,
                    4.0,
                );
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

    for ord in open_orders
        .iter()
        .filter(|o| o.symbol.eq_ignore_ascii_case(symbol))
    {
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
        draw_dashed_segment(
            plot_painter,
            Pos2::new(plot_rect.left(), y),
            Pos2::new(plot_rect.right(), y),
            Stroke::new(1.2_f32, color),
            5.0,
            3.0,
        );
        let side_cn = if ord.side == "BUY" { "买" } else { "卖" };
        draw_labeled_action_tag(
            plot_painter,
            y,
            order_cancel_btn_rect(plot_rect, y),
            "×",
            13.0,
            format!("{} {side_cn} {:.4}", ord.type_cn(), ord.orig_qty),
            10.5,
            color,
            5.0,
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
