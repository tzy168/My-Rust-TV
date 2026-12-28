use crate::chart::render::draw_dashed_segment;
use crate::model::Candle;
use crate::theme::ThemePalette;
use crate::transform::ChartTransform;
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};

const ATR_PERIOD: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FvgMitigationMode {
    #[default]
    Wick,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FvgThresholdMode {
    Off,
    Low,
    #[default]
    Medium,
    High,
}

impl FvgThresholdMode {
    pub fn atr_multiplier(self) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Low => 0.15,
            Self::Medium => 0.30,
            Self::High => 0.50,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FvgConfig {
    pub enabled: bool,
    pub show_ifvg: bool,
    pub show_filled: bool,
    pub mitigation_mode: FvgMitigationMode,
    pub threshold: FvgThresholdMode,
    pub max_fvg: usize,
    pub max_ifvg: usize,
}

impl Default for FvgConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_ifvg: true,
            show_filled: false,
            mitigation_mode: FvgMitigationMode::Wick,
            threshold: FvgThresholdMode::Medium,
            max_fvg: 5,
            max_ifvg: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FvgZoneKind {
    BullFvg,
    BearFvg,
    BullIfvg,
    BearIfvg,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FvgZone {
    pub kind: FvgZoneKind,
    pub start_idx: usize,
    pub created_idx: usize,
    pub end_idx: usize,
    pub start_time: i64,
    pub end_time: i64,
    pub top: f64,
    pub bottom: f64,
    pub filled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FvgCacheKey {
    len: usize,
    first_time: i64,
    last_time: i64,
    last_open: u64,
    last_high: u64,
    last_low: u64,
    last_close: u64,
    show_ifvg: bool,
    show_filled: bool,
    mitigation_mode: FvgMitigationMode,
    threshold: FvgThresholdMode,
    max_fvg: usize,
    max_ifvg: usize,
}

#[derive(Default)]
pub struct FvgCache {
    key: Option<FvgCacheKey>,
    zones: Vec<FvgZone>,
}

impl FvgCache {
    pub fn get_or_compute(&mut self, candles: &[Candle], config: &FvgConfig) -> &[FvgZone] {
        let Some((first, last)) = candles.first().zip(candles.last()) else {
            self.key = None;
            self.zones.clear();
            return &self.zones;
        };
        let next_key = FvgCacheKey {
            len: candles.len(),
            first_time: first.open_time,
            last_time: last.open_time,
            last_open: last.open.to_bits(),
            last_high: last.high.to_bits(),
            last_low: last.low.to_bits(),
            last_close: last.close.to_bits(),
            show_ifvg: config.show_ifvg,
            show_filled: config.show_filled,
            mitigation_mode: config.mitigation_mode,
            threshold: config.threshold,
            max_fvg: config.max_fvg,
            max_ifvg: config.max_ifvg,
        };
        if self.key != Some(next_key) {
            self.zones = detect_fvgs(candles, config);
            self.key = Some(next_key);
        }
        &self.zones
    }
}

/// 扫描 K 线序列并返回完整 FVG / IFVG 列表（不做显示数量裁剪，供图表渲染与 ICT/SMC 引擎复用）。
pub(crate) fn scan_fvgs_all(
    candles: &[Candle],
    mitigation_mode: FvgMitigationMode,
    threshold: FvgThresholdMode,
    include_ifvg: bool,
) -> Vec<FvgZone> {
    if candles.len() < 3 {
        return Vec::new();
    }

    let last_idx = candles.len() - 1;
    let last_time = candles[last_idx].open_time;
    let use_wick = mitigation_mode == FvgMitigationMode::Wick;
    let atr_mult = threshold.atr_multiplier();
    let mut atr = 0.0_f64;

    let mut zones: Vec<FvgZone> = Vec::new();
    // 尚未完全回补的 FVG 索引
    let mut active_fvgs: Vec<usize> = Vec::new();
    // 尚未被收盘反转的 FVG 索引（用于生成 IFVG）
    let mut pending_inversions: Vec<usize> = Vec::new();
    // 尚未失效的 IFVG 索引
    let mut active_ifvgs: Vec<usize> = Vec::new();

    for i in 0..candles.len() {
        let c = candles[i];

        // 递推 Wilder ATR(14)，用于过滤震荡微缝缺口
        let tr = if i == 0 {
            c.high - c.low
        } else {
            let prev_close = candles[i - 1].close;
            (c.high - c.low)
                .max((c.high - prev_close).abs())
                .max((c.low - prev_close).abs())
        };
        atr = if i == 0 {
            tr
        } else if i < ATR_PERIOD {
            atr + (tr - atr) / (i + 1) as f64
        } else {
            (atr * (ATR_PERIOD - 1) as f64 + tr) / ATR_PERIOD as f64
        };

        // 1. 检查未回补 FVG 是否在本根 K 线被完全回补
        let mut idx = active_fvgs.len();
        while idx > 0 {
            idx -= 1;
            let zi = active_fvgs[idx];
            let z = &mut zones[zi];
            let filled = match z.kind {
                FvgZoneKind::BullFvg => {
                    if use_wick {
                        c.low <= z.bottom
                    } else {
                        c.close <= z.bottom
                    }
                }
                FvgZoneKind::BearFvg => {
                    if use_wick {
                        c.high >= z.top
                    } else {
                        c.close >= z.top
                    }
                }
                _ => false,
            };
            if filled {
                z.filled = true;
                z.end_idx = i;
                z.end_time = c.open_time;
                active_fvgs.swap_remove(idx);
            }
        }

        // 2. 检查未失效 IFVG 是否被反向收盘突破
        if include_ifvg {
            let mut idx = active_ifvgs.len();
            while idx > 0 {
                idx -= 1;
                let zi = active_ifvgs[idx];
                let z = &mut zones[zi];
                let invalidated = match z.kind {
                    FvgZoneKind::BullIfvg => c.close < z.bottom,
                    FvgZoneKind::BearIfvg => c.close > z.top,
                    _ => false,
                };
                if invalidated {
                    z.filled = true;
                    z.end_idx = i;
                    z.end_time = c.open_time;
                    active_ifvgs.swap_remove(idx);
                }
            }

            // 3. 检查历史 FVG 是否在本根 K 线被收盘穿透，从而翻转为 IFVG
            let mut idx = pending_inversions.len();
            while idx > 0 {
                idx -= 1;
                let zi = pending_inversions[idx];
                let (kind, top, bottom) = (zones[zi].kind, zones[zi].top, zones[zi].bottom);
                let inverted_kind = match kind {
                    FvgZoneKind::BullFvg if c.close < bottom => Some(FvgZoneKind::BearIfvg),
                    FvgZoneKind::BearFvg if c.close > top => Some(FvgZoneKind::BullIfvg),
                    _ => None,
                };
                if let Some(ifvg_kind) = inverted_kind {
                    let new_idx = zones.len();
                    zones.push(FvgZone {
                        kind: ifvg_kind,
                        start_idx: i,
                        created_idx: i,
                        end_idx: last_idx,
                        start_time: c.open_time,
                        end_time: last_time,
                        top,
                        bottom,
                        filled: false,
                    });
                    active_ifvgs.push(new_idx);
                    pending_inversions.swap_remove(idx);
                }
            }
        }

        // 4. 检测以当前 K 线为第 3 根的新 FVG（需满足 ATR 最小缺口阈值）
        if i >= 2 {
            let c0 = candles[i - 2];
            let min_gap = atr * atr_mult;
            let new_zone = if c.low > c0.high && (c.low - c0.high) >= min_gap {
                Some((FvgZoneKind::BullFvg, c.low, c0.high))
            } else if c.high < c0.low && (c0.low - c.high) >= min_gap {
                Some((FvgZoneKind::BearFvg, c0.low, c.high))
            } else {
                None
            };
            if let Some((kind, top, bottom)) = new_zone {
                let zi = zones.len();
                zones.push(FvgZone {
                    kind,
                    start_idx: i - 2,
                    created_idx: i,
                    end_idx: last_idx,
                    start_time: c0.open_time,
                    end_time: last_time,
                    top,
                    bottom,
                    filled: false,
                });
                active_fvgs.push(zi);
                if include_ifvg {
                    pending_inversions.push(zi);
                }
            }
        }
    }

    zones
}

/// 扫描 K 线序列，识别看涨 / 看跌 FVG 及可选的 IFVG（反转公允价值缺口）。
/// - FVG：第 3 根 K 线与第 1 根 K 线间无重叠形成缺口；完全回补后停止延伸。
/// - IFVG：当后续 K 线收盘实体突破原 FVG 远端边界时，原 FVG 极性反转生成 IFVG，
///   直至后续 K 线收盘反向突破其远端边界后停止延伸。
pub fn detect_fvgs(candles: &[Candle], config: &FvgConfig) -> Vec<FvgZone> {
    let zones = scan_fvgs_all(
        candles,
        config.mitigation_mode,
        config.threshold,
        config.show_ifvg,
    );

    // 仅保留最近的 FVG / IFVG，避免历史缺口铺满屏幕
    let max_fvg = config.max_fvg.max(1);
    let max_ifvg = config.max_ifvg.max(1);
    let (mut act_fvg, mut act_ifvg, mut fill_fvg, mut fill_ifvg) = (0usize, 0usize, 0usize, 0usize);
    let mut kept = Vec::new();
    for z in zones.into_iter().rev() {
        if z.filled && !config.show_filled {
            continue;
        }
        let is_ifvg = matches!(z.kind, FvgZoneKind::BullIfvg | FvgZoneKind::BearIfvg);
        let (count, limit) = match (z.filled, is_ifvg) {
            (false, false) => (&mut act_fvg, max_fvg),
            (false, true) => (&mut act_ifvg, max_ifvg),
            (true, false) => (&mut fill_fvg, max_fvg),
            (true, true) => (&mut fill_ifvg, max_ifvg),
        };
        if *count < limit {
            *count += 1;
            kept.push(z);
        }
    }
    kept.reverse();
    kept
}

fn zone_base_color(kind: FvgZoneKind, palette: &ThemePalette) -> Color32 {
    match kind {
        FvgZoneKind::BullFvg => palette.bull,
        FvgZoneKind::BearFvg => palette.bear,
        FvgZoneKind::BullIfvg => Color32::from_rgb(14, 165, 233),
        FvgZoneKind::BearIfvg => Color32::from_rgb(168, 85, 247),
    }
}

fn zone_label(kind: FvgZoneKind) -> &'static str {
    match kind {
        FvgZoneKind::BullFvg | FvgZoneKind::BearFvg => "FVG",
        FvgZoneKind::BullIfvg | FvgZoneKind::BearIfvg => "IFVG",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_fvg_zones(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    config: &FvgConfig,
    cache: &mut FvgCache,
    palette: &ThemePalette,
) {
    if !config.enabled || candles.len() < 3 {
        return;
    }

    let zones = cache.get_or_compute(candles, config);
    if zones.is_empty() {
        return;
    }

    let t_min = transform.viewport.t_min;
    let t_max = transform.viewport.t_max;
    let p_min = transform.viewport.p_min;
    let p_max = transform.viewport.p_max;
    let active_ext_ms = interval_ms as f64;
    let is_dark = palette.plot_bg.r() < 128;

    for z in zones {
        let end_t = if z.filled {
            z.end_time as f64
        } else {
            z.end_time as f64 + active_ext_ms
        };
        if end_t < t_min || (z.start_time as f64) > t_max || z.top < p_min || z.bottom > p_max {
            continue;
        }

        let x1 = transform
            .time_to_x(z.start_time as f64)
            .max(plot_rect.left());
        let x2 = transform.time_to_x(end_t).min(plot_rect.right());
        if x2 <= x1 + 0.5 {
            continue;
        }

        let y_top = transform.price_to_y(z.top);
        let y_bot = transform.price_to_y(z.bottom);
        let rect = Rect::from_min_max(
            Pos2::new(x1, y_top.min(y_bot)),
            Pos2::new(x2, y_top.max(y_bot)),
        );
        if !rect.intersects(plot_rect) {
            continue;
        }

        let base = zone_base_color(z.kind, palette);
        let (fill_alpha, border_alpha, text_alpha) = if z.filled {
            if is_dark {
                (16u8, 60u8, 105u8)
            } else {
                (20u8, 70u8, 115u8)
            }
        } else if is_dark {
            (46u8, 150u8, 200u8)
        } else {
            (42u8, 155u8, 210u8)
        };

        let fill = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), fill_alpha);
        let border_col =
            Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), border_alpha);

        painter.rect_filled(rect, 0.0, fill);

        let stroke = Stroke::new(1.0_f32, border_col);
        if z.filled {
            draw_dashed_segment(painter, rect.left_top(), rect.right_top(), stroke, 4.0, 3.0);
            draw_dashed_segment(
                painter,
                rect.left_bottom(),
                rect.right_bottom(),
                stroke,
                4.0,
                3.0,
            );
            draw_dashed_segment(
                painter,
                rect.left_top(),
                rect.left_bottom(),
                stroke,
                4.0,
                3.0,
            );
            draw_dashed_segment(
                painter,
                rect.right_top(),
                rect.right_bottom(),
                stroke,
                4.0,
                3.0,
            );
        } else {
            painter.rect_stroke(rect, 0.0, stroke);
        }

        if rect.height() >= 12.0 && rect.width() >= 34.0 {
            let text_col =
                Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), text_alpha);
            painter.text(
                Pos2::new(rect.right() - 4.0, rect.center().y),
                Align2::RIGHT_CENTER,
                zone_label(z.kind),
                FontId::proportional(9.5),
                text_col,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candle(ts: i64, open: f64, high: f64, low: f64, close: f64) -> Candle {
        Candle {
            open_time: ts,
            open,
            high,
            low,
            close,
            volume: 100.0,
            close_time: ts + 59_999,
        }
    }

    #[test]
    fn test_bull_fvg_wick_mitigation_and_ifvg_lifecycle() {
        let candles = vec![
            candle(0, 96.0, 100.0, 95.0, 99.0),
            candle(1, 99.0, 110.0, 99.0, 109.0),
            candle(2, 109.0, 114.0, 105.0, 112.0), // Bull FVG [100, 105]
            candle(3, 112.0, 113.0, 102.0, 108.0), // 部分回补，未完全回补
            candle(4, 108.0, 108.0, 99.5, 101.0),  // 影线完全回补，但收盘未跌破
            candle(5, 101.0, 101.5, 96.0, 97.0),   // 收盘跌破下沿 -> 生成 Bearish IFVG
            candle(6, 97.0, 103.0, 95.0, 96.0),    // 回踩 IFVG 未突破上沿
            candle(7, 96.0, 108.0, 96.0, 107.0),   // 收盘突破上沿 -> IFVG 失效
        ];

        let cfg = FvgConfig {
            enabled: true,
            show_ifvg: true,
            show_filled: true,
            mitigation_mode: FvgMitigationMode::Wick,
            ..Default::default()
        };
        let zones = detect_fvgs(&candles, &cfg);

        let bull_fvg = zones
            .iter()
            .find(|z| z.kind == FvgZoneKind::BullFvg && (z.bottom - 100.0).abs() < 1e-9)
            .expect("bull fvg");
        assert_eq!(bull_fvg.start_time, 0);
        assert_eq!(bull_fvg.end_time, 4);
        assert!(bull_fvg.filled);
        assert!((bull_fvg.top - 105.0).abs() < 1e-9);

        let bear_ifvg = zones
            .iter()
            .find(|z| z.kind == FvgZoneKind::BearIfvg && (z.bottom - 100.0).abs() < 1e-9)
            .expect("bear ifvg");
        assert_eq!(bear_ifvg.start_time, 5);
        assert_eq!(bear_ifvg.end_time, 7);
        assert!(bear_ifvg.filled);
    }

    #[test]
    fn test_bear_fvg_close_mitigation_and_active_bull_ifvg() {
        let candles = vec![
            candle(0, 110.0, 112.0, 105.0, 106.0),
            candle(1, 106.0, 106.0, 95.0, 96.0),
            candle(2, 96.0, 100.0, 92.0, 94.0), // Bear FVG [100, 105]
            candle(3, 94.0, 106.0, 93.0, 103.0), // 影线刺破但收盘在内部
            candle(4, 103.0, 109.0, 102.0, 108.0), // 收盘突破上沿 -> 回补 + 生成活跃 Bullish IFVG
            candle(5, 108.0, 110.0, 102.0, 106.0), // 回踩不破下沿，继续延伸
        ];

        let cfg = FvgConfig {
            enabled: true,
            show_ifvg: true,
            show_filled: true,
            mitigation_mode: FvgMitigationMode::Close,
            ..Default::default()
        };
        let zones = detect_fvgs(&candles, &cfg);

        let bear_fvg = zones
            .iter()
            .find(|z| z.kind == FvgZoneKind::BearFvg)
            .expect("bear fvg");
        assert_eq!(bear_fvg.start_time, 0);
        assert_eq!(bear_fvg.end_time, 4);
        assert!(bear_fvg.filled);

        let bull_ifvg = zones
            .iter()
            .find(|z| z.kind == FvgZoneKind::BullIfvg)
            .expect("bull ifvg");
        assert_eq!(bull_ifvg.start_time, 4);
        assert_eq!(bull_ifvg.end_time, 5);
        assert!(!bull_ifvg.filled);
    }

    #[test]
    fn test_unfilled_fvg_extends_to_latest_candle() {
        let candles = vec![
            candle(10, 96.0, 100.0, 95.0, 99.0),
            candle(20, 99.0, 110.0, 99.0, 109.0),
            candle(30, 109.0, 114.0, 105.0, 112.0),
            candle(40, 112.0, 116.0, 108.0, 115.0),
        ];

        let cfg = FvgConfig {
            enabled: true,
            show_ifvg: false,
            show_filled: true,
            mitigation_mode: FvgMitigationMode::Wick,
            ..Default::default()
        };
        let zones = detect_fvgs(&candles, &cfg);
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].kind, FvgZoneKind::BullFvg);
        assert_eq!(zones[0].start_time, 10);
        assert_eq!(zones[0].end_time, 40);
        assert!(!zones[0].filled);
    }

    #[test]
    fn test_atr_threshold_filters_micro_gaps() {
        // K 线波幅约 10，但 c2.low - c0.high 仅 0.5（远小于 0.3 * ATR）
        let candles = vec![
            candle(0, 95.0, 100.0, 90.0, 99.0),
            candle(1, 99.0, 106.0, 96.0, 105.0),
            candle(2, 105.0, 110.5, 100.5, 109.0),
        ];

        let strict_cfg = FvgConfig {
            enabled: true,
            threshold: FvgThresholdMode::Medium,
            ..Default::default()
        };
        assert!(detect_fvgs(&candles, &strict_cfg).is_empty());

        let off_cfg = FvgConfig {
            enabled: true,
            threshold: FvgThresholdMode::Off,
            ..Default::default()
        };
        assert_eq!(detect_fvgs(&candles, &off_cfg).len(), 1);
    }

    #[test]
    fn test_max_fvg_cap_keeps_most_recent_active_zones() {
        // 连续单边上涨，产生多个未回补 Bull FVG
        let candles: Vec<Candle> = (0..10)
            .map(|i| {
                let base = 100.0 + i as f64 * 20.0;
                candle(i, base, base + 12.0, base - 2.0, base + 10.0)
            })
            .collect();

        let cfg = FvgConfig {
            enabled: true,
            show_ifvg: false,
            show_filled: false,
            threshold: FvgThresholdMode::Off,
            max_fvg: 3,
            ..Default::default()
        };
        let zones = detect_fvgs(&candles, &cfg);
        assert_eq!(zones.len(), 3);
        let starts: Vec<i64> = zones.iter().map(|z| z.start_time).collect();
        assert_eq!(starts, vec![5, 6, 7]);
    }
}
