use crate::model::{format_price, Candle};
use crate::theme::ThemePalette;
use crate::transform::ChartTransform;
use egui::{Color32, FontId, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};

pub const EMA_PALETTE: [[u8; 3]; 6] = [
    [245, 158, 11], // 琥珀黄
    [56, 189, 248], // 天蓝
    [168, 85, 247], // 紫色
    [236, 72, 153], // 粉红
    [34, 197, 94],  // 绿色
    [249, 115, 22], // 橙色
];

const DEFAULT_PERIOD_PRESETS: [usize; 7] = [20, 50, 200, 9, 21, 100, 144];
pub const MAX_EMA_LINES: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmaLine {
    pub period: usize,
    pub enabled: bool,
    pub color: [u8; 3],
}

impl Default for EmaLine {
    fn default() -> Self {
        Self {
            period: 20,
            enabled: true,
            color: EMA_PALETTE[0],
        }
    }
}

impl EmaLine {
    pub fn color32(&self) -> Color32 {
        Color32::from_rgb(self.color[0], self.color[1], self.color[2])
    }

    pub fn cycle_color(&mut self) {
        let next = EMA_PALETTE
            .iter()
            .position(|&c| c == self.color)
            .map(|i| (i + 1) % EMA_PALETTE.len())
            .unwrap_or(0);
        self.color = EMA_PALETTE[next];
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmaConfig {
    pub enabled: bool,
    pub lines: Vec<EmaLine>,
}

impl Default for EmaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            lines: vec![EmaLine::default()],
        }
    }
}

impl EmaConfig {
    pub fn add_line(&mut self) {
        if self.lines.len() >= MAX_EMA_LINES {
            return;
        }
        let period = DEFAULT_PERIOD_PRESETS
            .iter()
            .copied()
            .find(|p| !self.lines.iter().any(|l| l.period == *p))
            .unwrap_or_else(|| {
                self.lines
                    .last()
                    .map(|l| (l.period + 10).min(1000))
                    .unwrap_or(20)
            });
        let color = EMA_PALETTE
            .iter()
            .copied()
            .find(|c| !self.lines.iter().any(|l| l.color == *c))
            .unwrap_or(EMA_PALETTE[self.lines.len() % EMA_PALETTE.len()]);
        self.lines.push(EmaLine {
            period,
            enabled: true,
            color,
        });
    }

    pub fn ensure_ema20_enabled(&mut self) {
        self.enabled = true;
        if let Some(line) = self.lines.iter_mut().find(|l| l.period == 20) {
            line.enabled = true;
            return;
        }
        if self.lines.len() < MAX_EMA_LINES {
            self.lines.insert(0, EmaLine::default());
        } else if let Some(slot) = self.lines.iter_mut().find(|l| !l.enabled) {
            *slot = EmaLine::default();
        } else if let Some(last) = self.lines.last_mut() {
            *last = EmaLine::default();
        }
    }
}

pub struct EmaSeries {
    pub period: usize,
    pub color: Color32,
    pub start_idx: usize,
    pub values: Vec<f64>,
}

impl EmaSeries {
    pub fn value_at(&self, candle_idx: usize) -> Option<f64> {
        candle_idx
            .checked_sub(self.start_idx)
            .and_then(|i| self.values.get(i).copied())
    }
}

