use crate::drawing::{calc_position_metrics, Anchor, Drawing, DrawingKind};
use crate::model::{format_price, format_volume, visible_candle_slice, Candle, Timeframe};
use crate::theme::{contrast_fg, CandleStyle, ThemePalette};
use crate::trading::{OpenOrder, PositionInfo};
use crate::transform::{nice_step, ChartTransform};
use chrono::{DateTime, Local, TimeZone};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Shape, Stroke, Vec2};

pub fn draw_dashed_segment(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    painter.extend(Shape::dashed_line(&[a, b], stroke, dash, gap));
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
                plot_painter.line_segment(
                    [
                        Pos2::new(plot_rect.left(), y),
                        Pos2::new(plot_rect.right(), y),
                    ],
                    grid_stroke,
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

pub fn draw_time_grid_and_axis(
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
        .unwrap_or(STEPS[STEPS.len() - 1]);
    let mut ts = (transform.viewport.t_min / step).floor() * step;
    let grid_stroke = Stroke::new(1.0_f32, palette.grid);
    let mut guard = 0;
    while ts <= transform.viewport.t_max && guard < 100 {
        guard += 1;
        let x = transform.time_to_x(ts);
        if x >= plot_rect.left() + 24.0 && x <= plot_rect.right() - 24.0 {
            plot_painter.line_segment(
                [
                    Pos2::new(x, plot_rect.top()),
                    Pos2::new(x, plot_rect.bottom()),
                ],
                grid_stroke,
            );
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

pub fn draw_candles_and_volume(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    candle_style: CandleStyle,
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

    let bull_vol =
        Color32::from_rgba_unmultiplied(palette.bull.r(), palette.bull.g(), palette.bull.b(), 56);
    let bear_vol =
        Color32::from_rgba_unmultiplied(palette.bear.r(), palette.bear.g(), palette.bear.b(), 56);
    let bull_wick = Stroke::new(1.0_f32, palette.bull);
    let bear_wick = Stroke::new(1.0_f32, palette.bear);
    let bull_hollow_stroke = Stroke::new(1.2_f32, palette.bull);
    let can_hollow = candle_style == CandleStyle::Hollow && half_w >= 1.5;

    for c in visible {
        let x = transform.time_to_x(c.open_time as f64);
        let is_bull = c.close >= c.open;
        let (color, vol_color, wick_stroke) = if is_bull {
            (palette.bull, bull_vol, bull_wick)
        } else {
            (palette.bear, bear_vol, bear_wick)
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

        if can_hollow && is_bull && (bottom - top) >= 2.0 {
            if y_high < top {
                painter.line_segment([Pos2::new(x, y_high), Pos2::new(x, top)], wick_stroke);
            }
            if y_low > bottom {
                painter.line_segment([Pos2::new(x, bottom), Pos2::new(x, y_low)], wick_stroke);
            }
            painter.rect_filled(body, 0.0, palette.plot_bg);
            painter.rect_stroke(body, 0.0, bull_hollow_stroke);
        } else {
            painter.line_segment([Pos2::new(x, y_high), Pos2::new(x, y_low)], wick_stroke);
            painter.rect_filled(body, 0.0, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_single_drawing(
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
        d.style.stroke_width + if selected { 0.7 } else { 0.0 },
        color,
    );

    match &d.kind {
        DrawingKind::HorizontalLine { price, start_ts_ms } => {
            let y = transform.price_to_y(*price);
            let x0 = start_ts_ms
                .map(|ts| transform.time_to_x(ts as f64).max(plot_rect.left()))
                .unwrap_or(plot_rect.left());
            draw_styled_line(
                plot_painter,
                Pos2::new(x0, y),
                Pos2::new(plot_rect.right(), y),
                stroke,
                d.style.dashed,
            );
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
                if dir.x > 1e-3 {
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
            let rect = Rect::from_two_pos(
                transform.data_to_screen(start.ts_ms, start.price),
                transform.data_to_screen(end.ts_ms, end.price),
            );
            plot_painter.rect_filled(rect, 0.0, d.style.fill32());
            plot_painter.rect_stroke(rect, 0.0, stroke);
            if *show_midline {
                let mid_y = rect.center().y;
                draw_dashed_segment(
                    plot_painter,
                    Pos2::new(rect.left(), mid_y),
                    Pos2::new(rect.right(), mid_y),
                    Stroke::new(1.0_f32, color.linear_multiply(0.8)),
                    4.0,
                    4.0,
                );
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

            for (rect, col) in [(tp_rect, palette.bull), (sl_rect, palette.bear)] {
                plot_painter.rect_filled(
                    rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 44),
                );
                plot_painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, col));
            }
            plot_painter.line_segment(
                [Pos2::new(x0, y_entry), Pos2::new(x1, y_entry)],
                Stroke::new(1.4_f32, palette.position_entry_line),
            );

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

    if selected {
        let handle_stroke = Stroke::new(1.5_f32, palette.handle_stroke);
        for &h in d.handles(transform).as_slice() {
            plot_painter.circle_filled(h, 4.5, palette.handle_fill);
            plot_painter.circle_stroke(h, 4.5, handle_stroke);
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

pub fn draw_ohlc_hud(
    painter: &egui::Painter,
    plot_rect: Rect,
    symbol: &str,
    tf: Timeframe,
    candle: Option<Candle>,
    palette: &ThemePalette,
) {
    let header = format!("{symbol} · {} · Binance 永续", tf.as_str());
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
    let metrics_galley = painter.layout_no_wrap(metrics, FontId::monospace(11.5), val_color);

    let gap = if metrics_galley.size().x > 0.0 {
        12.0
    } else {
        0.0
    };
    let bg_rect = Rect::from_min_size(
        Pos2::new(plot_rect.left() + 10.0, plot_rect.top() + 8.0),
        Vec2::new(
            head_galley.size().x + gap + metrics_galley.size().x + 20.0,
            head_galley.size().y.max(metrics_galley.size().y) + 10.0,
        ),
    );
    painter.rect_filled(bg_rect, Rounding::same(6.0), palette.hud_bg);
    painter.rect_stroke(
        bg_rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, palette.border),
    );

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
    painter.rect_filled(tag_rect, Rounding::same(3.0), tag_bg);
    painter.galley(
        Pos2::new(
            tag_rect.left() + pad_x,
            tag_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::WHITE,
    );
    painter.rect_filled(btn_rect, Rounding::same(3.0), Color32::from_rgb(51, 65, 85));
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