/// 计算收盘价指数移动平均线 (EMA)，与 TradingView `ta.ema(close, period)` 一致：
/// 第 `period - 1` 根 K 线以 SMA 起步，之后按 `ema = close * k + prev * (1 - k)` 递推。
pub fn compute_ema(candles: &[Candle], period: usize) -> Vec<f64> {
    if period == 0 || candles.len() < period {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(candles.len() - period + 1);
    let seed = candles[..period].iter().map(|c| c.close).sum::<f64>() / period as f64;
    out.push(seed);

    let k = 2.0 / (period as f64 + 1.0);
    let mut ema = seed;
    for c in &candles[period..] {
        ema = c.close * k + ema * (1.0 - k);
        out.push(ema);
    }
    out
}

pub fn draw_ema_lines(
    painter: &egui::Painter,
    candles: &[Candle],
    transform: &ChartTransform,
    config: &EmaConfig,
) -> Vec<EmaSeries> {
    if !config.enabled || candles.is_empty() {
        return Vec::new();
    }

    let lo = candles
        .partition_point(|c| (c.open_time as f64) < transform.viewport.t_min)
        .saturating_sub(1);
    let hi = (candles.partition_point(|c| (c.open_time as f64) <= transform.viewport.t_max) + 1)
        .min(candles.len());

    let mut result = Vec::new();
    for line in &config.lines {
        if !line.enabled {
            continue;
        }
        let period = line.period.clamp(1, 1000);
        let values = compute_ema(candles, period);
        if values.is_empty() {
            continue;
        }
        let start_idx = period - 1;
        let color = line.color32();
        let draw_lo = lo.max(start_idx);
        if hi > draw_lo + 1 {
            let pts: Vec<Pos2> = (draw_lo..hi)
                .map(|idx| {
                    transform.data_to_screen(candles[idx].open_time, values[idx - start_idx])
                })
                .collect();
            painter.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
        }
        result.push(EmaSeries {
            period,
            color,
            start_idx,
            values,
        });
    }
    result
}

pub fn draw_ema_hud(
    painter: &egui::Painter,
    anchor: Pos2,
    candles: &[Candle],
    hud_candle: Option<Candle>,
    series: &[EmaSeries],
    palette: &ThemePalette,
) {
    if series.is_empty() {
        return;
    }
    let Some(candle_idx) = hud_candle.and_then(|hc| {
        candles
            .binary_search_by_key(&hc.open_time, |c| c.open_time)
            .ok()
    }) else {
        return;
    };

    let mut segments = Vec::new();
    let mut row_w = 0.0_f32;
    let mut row_h = 0.0_f32;
    for s in series {
        let Some(val) = s.value_at(candle_idx) else {
            continue;
        };
        if !segments.is_empty() {
            row_w += 10.0;
        }
        let lbl = painter.layout_no_wrap(
            format!("EMA{} ", s.period),
            FontId::proportional(11.0),
            s.color,
        );
        let num = painter.layout_no_wrap(format_price(val), FontId::monospace(11.0), s.color);
        row_w += lbl.size().x + num.size().x;
        row_h = row_h.max(lbl.size().y).max(num.size().y);
        segments.push((lbl, num, s.color));
    }
    if segments.is_empty() {
        return;
    }

    let bg_rect = Rect::from_min_size(anchor, Vec2::new(row_w + 14.0, row_h + 6.0));
    painter.rect_filled(bg_rect, Rounding::same(4.0), palette.hud_bg);

    let mut x = bg_rect.left() + 7.0;
    let cy = bg_rect.center().y;
    for (idx, (lbl, num, col)) in segments.into_iter().enumerate() {
        if idx > 0 {
            x += 10.0;
        }
        let lw = lbl.size().x;
        painter.galley(Pos2::new(x, cy - lbl.size().y * 0.5), lbl, col);
        x += lw;
        let nw = num.size().x;
        painter.galley(Pos2::new(x, cy - num.size().y * 0.5), num, col);
        x += nw;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candle(ts: i64, close: f64) -> Candle {
        Candle {
            open_time: ts,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1.0,
            close_time: ts + 59_999,
        }
    }

    #[test]
    fn test_compute_ema_standard_values() {
        let candles: Vec<Candle> = [10.0, 20.0, 30.0, 40.0, 50.0]
            .into_iter()
            .enumerate()
            .map(|(i, c)| candle(i as i64 * 60_000, c))
            .collect();
        let ema3 = compute_ema(&candles, 3);
        // SMA(10, 20, 30) = 20; k = 2/(3+1) = 0.5
        // idx 3: 40*0.5 + 20*0.5 = 30
        // idx 4: 50*0.5 + 30*0.5 = 40
        assert_eq!(ema3.len(), 3);
        assert!((ema3[0] - 20.0).abs() < 1e-9);
        assert!((ema3[1] - 30.0).abs() < 1e-9);
        assert!((ema3[2] - 40.0).abs() < 1e-9);
    }

    #[test]
    fn test_compute_ema_edge_cases() {
        let candles = vec![candle(0, 100.0), candle(1, 110.0)];
        assert!(compute_ema(&candles, 0).is_empty());
        assert!(compute_ema(&candles, 3).is_empty());
        let ema1 = compute_ema(&candles, 1);
        assert_eq!(ema1, vec![100.0, 110.0]);
    }

    #[test]
    fn test_ema_config_add_line_picks_distinct_presets() {
        let mut cfg = EmaConfig::default();
        assert!(!cfg.enabled);
        assert_eq!(cfg.lines.len(), 1);
        assert_eq!(cfg.lines[0].period, 20);

        cfg.add_line();
        assert_eq!(cfg.lines.len(), 2);
        assert_eq!(cfg.lines[1].period, 50);
        assert_ne!(cfg.lines[1].color, cfg.lines[0].color);
    }

    #[test]
    fn test_ensure_ema20_enabled() {
        // 默认禁用 -> 开启并保留 EMA20
        let mut cfg = EmaConfig::default();
        cfg.ensure_ema20_enabled();
        assert!(cfg.enabled);
        assert!(cfg.lines.iter().any(|l| l.period == 20 && l.enabled));

        // 已有被禁用的 EMA20 -> 仅重新开启
        cfg.enabled = false;
        cfg.lines[0].enabled = false;
        cfg.ensure_ema20_enabled();
        assert!(cfg.enabled);
        assert!(cfg.lines[0].period == 20 && cfg.lines[0].enabled);
        assert_eq!(cfg.lines.len(), 1);

        // 仅有 EMA50 -> 在首位插入 EMA20
        let mut only_50 = EmaConfig {
            enabled: false,
            lines: vec![EmaLine {
                period: 50,
                enabled: true,
                color: EMA_PALETTE[1],
            }],
        };
        only_50.ensure_ema20_enabled();
        assert!(only_50.enabled);
        assert_eq!(only_50.lines.len(), 2);
        assert_eq!(only_50.lines[0].period, 20);
        assert!(only_50.lines[0].enabled);

        // 已满 MAX_EMA_LINES 且无 EMA20 -> 替换首个禁用槽位
        let mut full = EmaConfig {
            enabled: false,
            lines: (0..MAX_EMA_LINES)
                .map(|i| EmaLine {
                    period: 30 + i * 10,
                    enabled: i != 2,
                    color: EMA_PALETTE[i % EMA_PALETTE.len()],
                })
                .collect(),
        };
        full.ensure_ema20_enabled();
        assert!(full.enabled);
        assert_eq!(full.lines.len(), MAX_EMA_LINES);
        assert_eq!(full.lines[2].period, 20);
        assert!(full.lines[2].enabled);

        // 已满 MAX_EMA_LINES 且全部启用 -> 替换最后一条
        let mut full_enabled = EmaConfig {
            enabled: false,
            lines: (0..MAX_EMA_LINES)
                .map(|i| EmaLine {
                    period: 30 + i * 10,
                    enabled: true,
                    color: EMA_PALETTE[i % EMA_PALETTE.len()],
                })
                .collect(),
        };
        full_enabled.ensure_ema20_enabled();
        assert!(full_enabled.enabled);
        assert_eq!(full_enabled.lines.len(), MAX_EMA_LINES);
        assert_eq!(full_enabled.lines.last().unwrap().period, 20);
        assert!(full_enabled.lines.last().unwrap().enabled);
    }
}
