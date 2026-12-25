use crate::chart::ema::compute_ema;
use crate::chart::render::draw_dashed_segment;
use crate::model::{format_price, Candle};
use crate::theme::{contrast_fg, ThemePalette};
use crate::transform::ChartTransform;
use egui::{Color32, FontId, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const ATR_PERIOD: usize = 14;
const EMA_PERIOD: usize = 20;
const SWING_LEFT: usize = 5;
const SWING_RIGHT: usize = 2;
const MAX_PULLBACK_BARS: usize = 20;
const MAX_BO_AGE_BARS: usize = 20;
const GAP_BAR_MIN_STREAK: usize = 20;
const MAX_GAP_WAIT_BARS: usize = 8;
const MAX_GAP_BAR_SIGNALS: usize = 12;
const MAX_GAP_LINE_AGE: usize = 30;
const MAX_ACTIVE_PLAN_AGE: usize = 35;
const MAX_CLOSED_PLAN_AGE: usize = 12;
const MIN_DYNAMIC_RR: f64 = 1.2;
const MAX_DYNAMIC_RR: f64 = 4.0;
const MAX_RECENT_SWINGS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PaSensitivity {
    Relaxed,
    #[default]
    Standard,
    Strict,
}

impl PaSensitivity {
    fn pullback_atr_mult(self) -> f64 {
        match self {
            Self::Relaxed => 0.25,
            Self::Standard => 0.40,
            Self::Strict => 0.60,
        }
    }

    fn bo_close_atr_mult(self) -> f64 {
        match self {
            Self::Relaxed => 0.10,
            Self::Standard => 0.18,
            Self::Strict => 0.30,
        }
    }

    fn bo_body_atr_mult(self) -> f64 {
        match self {
            Self::Relaxed => 0.35,
            Self::Standard => 0.48,
            Self::Strict => 0.65,
        }
    }

    fn bo_body_ratio(self) -> f64 {
        match self {
            Self::Relaxed => 0.42,
            Self::Standard => 0.50,
            Self::Strict => 0.58,
        }
    }

    fn gap_touch_atr_tol(self) -> f64 {
        match self {
            Self::Relaxed => 0.12,
            Self::Standard => 0.05,
            Self::Strict => 0.0,
        }
    }

    fn gap_breach_atr_mult(self) -> f64 {
        match self {
            Self::Relaxed => 1.05,
            Self::Standard => 0.85,
            Self::Strict => 0.65,
        }
    }

    fn gap_confirm_close_pos(self) -> f64 {
        match self {
            Self::Relaxed => 0.45,
            Self::Standard => 0.52,
            Self::Strict => 0.60,
        }
    }

    fn plan_close_pos_min(self) -> f64 {
        match self {
            Self::Relaxed => 0.48,
            Self::Standard => 0.55,
            Self::Strict => 0.62,
        }
    }

    fn plan_max_bar_atr(self) -> f64 {
        match self {
            Self::Relaxed => 3.4,
            Self::Standard => 2.8,
            Self::Strict => 2.3,
        }
    }

    fn plan_max_risk_atr(self) -> f64 {
        match self {
            Self::Relaxed => 4.5,
            Self::Standard => 3.6,
            Self::Strict => 3.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PriceActionConfig {
    pub enabled: bool,
    pub ema_filter: bool,
    pub show_h2_l2: bool,
    pub show_h1_l1: bool,
    pub show_bo_bp: bool,
    pub show_active_bo: bool,
    pub show_gap_bar: bool,
    pub show_trade_plan: bool,
    pub sensitivity: PaSensitivity,
    pub max_hl_signals: usize,
    pub max_bo_bp: usize,
}

impl Default for PriceActionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            ema_filter: true,
            show_h2_l2: true,
            show_h1_l1: true,
            show_bo_bp: true,
            show_active_bo: true,
            show_gap_bar: true,
            show_trade_plan: true,
            sensitivity: PaSensitivity::Standard,
            max_hl_signals: 16,
            max_bo_bp: 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarCountKind {
    H1,
    H2,
    L1,
    L2,
}

impl BarCountKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::H1 => "H1",
            Self::H2 => "H2",
            Self::L1 => "L1",
            Self::L2 => "L2",
        }
    }

    pub fn is_bull(self) -> bool {
        matches!(self, Self::H1 | Self::H2)
    }

    pub fn is_major(self) -> bool {
        matches!(self, Self::H2 | Self::L2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarCountSignal {
    pub kind: BarCountKind,
    pub open_time: i64,
    pub anchor_price: f64,
    pub near_ema: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakoutKind {
    Bull,
    Bear,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BreakoutPullback {
    pub kind: BreakoutKind,
    pub level: f64,
    pub pivot_time: i64,
    pub bo_time: i64,
    pub bo_anchor: f64,
    pub bp_time: Option<i64>,
    pub bp_anchor: Option<f64>,
    pub end_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapBarStatus {
    /// 价格仍在 EMA20 单侧连续运行 >= 20 根，等待首次回踩 EMA20
    Brewing,
    /// 已首次触碰 EMA20，等待顺势确认 K 线
    Touching,
    /// 已回踩 EMA20 并确认顺势恢复（正式 20GB 信号）
    Confirmed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GapBarSignal {
    pub is_bull: bool,
    pub streak_bars: usize,
    pub extreme_time: i64,
    pub prior_extreme: f64,
    pub signal_time: i64,
    pub anchor_price: f64,
    pub end_time: i64,
    pub status: GapBarStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradePlanStatus {
    Active,
    TargetHit,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaTradePlan {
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

#[derive(Debug, Default, Clone)]
pub struct PriceActionAnalysis {
    pub bar_counts: Vec<BarCountSignal>,
    pub breakouts: Vec<BreakoutPullback>,
    pub gap_bars: Vec<GapBarSignal>,
    pub latest_plan: Option<PaTradePlan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    len: usize,
    first_time: i64,
    last_time: i64,
    last_open: u64,
    last_high: u64,
    last_low: u64,
    last_close: u64,
    config: PriceActionConfig,
}

#[derive(Default)]
pub struct PriceActionCache {
    key: Option<CacheKey>,
    analysis: PriceActionAnalysis,
}

impl PriceActionCache {
    pub fn get_or_compute(
        &mut self,
        candles: &[Candle],
        config: &PriceActionConfig,
    ) -> &PriceActionAnalysis {
        let Some((first, last)) = candles.first().zip(candles.last()) else {
            self.key = None;
            self.analysis.bar_counts.clear();
            self.analysis.breakouts.clear();
            self.analysis.gap_bars.clear();
            self.analysis.latest_plan = None;
            return &self.analysis;
        };
        let next_key = CacheKey {
            len: candles.len(),
            first_time: first.open_time,
            last_time: last.open_time,
            last_open: last.open.to_bits(),
            last_high: last.high.to_bits(),
            last_low: last.low.to_bits(),
            last_close: last.close.to_bits(),
            config: *config,
        };
        if self.key != Some(next_key) {
            self.analysis = detect_price_action(candles, config);
            self.key = Some(next_key);
        }
        &self.analysis
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrendBias {
    Bull,
    Bear,
    Neutral,
}

#[derive(Debug, Clone, Copy)]
struct SwingPoint {
    idx: usize,
    time: i64,
    price: f64,
    consumed: bool,
}

#[derive(Debug, Clone, Copy)]
struct ActiveBreakout {
    kind: BreakoutKind,
    level: f64,
    pivot_time: i64,
    bo_idx: usize,
    bo_time: i64,
    bo_anchor: f64,
    bo_extreme: f64,
    pb_extreme: f64,
    touched: bool,
}

#[derive(Debug, Clone, Copy)]
struct PlanCandidate {
    idx: usize,
    label: &'static str,
    is_long: bool,
    entry: f64,
    stop: f64,
    pb_extreme: f64,
    ref_extreme: Option<f64>,
    bo_level: Option<f64>,
    is_gap_bar: bool,
    is_breakout_pb: bool,
    quality: u8,
    opposing_swings: [f64; 4],
    opposing_len: usize,
}

fn push_recent_swing(list: &mut Vec<f64>, price: f64) {
    list.push(price);
    if list.len() > MAX_RECENT_SWINGS {
        list.remove(0);
    }
}

fn capture_opposing_swings(swings: &[f64], entry: f64, is_long: bool) -> ([f64; 4], usize) {
    let mut out = [0.0_f64; 4];
    let mut len = 0usize;
    for &p in swings {
        let ahead = if is_long { p > entry } else { p < entry };
        if !ahead {
            continue;
        }
        // 插入排序：保留距离 entry 最近的最多 4 个因果结构位
        let dist = (p - entry).abs();
        let pos = (0..len)
            .find(|&k| dist < (out[k] - entry).abs())
            .unwrap_or(len);
        if pos < 4 {
            let end = len.min(3);
            for k in (pos + 1..=end).rev() {
                out[k] = out[k - 1];
            }
            out[pos] = p;
            if len < 4 {
                len += 1;
            }
        }
    }
    (out, len)
}

fn is_plan_signal_bar_ok(c: Candle, is_long: bool, atr: f64, sens: PaSensitivity) -> bool {
    let range = (c.high - c.low).max(1e-12);
    if range > atr * sens.plan_max_bar_atr() {
        return false;
    }
    let (same_dir, close_pos) = if is_long {
        (c.close > c.open, (c.close - c.low) / range)
    } else {
        (c.close < c.open, (c.high - c.close) / range)
    };
    let strong_body = same_dir && close_pos >= sens.plan_close_pos_min();
    let pin_rejection = close_pos >= 0.62 && range >= 0.35 * atr;
    strong_body || pin_rejection
}

fn compute_dynamic_target(cand: &PlanCandidate) -> Option<(f64, f64, &'static str)> {
    let risk = (cand.entry - cand.stop).abs();
    if risk <= 1e-9 {
        return None;
    }
    let dir = if cand.is_long { 1.0 } else { -1.0 };
    let rr_of = |price: f64| -> Option<f64> {
        let dist = (price - cand.entry) * dir;
        (dist > 1e-9).then_some(dist / risk)
    };
    let cap_target = |price: f64, raw_rr: f64, reason: &'static str| -> (f64, f64, &'static str) {
        if raw_rr > MAX_DYNAMIC_RR {
            (
                cand.entry + dir * risk * MAX_DYNAMIC_RR,
                MAX_DYNAMIC_RR,
                reason,
            )
        } else {
            (price, raw_rr, reason)
        }
    };
    let extreme_reason = if cand.is_long { "前高" } else { "前低" };
    let swing_reason = if cand.is_long { "前阻" } else { "前撑" };

    // 在合法盈亏比区间 [MIN_DYNAMIC_RR, MAX_DYNAMIC_RR] 内查找最近的历史阻力/支撑位
    let nearest_valid_swing = cand.opposing_swings[..cand.opposing_len]
        .iter()
        .copied()
        .find_map(|p| {
            let rr = rr_of(p)?;
            (MIN_DYNAMIC_RR..=MAX_DYNAMIC_RR)
                .contains(&rr)
                .then_some((p, rr, swing_reason))
        });

    // 等距测算目标（Measured Move）：回调/突破腿一倍延伸
    let mm_pb = cand.ref_extreme.map(|ext| {
        let leg = (ext - cand.pb_extreme).abs();
        ext + dir * leg
    });
    let mm_bo = cand.ref_extreme.zip(cand.bo_level).map(|(ext, lvl)| {
        let leg = (ext - lvl).abs();
        ext + dir * leg
    });

    if cand.is_gap_bar {
        // 20GB 核心交易逻辑：优先重新测试前高/前低
        if let Some((ext, rr)) = cand.ref_extreme.and_then(|ext| {
            rr_of(ext)
                .filter(|&r| r >= MIN_DYNAMIC_RR)
                .map(|r| (ext, r))
        }) {
            if rr > MAX_DYNAMIC_RR {
                return nearest_valid_swing.or_else(|| Some(cap_target(ext, rr, extreme_reason)));
            }
            return Some(cap_target(ext, rr, extreme_reason));
        }
        if let Some(sw) = nearest_valid_swing {
            return Some(sw);
        }
        return mm_pb
            .and_then(|mm| rr_of(mm).filter(|&r| r >= MIN_DYNAMIC_RR).map(|r| (mm, r)))
            .map(|(mm, rr)| cap_target(mm, rr, "等距"));
    }

    if cand.is_breakout_pb {
        // 突破回调（BP）：优先尊重前方近距阻力/支撑，否则取突破/回踩等距测算目标
        let best_mm = mm_pb
            .and_then(|p| rr_of(p).filter(|&r| r >= MIN_DYNAMIC_RR).map(|r| (p, r)))
            .or_else(|| {
                mm_bo.and_then(|p| rr_of(p).filter(|&r| r >= MIN_DYNAMIC_RR).map(|r| (p, r)))
            });
        if let Some((sw_p, sw_rr, sw_reason)) = nearest_valid_swing
            .filter(|&(_, sw_rr, _)| best_mm.is_none_or(|(_, mm_rr)| sw_rr <= mm_rr))
        {
            return Some((sw_p, sw_rr, sw_reason));
        }
        if let Some((mm_p, mm_rr)) = best_mm {
            return Some(cap_target(mm_p, mm_rr, "等距"));
        }
        return cand
            .ref_extreme
            .and_then(|ext| {
                rr_of(ext)
                    .filter(|&r| r >= MIN_DYNAMIC_RR)
                    .map(|r| (ext, r))
            })
            .map(|(ext, rr)| cap_target(ext, rr, extreme_reason));
    }

    // H2 / H2·E / L2 / L2·E：优先前波段极值，若已贴近则切换前阻/前撑或回调等距目标
    if let Some((ext, rr)) = cand.ref_extreme.and_then(|ext| {
        rr_of(ext)
            .filter(|&r| r >= MIN_DYNAMIC_RR)
            .map(|r| (ext, r))
    }) {
        if let Some((sw_p, sw_rr, sw_reason)) =
            nearest_valid_swing.filter(|&(_, sw_rr, _)| sw_rr < rr)
        {
            return Some((sw_p, sw_rr, sw_reason));
        }
        return Some(cap_target(ext, rr, extreme_reason));
    }
    if let Some(sw) = nearest_valid_swing {
        return Some(sw);
    }
    mm_pb
        .and_then(|mm| rr_of(mm).filter(|&r| r >= MIN_DYNAMIC_RR).map(|r| (mm, r)))
        .map(|(mm, rr)| cap_target(mm, rr, "等距"))
}

#[allow(clippy::too_many_arguments)]
fn try_update_candidate(
    latest: &mut Option<PlanCandidate>,
    idx: usize,
    c: Candle,
    label: &'static str,
    is_long: bool,
    entry: f64,
    stop: f64,
    pb_extreme: f64,
    ref_extreme: Option<f64>,
    bo_level: Option<f64>,
    is_gap_bar: bool,
    is_breakout_pb: bool,
    quality: u8,
    atr: f64,
    sens: PaSensitivity,
    swings: &[f64],
) {
    let risk = (entry - stop).abs();
    if risk <= 1e-9 || risk > atr * sens.plan_max_risk_atr() {
        return;
    }
    if !is_plan_signal_bar_ok(c, is_long, atr, sens) {
        return;
    }

    let (opposing_swings, opposing_len) = capture_opposing_swings(swings, entry, is_long);
    let mut cand = PlanCandidate {
        idx,
        label,
        is_long,
        entry,
        stop,
        pb_extreme,
        ref_extreme,
        bo_level,
        is_gap_bar,
        is_breakout_pb,
        quality,
        opposing_swings,
        opposing_len,
    };

    // 同根 K 线同方向共振合并：升级为高置信标签并保留更优结构止损
    if let Some(prev) = (*latest).filter(|p| p.idx == idx && p.is_long == is_long) {
        cand.label = if is_gap_bar {
            match prev.label {
                "H2" | "H2·E" => "20GB+H2",
                "L2" | "L2·E" => "20GB+L2",
                "BP" => "20GB+BP",
                _ => "20GB+共振",
            }
        } else if is_breakout_pb {
            match prev.label {
                "H2" | "H2·E" => "H2+BP",
                "L2" | "L2·E" => "L2+BP",
                _ => "BP+共振",
            }
        } else {
            prev.label
        };
        cand.quality = 3;
        cand.is_gap_bar |= prev.is_gap_bar;
        cand.is_breakout_pb |= prev.is_breakout_pb;
        cand.bo_level = cand.bo_level.or(prev.bo_level);
        // 同向共振时取更紧但不少于 0.25*ATR 缓冲的止损位
        let tighter_stop = if is_long {
            cand.stop.max(prev.stop).min(entry - 0.25 * atr)
        } else {
            cand.stop.min(prev.stop).max(entry + 0.25 * atr)
        };
        cand.stop = tighter_stop;
    }

    if compute_dynamic_target(&cand).is_some() {
        *latest = Some(cand);
    }
}

#[derive(Default)]
struct GapStreakTracker {
    streak: usize,
    extreme: f64,
    extreme_time: i64,
}

impl GapStreakTracker {
    fn reset(&mut self) {
        self.streak = 0;
        self.extreme = 0.0;
        self.extreme_time = 0;
    }

    fn push(&mut self, price: f64, time: i64, is_bull: bool) {
        if self.streak == 0
            || (is_bull && price > self.extreme)
            || (!is_bull && price < self.extreme)
        {
            self.extreme = price;
            self.extreme_time = time;
        }
        self.streak += 1;
    }
}

#[derive(Debug, Clone, Copy)]
struct PendingGapBar {
    streak_bars: usize,
    extreme_time: i64,
    prior_extreme: f64,
    touch_idx: usize,
    touch_time: i64,
    touch_anchor: f64,
    pb_extreme: f64,
    wrong_side_closes: u8,
}

#[allow(clippy::too_many_arguments)]
fn step_gap_bar_side(
    is_bull: bool,
    i: usize,
    c: Candle,
    prev: Candle,
    ev: f64,
    atr: f64,
    sens: PaSensitivity,
    streak: &mut GapStreakTracker,
    pending: &mut Option<PendingGapBar>,
) -> Option<(GapBarSignal, f64)> {
    let range = (c.high - c.low).max(1e-12);
    let is_gap_bar = if is_bull { c.low > ev } else { c.high < ev };
    let extreme_px = if is_bull { c.high } else { c.low };
    let pb_px = if is_bull { c.low } else { c.high };
    let wrong_side = if is_bull { c.close < ev } else { c.close > ev };
    let breach_mult = sens.gap_breach_atr_mult();
    let deep_breach = if is_bull {
        c.close < ev - breach_mult * atr
    } else {
        c.close > ev + breach_mult * atr
    };
    let close_pos = if is_bull {
        (c.close - c.low) / range
    } else {
        (c.high - c.close) / range
    };
    let same_dir_body = if is_bull {
        c.close > c.open
    } else {
        c.close < c.open
    };
    let wrong_side_limit: u8 = if sens == PaSensitivity::Strict { 2 } else { 3 };

    if let Some(mut p) = *pending {
        if is_gap_bar {
            streak.push(extreme_px, c.open_time, is_bull);
        } else {
            streak.reset();
        }

        let age = i.saturating_sub(p.touch_idx);
        p.pb_extreme = if is_bull {
            p.pb_extreme.min(c.low)
        } else {
            p.pb_extreme.max(c.high)
        };
        if wrong_side {
            p.wrong_side_closes = p.wrong_side_closes.saturating_add(1);
        } else {
            p.wrong_side_closes = 0;
        }

        if age > MAX_GAP_WAIT_BARS || deep_breach || p.wrong_side_closes >= wrong_side_limit {
            *pending = None;
            return None;
        }

        let close_ok = if is_bull {
            if sens == PaSensitivity::Relaxed {
                c.close >= ev - 0.12 * atr
            } else {
                c.close > ev
            }
        } else if sens == PaSensitivity::Relaxed {
            c.close <= ev + 0.12 * atr
        } else {
            c.close < ev
        };
        let broke_prev = if is_bull {
            c.high > prev.high && is_bull_signal_quality(c)
        } else {
            c.low < prev.low && is_bear_signal_quality(c)
        };
        let resume = (same_dir_body && close_pos >= sens.gap_confirm_close_pos())
            || (sens != PaSensitivity::Strict && broke_prev);

        if close_ok && resume {
            *pending = None;
            streak.reset();
            let sig = GapBarSignal {
                is_bull,
                streak_bars: p.streak_bars,
                extreme_time: p.extreme_time,
                prior_extreme: p.prior_extreme,
                signal_time: c.open_time,
                anchor_price: pb_px,
                end_time: c.open_time,
                status: GapBarStatus::Confirmed,
            };
            return Some((sig, p.pb_extreme));
        }

        let passed_extreme = if is_bull {
            c.high > p.prior_extreme
        } else {
            c.low < p.prior_extreme
        };
        *pending = if passed_extreme { None } else { Some(p) };
        return None;
    }

    // 尚未处于回踩观察期：判断是否满足 >=20 根均线缺口后的首次回踩 EMA20
    let exact_touch = !is_gap_bar;
    let pb_depth = if is_bull {
        streak.extreme - c.low
    } else {
        c.high - streak.extreme
    };
    let tol = sens.gap_touch_atr_tol();
    let dist_to_ema = if is_bull { c.low - ev } else { ev - c.high };
    let moved_toward_ema = if is_bull {
        c.low < prev.low
    } else {
        c.high > prev.high
    };
    let near_touch = !exact_touch
        && tol > 0.0
        && dist_to_ema <= tol * atr
        && moved_toward_ema
        && pb_depth >= 0.65 * atr;

    if streak.streak >= GAP_BAR_MIN_STREAK
        && ((exact_touch && pb_depth >= 0.25 * atr) || near_touch)
    {
        let p = PendingGapBar {
            streak_bars: streak.streak,
            extreme_time: streak.extreme_time,
            prior_extreme: streak.extreme,
            touch_idx: i,
            touch_time: c.open_time,
            touch_anchor: pb_px,
            pb_extreme: pb_px,
            wrong_side_closes: u8::from(wrong_side),
        };
        if exact_touch {
            streak.reset();
        } else {
            streak.push(extreme_px, c.open_time, is_bull);
        }

        if deep_breach {
            return None;
        }

        let close_right_side = if is_bull { c.close > ev } else { c.close < ev };
        let body_bounce = same_dir_body && close_pos >= sens.gap_confirm_close_pos();
        let pin_bounce = sens != PaSensitivity::Strict && close_pos >= 0.68 && range >= 0.35 * atr;

        if close_right_side && (body_bounce || pin_bounce) {
            streak.reset();
            let sig = GapBarSignal {
                is_bull,
                streak_bars: p.streak_bars,
                extreme_time: p.extreme_time,
                prior_extreme: p.prior_extreme,
                signal_time: c.open_time,
                anchor_price: pb_px,
                end_time: c.open_time,
                status: GapBarStatus::Confirmed,
            };
            return Some((sig, p.pb_extreme));
        }

        *pending = Some(p);
        return None;
    }

    if is_gap_bar {
        streak.push(extreme_px, c.open_time, is_bull);
    } else {
        streak.reset();
    }
    None
}

#[derive(Default)]
struct PullbackTracker {
    active: bool,
    leg_extreme: f64,
    pb_extreme: f64,
    count: u8,
    waiting_new_leg: bool,
    bars: usize,
}

impl PullbackTracker {
    fn reset_pullback(&mut self) {
        self.active = false;
        self.count = 0;
        self.waiting_new_leg = false;
        self.bars = 0;
    }
}

#[inline]
fn ema_at(ema: &[f64], idx: usize) -> Option<f64> {
    idx.checked_sub(EMA_PERIOD - 1)
        .and_then(|k| ema.get(k).copied())
}

fn compute_atr_series(candles: &[Candle]) -> Vec<f64> {
    let mut out = Vec::with_capacity(candles.len());
    let mut atr = 0.0_f64;
    for (i, c) in candles.iter().enumerate() {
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
        out.push(atr);
    }
    out
}

fn trend_bias_at(candles: &[Candle], ema: &[f64], atr: f64, idx: usize) -> TrendBias {
    if idx < EMA_PERIOD + 3 {
        return TrendBias::Neutral;
    }
    let Some(ema_now) = ema_at(ema, idx) else {
        return TrendBias::Neutral;
    };
    let Some(ema_prev) = ema_at(ema, idx - 4) else {
        return TrendBias::Neutral;
    };

    let win_start = idx.saturating_sub(9).max(EMA_PERIOD - 1);
    let win_len = idx - win_start + 1;
    let mut above = 0usize;
    let mut below = 0usize;
    for (k, candle) in candles.iter().enumerate().take(idx + 1).skip(win_start) {
        if let Some(ev) = ema_at(ema, k) {
            if candle.close > ev {
                above += 1;
            } else if candle.close < ev {
                below += 1;
            }
        }
    }

    let slope = ema_now - ema_prev;
    let close = candles[idx].close;
    let bull_ratio = above * 10 >= win_len * 7;
    let bear_ratio = below * 10 >= win_len * 7;

    if bull_ratio
        && (slope > 0.0 || (above * 10 >= win_len * 8 && slope >= -0.05 * atr))
        && close >= ema_now - 0.65 * atr
    {
        TrendBias::Bull
    } else if bear_ratio
        && (slope < 0.0 || (below * 10 >= win_len * 8 && slope <= 0.05 * atr))
        && close <= ema_now + 0.65 * atr
    {
        TrendBias::Bear
    } else {
        TrendBias::Neutral
    }
}

fn is_strong_bull_breakout(c: Candle, prev: Candle, atr: f64, sens: PaSensitivity) -> bool {
    let range = (c.high - c.low).max(1e-12);
    let body = c.close - c.open;
    let single = body > 0.0
        && body >= atr * sens.bo_body_atr_mult()
        && (body / range) >= sens.bo_body_ratio()
        && (c.high - c.close) <= 0.35 * range;
    let two_bar = prev.close > prev.open
        && c.close > c.open
        && (c.close - prev.open) >= atr * sens.bo_body_atr_mult() * 1.6
        && (c.high - c.close) <= 0.40 * range;
    single || two_bar
}

fn is_strong_bear_breakout(c: Candle, prev: Candle, atr: f64, sens: PaSensitivity) -> bool {
    let range = (c.high - c.low).max(1e-12);
    let body = c.open - c.close;
    let single = body > 0.0
        && body >= atr * sens.bo_body_atr_mult()
        && (body / range) >= sens.bo_body_ratio()
        && (c.close - c.low) <= 0.35 * range;
    let two_bar = prev.close < prev.open
        && c.close < c.open
        && (prev.open - c.close) >= atr * sens.bo_body_atr_mult() * 1.6
        && (c.close - c.low) <= 0.40 * range;
    single || two_bar
}

fn is_bull_signal_quality(c: Candle) -> bool {
    let range = (c.high - c.low).max(1e-12);
    c.close >= c.open || (c.close - c.low) / range >= 0.45
}

fn is_bear_signal_quality(c: Candle) -> bool {
    let range = (c.high - c.low).max(1e-12);
    c.close <= c.open || (c.high - c.close) / range >= 0.45
}

/// 扫描 K 线序列，识别 Al Brooks Price Action 核心结构：
/// - H1/H2（多头回调数 K 线买点）与 L1/L2（空头反弹数 K 线卖点）
/// - 突破回调（BO/BP：强突破前波段高低点 → 回踩测试突破位 → 顺势恢复）
/// - 20 根均线缺口（20GB：连续 ≥20 根不碰 EMA20 后首次回踩 EMA20 的高胜率顺势信号）
///
/// 当 `config.ema_filter` 开启时，结合 EMA20 方向与斜率过滤 H/L 与 BO/BP 的逆势噪声信号。
pub fn detect_price_action(candles: &[Candle], config: &PriceActionConfig) -> PriceActionAnalysis {
    let mut analysis = PriceActionAnalysis::default();
    if candles.len() < 10 {
        return analysis;
    }

    let ema = compute_ema(candles, EMA_PERIOD);
    let atr_series = compute_atr_series(candles);
    let last_time = candles.last().unwrap().open_time;
    let sens = config.sensitivity;
    let min_pb_mult = sens.pullback_atr_mult();
    let bo_close_mult = sens.bo_close_atr_mult();

    let mut bull_pb = PullbackTracker::default();
    let mut bear_pb = PullbackTracker::default();
    let mut last_swing_high: Option<SwingPoint> = None;
    let mut last_swing_low: Option<SwingPoint> = None;
    let mut recent_swing_highs: Vec<f64> = Vec::with_capacity(MAX_RECENT_SWINGS);
    let mut recent_swing_lows: Vec<f64> = Vec::with_capacity(MAX_RECENT_SWINGS);
    let mut active_bull_bo: Option<ActiveBreakout> = None;
    let mut active_bear_bo: Option<ActiveBreakout> = None;
    let mut bull_gap_streak = GapStreakTracker::default();
    let mut bear_gap_streak = GapStreakTracker::default();
    let mut pending_bull_gb: Option<PendingGapBar> = None;
    let mut pending_bear_gb: Option<PendingGapBar> = None;

    let mut raw_counts: Vec<BarCountSignal> = Vec::new();
    let mut raw_breakouts: Vec<BreakoutPullback> = Vec::new();
    let mut raw_gap_bars: Vec<(usize, GapBarSignal)> = Vec::new();
    let mut latest_candidate: Option<PlanCandidate> = None;

    for i in 1..candles.len() {
        let c = candles[i];
        let prev = candles[i - 1];
        let atr = atr_series[i].max(1e-9);
        let ema_now = ema_at(&ema, i);
        let ema_prev4 = i.checked_sub(4).and_then(|k| ema_at(&ema, k));
        let bias = trend_bias_at(candles, &ema, atr, i);

        // ------------------------------------------------------------------
        // 1. 因果 Swing High / Swing Low 提取（左 5 根 + 右 2 根确认，无未来函数）
        // ------------------------------------------------------------------
        if i >= SWING_LEFT + SWING_RIGHT {
            let p = i - SWING_RIGHT;
            let pc = candles[p];
            let is_sh = (p - SWING_LEFT..p).all(|k| pc.high > candles[k].high)
                && (p + 1..=i).all(|k| pc.high >= candles[k].high);
            if is_sh {
                last_swing_high = Some(SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.high,
                    consumed: false,
                });
                push_recent_swing(&mut recent_swing_highs, pc.high);
            }
            let is_sl = (p - SWING_LEFT..p).all(|k| pc.low < candles[k].low)
                && (p + 1..=i).all(|k| pc.low <= candles[k].low);
            if is_sl {
                last_swing_low = Some(SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.low,
                    consumed: false,
                });
                push_recent_swing(&mut recent_swing_lows, pc.low);
            }
        }

        // ------------------------------------------------------------------
        // 2. H1 / H2 & L1 / L2 逐根状态机
        // ------------------------------------------------------------------
        if config.show_h1_l1 || config.show_h2_l2 {
            let allow_bull = if config.ema_filter {
                bias == TrendBias::Bull
            } else {
                true
            };
            let allow_bear = if config.ema_filter {
                bias == TrendBias::Bear
            } else {
                true
            };

            // 非 EMA 过滤模式下，外包 K 线按实体方向决断，避免同一根 K 线同时打 H/L
            let outside_bar = c.high > prev.high && c.low < prev.low;
            let prefer_bull_outside = !outside_bar || c.close >= c.open;
            let prefer_bear_outside = !outside_bar || c.close < c.open;

            // --- 多头回调计数 (H1 / H2) ---
            if allow_bull {
                if bull_pb.leg_extreme == 0.0 {
                    let lookback = i.saturating_sub(5);
                    bull_pb.leg_extreme = candles[lookback..=i]
                        .iter()
                        .map(|x| x.high)
                        .fold(f64::NEG_INFINITY, f64::max);
                }

                if bull_pb.active {
                    bull_pb.bars += 1;
                    bull_pb.pb_extreme = bull_pb.pb_extreme.min(c.low);
                    let broken_ema =
                        config.ema_filter && ema_now.is_some_and(|ev| c.close < ev - 0.80 * atr);
                    if bull_pb.bars > MAX_PULLBACK_BARS || broken_ema {
                        bull_pb.reset_pullback();
                    } else {
                        if bull_pb.count == 1
                            && bull_pb.waiting_new_leg
                            && (c.low < prev.low || (c.close < c.open && c.high <= prev.high))
                        {
                            bull_pb.waiting_new_leg = false;
                        }

                        if !bull_pb.waiting_new_leg
                            && c.high > prev.high
                            && prefer_bull_outside
                            && (bull_pb.leg_extreme - bull_pb.pb_extreme) >= atr * min_pb_mult
                            && is_bull_signal_quality(c)
                        {
                            bull_pb.count += 1;
                            let near_ema = ema_now.is_some_and(|ev| {
                                bull_pb.pb_extreme <= ev + 0.35 * atr && c.close >= ev - 0.25 * atr
                            });
                            if bull_pb.count == 1 {
                                if config.show_h1_l1 {
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::H1,
                                        open_time: c.open_time,
                                        anchor_price: c.low,
                                        near_ema,
                                    });
                                }
                                bull_pb.waiting_new_leg = true;
                            } else if bull_pb.count == 2 {
                                if config.show_h2_l2 {
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::H2,
                                        open_time: c.open_time,
                                        anchor_price: c.low,
                                        near_ema,
                                    });
                                    let entry = c.close;
                                    let stop =
                                        (bull_pb.pb_extreme - 0.15 * atr).min(entry - 0.25 * atr);
                                    try_update_candidate(
                                        &mut latest_candidate,
                                        i,
                                        c,
                                        if near_ema { "H2·E" } else { "H2" },
                                        true,
                                        entry,
                                        stop,
                                        bull_pb.pb_extreme,
                                        Some(bull_pb.leg_extreme),
                                        None,
                                        false,
                                        false,
                                        if near_ema { 2 } else { 1 },
                                        atr,
                                        sens,
                                        &recent_swing_highs,
                                    );
                                }
                                bull_pb.reset_pullback();
                            }
                        }
                    }
                }

                // 创新高重置本轮回调；否则在回落时开启新回调追踪
                if c.high > bull_pb.leg_extreme {
                    bull_pb.leg_extreme = c.high;
                    bull_pb.reset_pullback();
                } else if !bull_pb.active && (c.low < prev.low || c.high < prev.high) {
                    bull_pb.active = true;
                    bull_pb.pb_extreme = c.low;
                    bull_pb.count = 0;
                    bull_pb.waiting_new_leg = false;
                    bull_pb.bars = 1;
                }
            } else {
                bull_pb.reset_pullback();
                bull_pb.leg_extreme = 0.0;
            }

            // --- 空头反弹计数 (L1 / L2) ---
            if allow_bear {
                if bear_pb.leg_extreme == 0.0 {
                    let lookback = i.saturating_sub(5);
                    bear_pb.leg_extreme = candles[lookback..=i]
                        .iter()
                        .map(|x| x.low)
                        .fold(f64::INFINITY, f64::min);
                }

                if bear_pb.active {
                    bear_pb.bars += 1;
                    bear_pb.pb_extreme = bear_pb.pb_extreme.max(c.high);
                    let broken_ema =
                        config.ema_filter && ema_now.is_some_and(|ev| c.close > ev + 0.80 * atr);
                    if bear_pb.bars > MAX_PULLBACK_BARS || broken_ema {
                        bear_pb.reset_pullback();
                    } else {
                        if bear_pb.count == 1
                            && bear_pb.waiting_new_leg
                            && (c.high > prev.high || (c.close > c.open && c.low >= prev.low))
                        {
                            bear_pb.waiting_new_leg = false;
                        }

                        if !bear_pb.waiting_new_leg
                            && c.low < prev.low
                            && prefer_bear_outside
                            && (bear_pb.pb_extreme - bear_pb.leg_extreme) >= atr * min_pb_mult
                            && is_bear_signal_quality(c)
                        {
                            bear_pb.count += 1;
                            let near_ema = ema_now.is_some_and(|ev| {
                                bear_pb.pb_extreme >= ev - 0.35 * atr && c.close <= ev + 0.25 * atr
                            });
                            if bear_pb.count == 1 {
                                if config.show_h1_l1 {
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::L1,
                                        open_time: c.open_time,
                                        anchor_price: c.high,
                                        near_ema,
                                    });
                                }
                                bear_pb.waiting_new_leg = true;
                            } else if bear_pb.count == 2 {
                                if config.show_h2_l2 {
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::L2,
                                        open_time: c.open_time,
                                        anchor_price: c.high,
                                        near_ema,
                                    });
                                    let entry = c.close;
                                    let stop =
                                        (bear_pb.pb_extreme + 0.15 * atr).max(entry + 0.25 * atr);
                                    try_update_candidate(
                                        &mut latest_candidate,
                                        i,
                                        c,
                                        if near_ema { "L2·E" } else { "L2" },
                                        false,
                                        entry,
                                        stop,
                                        bear_pb.pb_extreme,
                                        Some(bear_pb.leg_extreme),
                                        None,
                                        false,
                                        false,
                                        if near_ema { 2 } else { 1 },
                                        atr,
                                        sens,
                                        &recent_swing_lows,
                                    );
                                }
                                bear_pb.reset_pullback();
                            }
                        }
                    }
                }

                if c.low < bear_pb.leg_extreme {
                    bear_pb.leg_extreme = c.low;
                    bear_pb.reset_pullback();
                } else if !bear_pb.active && (c.high > prev.high || c.low > prev.low) {
                    bear_pb.active = true;
                    bear_pb.pb_extreme = c.high;
                    bear_pb.count = 0;
                    bear_pb.waiting_new_leg = false;
                    bear_pb.bars = 1;
                }
            } else {
                bear_pb.reset_pullback();
                bear_pb.leg_extreme = 0.0;
            }
        }

        // ------------------------------------------------------------------
        // 3. 突破回调（BO / BP）追踪与检测
        // ------------------------------------------------------------------
        if config.show_bo_bp {
            // 3a. 推进活跃看涨突破 -> 等待回踩测试与恢复确认
            if let Some(mut bo) = active_bull_bo {
                let age = i.saturating_sub(bo.bo_idx);
                let ema_invalid =
                    config.ema_filter && ema_now.is_some_and(|ev| c.close < ev - 0.75 * atr);
                if age > MAX_BO_AGE_BARS || c.close < bo.level - 0.55 * atr || ema_invalid {
                    active_bull_bo = None;
                } else {
                    bo.bo_extreme = bo.bo_extreme.max(c.high);
                    bo.pb_extreme = bo.pb_extreme.min(c.low);
                    let touched_level = c.low <= bo.level + 0.45 * atr;
                    let touched_ema = config.ema_filter
                        && ema_now.is_some_and(|ev| {
                            c.low <= ev + 0.30 * atr && c.low <= bo.bo_extreme - 0.50 * atr
                        });
                    if (touched_level || touched_ema) && c.close >= bo.level - 0.30 * atr {
                        bo.touched = true;
                    }

                    let range = (c.high - c.low).max(1e-12);
                    let resumed = bo.touched
                        && c.close > bo.level
                        && ((c.close > c.open && (c.close - c.low) / range >= 0.50)
                            || (c.high > prev.high && is_bull_signal_quality(c)));
                    if resumed {
                        raw_breakouts.push(BreakoutPullback {
                            kind: BreakoutKind::Bull,
                            level: bo.level,
                            pivot_time: bo.pivot_time,
                            bo_time: bo.bo_time,
                            bo_anchor: bo.bo_anchor,
                            bp_time: Some(c.open_time),
                            bp_anchor: Some(c.low),
                            end_time: c.open_time,
                        });
                        let entry = c.close;
                        let stop =
                            (bo.pb_extreme.min(bo.level) - 0.15 * atr).min(entry - 0.25 * atr);
                        try_update_candidate(
                            &mut latest_candidate,
                            i,
                            c,
                            "BP",
                            true,
                            entry,
                            stop,
                            bo.pb_extreme,
                            Some(bo.bo_extreme),
                            Some(bo.level),
                            false,
                            true,
                            2,
                            atr,
                            sens,
                            &recent_swing_highs,
                        );
                        active_bull_bo = None;
                    } else {
                        active_bull_bo = Some(bo);
                    }
                }
            }

            // 3b. 推进活跃看跌突破 -> 等待回踩测试与恢复确认
            if let Some(mut bo) = active_bear_bo {
                let age = i.saturating_sub(bo.bo_idx);
                let ema_invalid =
                    config.ema_filter && ema_now.is_some_and(|ev| c.close > ev + 0.75 * atr);
                if age > MAX_BO_AGE_BARS || c.close > bo.level + 0.55 * atr || ema_invalid {
                    active_bear_bo = None;
                } else {
                    bo.bo_extreme = bo.bo_extreme.min(c.low);
                    bo.pb_extreme = bo.pb_extreme.max(c.high);
                    let touched_level = c.high >= bo.level - 0.45 * atr;
                    let touched_ema = config.ema_filter
                        && ema_now.is_some_and(|ev| {
                            c.high >= ev - 0.30 * atr && c.high >= bo.bo_extreme + 0.50 * atr
                        });
                    if (touched_level || touched_ema) && c.close <= bo.level + 0.30 * atr {
                        bo.touched = true;
                    }

                    let range = (c.high - c.low).max(1e-12);
                    let resumed = bo.touched
                        && c.close < bo.level
                        && ((c.close < c.open && (c.high - c.close) / range >= 0.50)
                            || (c.low < prev.low && is_bear_signal_quality(c)));
                    if resumed {
                        raw_breakouts.push(BreakoutPullback {
                            kind: BreakoutKind::Bear,
                            level: bo.level,
                            pivot_time: bo.pivot_time,
                            bo_time: bo.bo_time,
                            bo_anchor: bo.bo_anchor,
                            bp_time: Some(c.open_time),
                            bp_anchor: Some(c.high),
                            end_time: c.open_time,
                        });
                        let entry = c.close;
                        let stop =
                            (bo.pb_extreme.max(bo.level) + 0.15 * atr).max(entry + 0.25 * atr);
                        try_update_candidate(
                            &mut latest_candidate,
                            i,
                            c,
                            "BP",
                            false,
                            entry,
                            stop,
                            bo.pb_extreme,
                            Some(bo.bo_extreme),
                            Some(bo.level),
                            false,
                            true,
                            2,
                            atr,
                            sens,
                            &recent_swing_lows,
                        );
                        active_bear_bo = None;
                    } else {
                        active_bear_bo = Some(bo);
                    }
                }
            }

            // 3c. 检测新的看涨强突破 (Bull BO)
            if let Some(sh) = last_swing_high.as_mut() {
                let dist = i.saturating_sub(sh.idx);
                let ema_ok = !config.ema_filter
                    || ema_now
                        .zip(ema_prev4)
                        .is_some_and(|(now, p4)| c.close > now && (now - p4) >= -0.08 * atr);
                if !sh.consumed
                    && (3..=80).contains(&dist)
                    && ema_ok
                    && prev.close <= sh.price + 0.15 * atr
                    && c.close > sh.price + atr * bo_close_mult
                    && is_strong_bull_breakout(c, prev, atr, sens)
                {
                    sh.consumed = true;
                    active_bull_bo = Some(ActiveBreakout {
                        kind: BreakoutKind::Bull,
                        level: sh.price,
                        pivot_time: sh.time,
                        bo_idx: i,
                        bo_time: c.open_time,
                        bo_anchor: c.high,
                        bo_extreme: c.high,
                        pb_extreme: c.low,
                        touched: false,
                    });
                }
            }

            // 3d. 检测新的看跌强突破 (Bear BO)
            if let Some(sl) = last_swing_low.as_mut() {
                let dist = i.saturating_sub(sl.idx);
                let ema_ok = !config.ema_filter
                    || ema_now
                        .zip(ema_prev4)
                        .is_some_and(|(now, p4)| c.close < now && (now - p4) <= 0.08 * atr);
                if !sl.consumed
                    && (3..=80).contains(&dist)
                    && ema_ok
                    && prev.close >= sl.price - 0.15 * atr
                    && c.close < sl.price - atr * bo_close_mult
                    && is_strong_bear_breakout(c, prev, atr, sens)
                {
                    sl.consumed = true;
                    active_bear_bo = Some(ActiveBreakout {
                        kind: BreakoutKind::Bear,
                        level: sl.price,
                        pivot_time: sl.time,
                        bo_idx: i,
                        bo_time: c.open_time,
                        bo_anchor: c.low,
                        bo_extreme: c.low,
                        pb_extreme: c.high,
                        touched: false,
                    });
                }
            }
        }

        // ------------------------------------------------------------------
        // 4. 20 根 K 线均线缺口（20 Gap Bar / 20GB）检测
        // ------------------------------------------------------------------
        if config.show_gap_bar {
            if let Some(ev) = ema_now {
                if let Some((sig, pb_extreme)) = step_gap_bar_side(
                    true,
                    i,
                    c,
                    prev,
                    ev,
                    atr,
                    sens,
                    &mut bull_gap_streak,
                    &mut pending_bull_gb,
                ) {
                    raw_gap_bars.push((i, sig));
                    let entry = c.close;
                    let stop = (pb_extreme - 0.15 * atr).min(entry - 0.25 * atr);
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        "20GB",
                        true,
                        entry,
                        stop,
                        pb_extreme,
                        Some(sig.prior_extreme),
                        None,
                        true,
                        false,
                        2,
                        atr,
                        sens,
                        &recent_swing_highs,
                    );
                }
                if let Some((sig, pb_extreme)) = step_gap_bar_side(
                    false,
                    i,
                    c,
                    prev,
                    ev,
                    atr,
                    sens,
                    &mut bear_gap_streak,
                    &mut pending_bear_gb,
                ) {
                    raw_gap_bars.push((i, sig));
                    let entry = c.close;
                    let stop = (pb_extreme + 0.15 * atr).max(entry + 0.25 * atr);
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        "20GB",
                        false,
                        entry,
                        stop,
                        pb_extreme,
                        Some(sig.prior_extreme),
                        None,
                        true,
                        false,
                        2,
                        atr,
                        sens,
                        &recent_swing_lows,
                    );
                }
            }
        }
    }

    // 保留仍在等待回踩测试中的活跃突破位（淡虚线延伸到最新 K 线）
    if config.show_bo_bp && config.show_active_bo {
        for bo in [active_bull_bo, active_bear_bo].into_iter().flatten() {
            raw_breakouts.push(BreakoutPullback {
                kind: bo.kind,
                level: bo.level,
                pivot_time: bo.pivot_time,
                bo_time: bo.bo_time,
                bo_anchor: bo.bo_anchor,
                bp_time: None,
                bp_anchor: None,
                end_time: last_time,
            });
        }
    }

    // 整理已确认 20GB 的前高/前低回测参考线终点，并附加最新端活跃蓄势/回踩提示
    let mut final_gap_bars: Vec<GapBarSignal> = Vec::new();
    if config.show_gap_bar {
        if raw_gap_bars.len() > MAX_GAP_BAR_SIGNALS {
            let drop_n = raw_gap_bars.len() - MAX_GAP_BAR_SIGNALS;
            raw_gap_bars.drain(..drop_n);
        }
        let last_idx = candles.len() - 1;
        for (sig_idx, mut sig) in raw_gap_bars {
            let limit = (sig_idx + MAX_GAP_LINE_AGE).min(last_idx);
            let mut end_idx = limit;
            for (k, bar) in candles.iter().enumerate().take(limit + 1).skip(sig_idx) {
                let retested = if sig.is_bull {
                    bar.high >= sig.prior_extreme
                } else {
                    bar.low <= sig.prior_extreme
                };
                if retested {
                    end_idx = k;
                    break;
                }
            }
            sig.end_time = candles[end_idx].open_time;
            final_gap_bars.push(sig);
        }

        let last_bar = candles[last_idx];
        for (is_bull, pending, streak) in [
            (true, pending_bull_gb, &bull_gap_streak),
            (false, pending_bear_gb, &bear_gap_streak),
        ] {
            if let Some(p) = pending {
                final_gap_bars.push(GapBarSignal {
                    is_bull,
                    streak_bars: p.streak_bars,
                    extreme_time: p.extreme_time,
                    prior_extreme: p.prior_extreme,
                    signal_time: p.touch_time,
                    anchor_price: p.touch_anchor,
                    end_time: last_time,
                    status: GapBarStatus::Touching,
                });
            } else if streak.streak >= GAP_BAR_MIN_STREAK {
                final_gap_bars.push(GapBarSignal {
                    is_bull,
                    streak_bars: streak.streak,
                    extreme_time: streak.extreme_time,
                    prior_extreme: streak.extreme,
                    signal_time: last_time,
                    anchor_price: if is_bull { last_bar.low } else { last_bar.high },
                    end_time: last_time,
                    status: GapBarStatus::Brewing,
                });
            }
        }
    }

    // 限制最近保留数量，保持画布清爽
    let max_hl = config.max_hl_signals.max(1);
    if raw_counts.len() > max_hl {
        let drop_n = raw_counts.len() - max_hl;
        raw_counts.drain(..drop_n);
    }

    let max_bo = config.max_bo_bp.max(1);
    raw_breakouts.sort_by_key(|b| b.bo_time);
    if raw_breakouts.len() > max_bo {
        let drop_n = raw_breakouts.len() - max_bo;
        raw_breakouts.drain(..drop_n);
    }

    // 评估最新优质信号的动态结构交易计划（自动计算目标位与盈亏比）
    if config.show_trade_plan {
        if let Some(cand) = latest_candidate {
            if let Some((target, rr_ratio, target_reason)) = compute_dynamic_target(&cand) {
                let mut status = TradePlanStatus::Active;
                let mut end_idx = candles.len() - 1;
                for (k, bar) in candles.iter().enumerate().skip(cand.idx + 1) {
                    let hit_stop = if cand.is_long {
                        bar.low <= cand.stop
                    } else {
                        bar.high >= cand.stop
                    };
                    let hit_target = if cand.is_long {
                        bar.high >= target
                    } else {
                        bar.low <= target
                    };
                    if hit_stop {
                        status = TradePlanStatus::Stopped;
                        end_idx = k;
                        break;
                    }
                    if hit_target {
                        status = TradePlanStatus::TargetHit;
                        end_idx = k;
                        break;
                    }
                }
                let last_idx = candles.len() - 1;
                let keep = match status {
                    TradePlanStatus::Active => {
                        last_idx.saturating_sub(cand.idx) <= MAX_ACTIVE_PLAN_AGE
                    }
                    TradePlanStatus::TargetHit | TradePlanStatus::Stopped => {
                        last_idx.saturating_sub(end_idx) <= MAX_CLOSED_PLAN_AGE
                    }
                };
                if keep {
                    analysis.latest_plan = Some(PaTradePlan {
                        label: cand.label,
                        target_reason,
                        is_long: cand.is_long,
                        signal_time: candles[cand.idx].open_time,
                        end_time: candles[end_idx].open_time,
                        entry: cand.entry,
                        stop: cand.stop,
                        target,
                        rr_ratio,
                        quality: cand.quality,
                        status,
                    });
                }
            }
        }
    }

    analysis.bar_counts = raw_counts;
    analysis.breakouts = raw_breakouts;
    analysis.gap_bars = final_gap_bars;
    analysis
}

fn draw_plan_tag(
    painter: &egui::Painter,
    anchor_x: f32,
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
    let right = anchor_x.min(plot_rect.right() - 4.0);
    let left = (right - w).max(plot_rect.left() + 4.0);
    let rect = Rect::from_min_size(Pos2::new(left, y - h * 0.5), Vec2::new(w, h));
    painter.rect_filled(rect, Rounding::same(3.0), bg);
    painter.galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        contrast_fg(bg),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_trade_plan_overlay(
    painter: &egui::Painter,
    plot_rect: Rect,
    transform: &ChartTransform,
    interval_ms: i64,
    plan: &PaTradePlan,
    is_dark: bool,
    palette: &ThemePalette,
) {
    let ext_bars = if plan.status == TradePlanStatus::Active {
        5.0
    } else {
        1.5
    };
    let end_t = plan.end_time as f64 + interval_ms as f64 * ext_bars;
    let start_t = plan.signal_time as f64;
    if end_t < transform.viewport.t_min || start_t > transform.viewport.t_max {
        return;
    }

    let x1 = transform.time_to_x(start_t).max(plot_rect.left());
    let x2 = transform.time_to_x(end_t).min(plot_rect.right());
    if x2 <= x1 + 4.0 {
        return;
    }

    let y_entry = transform.price_to_y(plan.entry);
    let y_stop = transform.price_to_y(plan.stop);
    let y_target = transform.price_to_y(plan.target);

    let (tp_alpha, sl_alpha, line_alpha) = if plan.status == TradePlanStatus::Active {
        let bonus = if plan.quality >= 3 {
            6u8
        } else if plan.quality == 2 {
            2u8
        } else {
            0u8
        };
        if is_dark {
            (24u8 + bonus, 22u8, 200u8 + bonus * 2)
        } else {
            (20u8 + bonus, 18u8, 210u8 + bonus * 2)
        }
    } else if is_dark {
        (13u8, 12u8, 130u8)
    } else {
        (12u8, 11u8, 135u8)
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

    if y_target >= plot_rect.top() && y_target <= plot_rect.bottom() {
        painter.line_segment(
            [Pos2::new(x1, y_target), Pos2::new(x2, y_target)],
            Stroke::new(1.0_f32, tp_col),
        );
    }
    if y_stop >= plot_rect.top() && y_stop <= plot_rect.bottom() {
        painter.line_segment(
            [Pos2::new(x1, y_stop), Pos2::new(x2, y_stop)],
            Stroke::new(1.0_f32, sl_col),
        );
    }
    if y_entry >= plot_rect.top() && y_entry <= plot_rect.bottom() {
        draw_dashed_segment(
            painter,
            Pos2::new(x1, y_entry),
            Pos2::new(x2, y_entry),
            Stroke::new(1.0_f32, entry_col),
            4.0,
            3.0,
        );
    }

    // 价位标签（右对齐贴框内侧，避免在小屏或靠右时被裁剪）
    let dir_txt = if plan.is_long { "做多" } else { "做空" };
    let quality_suffix = if plan.quality >= 3 { " [强]" } else { "" };
    let tp_prefix = if plan.status == TradePlanStatus::TargetHit {
        format!("已止盈 {:.1}R", plan.rr_ratio)
    } else {
        format!("TP {} {:.1}R", plan.target_reason, plan.rr_ratio)
    };
    let sl_prefix = if plan.status == TradePlanStatus::Stopped {
        "已止损"
    } else {
        "SL"
    };

    let tag_x = x2 - 2.0;
    let min_gap = 16.5_f32;
    draw_plan_tag(
        painter,
        tag_x,
        y_entry,
        &format!(
            "{dir_txt} {}{} · {}",
            plan.label,
            quality_suffix,
            format_price(plan.entry)
        ),
        entry_col,
        plot_rect,
    );
    if (y_target - y_entry).abs() >= min_gap {
        draw_plan_tag(
            painter,
            tag_x,
            y_target,
            &format!("{tp_prefix} · {}", format_price(plan.target)),
            tp_col,
            plot_rect,
        );
    }
    if (y_stop - y_entry).abs() >= min_gap {
        draw_plan_tag(
            painter,
            tag_x,
            y_stop,
            &format!("{sl_prefix} · {}", format_price(plan.stop)),
            sl_col,
            plot_rect,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_signal_pill(
    painter: &egui::Painter,
    x: f32,
    anchor_y: f32,
    below: bool,
    stack_slot: usize,
    label: &str,
    base: Color32,
    emphasized: bool,
    is_dark: bool,
    plot_rect: Rect,
) {
    let font = FontId::proportional(if emphasized { 10.0 } else { 9.5 });
    let galley = painter.layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let pad_x = if emphasized { 5.0 } else { 3.5 };
    let pill_w = galley.size().x + pad_x * 2.0;
    let pill_h = if emphasized { 15.0 } else { 13.5 };

    let base_gap = if emphasized { 10.0 } else { 6.0 };
    let stack_offset = stack_slot as f32 * 17.5;
    let cy = if below {
        anchor_y + base_gap + pill_h * 0.5 + stack_offset
    } else {
        anchor_y - base_gap - pill_h * 0.5 - stack_offset
    };

    if cy + pill_h * 0.5 < plot_rect.top() || cy - pill_h * 0.5 > plot_rect.bottom() {
        return;
    }

    let min_cx = plot_rect.left() + pill_w * 0.5 + 3.0;
    let max_cx = plot_rect.right() - pill_w * 0.5 - 3.0;
    let cx = if !emphasized && min_cx <= max_cx {
        x.clamp(min_cx, max_cx)
    } else {
        x
    };
    let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(pill_w, pill_h));

    if emphasized {
        let fill_alpha = if is_dark { 58u8 } else { 38u8 };
        let border_alpha = if is_dark { 205u8 } else { 195u8 };
        let fill = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), fill_alpha);
        let border = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), border_alpha);
        painter.rect_filled(rect, Rounding::same(3.5), fill);
        painter.rect_stroke(rect, Rounding::same(3.5), Stroke::new(1.0_f32, border));

        // 仅在第一层画小三角指向 K 线，避免堆叠时穿透下方胶囊
        if stack_slot == 0 {
            let tri = if below {
                let tip_y = (anchor_y + 3.0).min(rect.top() - 1.0);
                vec![
                    Pos2::new(x, tip_y),
                    Pos2::new(x - 3.2, rect.top()),
                    Pos2::new(x + 3.2, rect.top()),
                ]
            } else {
                let tip_y = (anchor_y - 3.0).max(rect.bottom() + 1.0);
                vec![
                    Pos2::new(x, tip_y),
                    Pos2::new(x - 3.2, rect.bottom()),
                    Pos2::new(x + 3.2, rect.bottom()),
                ]
            };
            painter.add(Shape::convex_polygon(tri, border, Stroke::NONE));
        }

        let text_col = if is_dark {
            Color32::from_rgb(
                base.r().saturating_add(45),
                base.g().saturating_add(45),
                base.b().saturating_add(45),
            )
        } else {
            Color32::from_rgb(
                (base.r() as u16 * 75 / 100) as u8,
                (base.g() as u16 * 75 / 100) as u8,
                (base.b() as u16 * 75 / 100) as u8,
            )
        };
        painter.galley(
            Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            text_col,
        );
    } else {
        // 次要信号（H1/L1、BO）轻量淡化呈现，不喧宾夺主
        let text_alpha = if is_dark { 175u8 } else { 185u8 };
        let text_col = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), text_alpha);
        painter.galley(
            Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            text_col,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_price_action(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    config: &PriceActionConfig,
    cache: &mut PriceActionCache,
    palette: &ThemePalette,
) {
    if !config.enabled || candles.len() < 10 {
        return;
    }

    let analysis = cache.get_or_compute(candles, config);
    if analysis.bar_counts.is_empty()
        && analysis.breakouts.is_empty()
        && analysis.gap_bars.is_empty()
        && analysis.latest_plan.is_none()
    {
        return;
    }

    let t_min = transform.viewport.t_min;
    let t_max = transform.viewport.t_max;
    let p_min = transform.viewport.p_min;
    let p_max = transform.viewport.p_max;
    let is_dark = palette.plot_bg.r() < 128;

    // 0. 绘制最新主信号的参考入场 / 止损 / 目标区带（置于信号标签之下）
    if config.show_trade_plan {
        if let Some(plan) = &analysis.latest_plan {
            draw_trade_plan_overlay(
                painter,
                plot_rect,
                transform,
                interval_ms,
                plan,
                is_dark,
                palette,
            );
        }
    }

    let candle_px = (transform.time_to_x(interval_ms as f64) - transform.time_to_x(0.0)).abs();
    let hide_minor_labels = candle_px < 2.8;

    // 同一根 K 线同侧（上方/下方）多信号自动垂直错位，避免重叠
    let mut occupied: HashMap<(i64, bool), usize> = HashMap::new();
    let mut next_slot = |ts: i64, below: bool| -> usize {
        let entry = occupied.entry((ts, below)).or_insert(0);
        let slot = *entry;
        *entry += 1;
        slot
    };

    // 1. 绘制 20 根均线缺口 (20GB)：优先占位，与 H2/BP 同根重合时贴近 K 线显示
    if config.show_gap_bar {
        for sig in &analysis.gap_bars {
            let base = if sig.is_bull {
                palette.bull
            } else {
                palette.bear
            };
            let below = sig.is_bull;

            // 前高 / 前低重新测试参考线（仅对已确认或正在回踩 EMA20 的 20GB 绘制）
            if sig.status != GapBarStatus::Brewing {
                let end_t = sig.end_time as f64 + interval_ms as f64 * 1.5;
                if end_t >= t_min
                    && (sig.extreme_time as f64) <= t_max
                    && sig.prior_extreme >= p_min
                    && sig.prior_extreme <= p_max
                {
                    let x1 = transform
                        .time_to_x(sig.extreme_time as f64)
                        .max(plot_rect.left());
                    let x2 = transform.time_to_x(end_t).min(plot_rect.right());
                    let y = transform.price_to_y(sig.prior_extreme);
                    if x2 > x1 + 2.0 && y >= plot_rect.top() && y <= plot_rect.bottom() {
                        let line_alpha = if sig.status == GapBarStatus::Touching {
                            if is_dark {
                                150u8
                            } else {
                                160u8
                            }
                        } else if is_dark {
                            110u8
                        } else {
                            120u8
                        };
                        let line_col = Color32::from_rgba_unmultiplied(
                            base.r(),
                            base.g(),
                            base.b(),
                            line_alpha,
                        );
                        draw_dashed_segment(
                            painter,
                            Pos2::new(x1, y),
                            Pos2::new(x2, y),
                            Stroke::new(1.0_f32, line_col),
                            2.5,
                            3.0,
                        );

                        let px = transform.time_to_x(sig.extreme_time as f64);
                        if px >= plot_rect.left() && px <= plot_rect.right() {
                            painter.circle_filled(Pos2::new(px, y), 2.3, line_col);
                        }

                        if !hide_minor_labels && x2 - x1 >= 26.0 {
                            let tag = if sig.is_bull { "前高" } else { "前低" };
                            let galley = painter.layout_no_wrap(
                                tag.to_string(),
                                FontId::proportional(9.5),
                                line_col,
                            );
                            let ty = if sig.is_bull {
                                (y - galley.size().y - 1.5).max(plot_rect.top() + 2.0)
                            } else {
                                (y + 1.5).min(plot_rect.bottom() - galley.size().y - 2.0)
                            };
                            let tx = (x1 + 5.0).min(plot_rect.right() - galley.size().x - 3.0);
                            if tx >= plot_rect.left() + 2.0 {
                                painter.galley(Pos2::new(tx, ty), galley, line_col);
                            }
                        }
                    }
                }
            }

            if (sig.signal_time as f64) < t_min || (sig.signal_time as f64) > t_max {
                continue;
            }
            let x = transform.time_to_x(sig.signal_time as f64);
            let y = transform.price_to_y(sig.anchor_price);
            match sig.status {
                GapBarStatus::Confirmed => {
                    let slot = next_slot(sig.signal_time, below);
                    let label = if candle_px >= 5.0 {
                        format!("20GB·{}", sig.streak_bars)
                    } else {
                        "20GB".to_string()
                    };
                    draw_signal_pill(
                        painter, x, y, below, slot, &label, base, true, is_dark, plot_rect,
                    );
                }
                GapBarStatus::Touching if !hide_minor_labels => {
                    let slot = next_slot(sig.signal_time, below);
                    draw_signal_pill(
                        painter,
                        x,
                        y,
                        below,
                        slot,
                        "20GB回踩",
                        palette.warning,
                        false,
                        is_dark,
                        plot_rect,
                    );
                }
                GapBarStatus::Brewing if !hide_minor_labels => {
                    let slot = next_slot(sig.signal_time, below);
                    let label = format!("20GB蓄势·{}", sig.streak_bars);
                    draw_signal_pill(
                        painter, x, y, below, slot, &label, base, false, is_dark, plot_rect,
                    );
                }
                _ => {}
            }
        }
    }

    // 2. 绘制突破回调 (BO / BP)
    if config.show_bo_bp {
        for bo in &analysis.breakouts {
            let is_active = bo.bp_time.is_none();
            let end_t = if is_active {
                bo.end_time as f64 + interval_ms as f64 * 1.5
            } else {
                bo.end_time as f64 + interval_ms as f64 * 2.0
            };
            if end_t < t_min || (bo.pivot_time as f64) > t_max {
                continue;
            }

            let base = match bo.kind {
                BreakoutKind::Bull => palette.bull,
                BreakoutKind::Bear => palette.bear,
            };

            // 突破参考水平虚线
            if bo.level >= p_min && bo.level <= p_max {
                let x1 = transform
                    .time_to_x(bo.pivot_time as f64)
                    .max(plot_rect.left());
                let x2 = transform.time_to_x(end_t).min(plot_rect.right());
                let y = transform.price_to_y(bo.level);
                if x2 > x1 + 2.0 && y >= plot_rect.top() && y <= plot_rect.bottom() {
                    let line_alpha = if is_active {
                        if is_dark {
                            155u8
                        } else {
                            165u8
                        }
                    } else if is_dark {
                        115u8
                    } else {
                        125u8
                    };
                    let line_col =
                        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), line_alpha);
                    draw_dashed_segment(
                        painter,
                        Pos2::new(x1, y),
                        Pos2::new(x2, y),
                        Stroke::new(1.0_f32, line_col),
                        4.0,
                        3.0,
                    );

                    // 左侧参考波段高低点微圆点
                    let px = transform.time_to_x(bo.pivot_time as f64);
                    if px >= plot_rect.left() && px <= plot_rect.right() {
                        painter.circle_filled(Pos2::new(px, y), 2.3, line_col);
                    }
                }
            }

            // 突破 K 线轻量 BO 标签
            if !hide_minor_labels && (bo.bo_time as f64) >= t_min && (bo.bo_time as f64) <= t_max {
                let x = transform.time_to_x(bo.bo_time as f64);
                let y = transform.price_to_y(bo.bo_anchor);
                let below = bo.kind == BreakoutKind::Bear;
                let slot = next_slot(bo.bo_time, below);
                draw_signal_pill(
                    painter, x, y, below, slot, "BO", base, false, is_dark, plot_rect,
                );
            }

            // 回踩确认突出 BP 胶囊
            if let (Some(bp_t), Some(bp_p)) = (bo.bp_time, bo.bp_anchor) {
                if (bp_t as f64) >= t_min && (bp_t as f64) <= t_max {
                    let x = transform.time_to_x(bp_t as f64);
                    let y = transform.price_to_y(bp_p);
                    let below = bo.kind == BreakoutKind::Bull;
                    let slot = next_slot(bp_t, below);
                    draw_signal_pill(
                        painter, x, y, below, slot, "BP", base, true, is_dark, plot_rect,
                    );
                }
            }
        }
    }

    // 3. 绘制 H1 / H2 & L1 / L2
    for sig in &analysis.bar_counts {
        if hide_minor_labels && !sig.kind.is_major() {
            continue;
        }
        if (sig.open_time as f64) < t_min || (sig.open_time as f64) > t_max {
            continue;
        }
        let x = transform.time_to_x(sig.open_time as f64);
        let y = transform.price_to_y(sig.anchor_price);
        let below = sig.kind.is_bull();
        let base = if below { palette.bull } else { palette.bear };
        let slot = next_slot(sig.open_time, below);
        let label = if sig.kind.is_major() && sig.near_ema {
            match sig.kind {
                BarCountKind::H2 => "H2·E",
                BarCountKind::L2 => "L2·E",
                _ => sig.kind.label(),
            }
        } else {
            sig.kind.label()
        };
        draw_signal_pill(
            painter,
            x,
            y,
            below,
            slot,
            label,
            base,
            sig.kind.is_major(),
            is_dark,
            plot_rect,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(i: i64, open: f64, high: f64, low: f64, close: f64) -> Candle {
        Candle {
            open_time: i * 300_000,
            open,
            high,
            low,
            close,
            volume: 100.0,
            close_time: (i + 1) * 300_000 - 1,
        }
    }

    #[test]
    fn test_detect_bull_h1_and_h2_with_ema20_trend() {
        // 前 26 根稳步上涨，建立 EMA20 多头趋势
        let mut candles: Vec<Candle> = (0..26)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.2;
                c(i, base, base + 1.4, base - 0.3, base + 1.1)
            })
            .collect();

        // 顶部 131.4 后进入双腿回调（回踩靠近 EMA20）
        // 26: 第一腿回调
        candles.push(c(26, 131.0, 131.1, 129.4, 129.6));
        // 27: 继续下探
        candles.push(c(27, 129.6, 129.8, 128.5, 128.8));
        // 28: 向上突破前一根高点 129.8 -> 触发 H1
        candles.push(c(28, 128.8, 130.3, 128.7, 130.1));
        // 29: 第二腿回调（新低低于 28 低点）
        candles.push(c(29, 130.1, 130.2, 128.2, 128.6));
        // 30: 再次向上突破前一根高点 130.2 -> 触发 H2
        candles.push(c(30, 128.6, 130.9, 128.5, 130.7));

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_h1_l1: true,
            show_h2_l2: true,
            show_bo_bp: false,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert!(
            out.bar_counts
                .iter()
                .any(|s| s.kind == BarCountKind::H1 && s.open_time == candles[28].open_time),
            "expected H1 at bar 28, got {:?}",
            out.bar_counts
        );
        assert!(
            out.bar_counts
                .iter()
                .any(|s| s.kind == BarCountKind::H2 && s.open_time == candles[30].open_time),
            "expected H2 at bar 30, got {:?}",
            out.bar_counts
        );
        // 多头趋势中开启 EMA20 过滤不应出现 L1/L2
        assert!(out.bar_counts.iter().all(|s| s.kind.is_bull()));
    }

    #[test]
    fn test_detect_bear_l1_and_l2_with_ema20_trend() {
        // 前 26 根稳步下跌，建立 EMA20 空头趋势
        let mut candles: Vec<Candle> = (0..26)
            .map(|i| {
                let base = 200.0 - i as f64 * 1.2;
                c(i, base, base + 0.3, base - 1.4, base - 1.1)
            })
            .collect();

        // 26-27: 第一腿反弹
        candles.push(c(26, 169.0, 170.6, 168.9, 170.3));
        candles.push(c(27, 170.3, 171.6, 170.1, 171.2));
        // 28: 向下跌破前一根低点 170.1 -> 触发 L1
        candles.push(c(28, 171.2, 171.3, 169.6, 169.9));
        // 29: 第二腿反弹
        candles.push(c(29, 169.9, 171.7, 169.8, 171.3));
        // 30: 再次跌破前一根低点 169.8 -> 触发 L2
        candles.push(c(30, 171.3, 171.4, 169.1, 169.3));

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_h1_l1: true,
            show_h2_l2: true,
            show_bo_bp: false,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert!(
            out.bar_counts
                .iter()
                .any(|s| s.kind == BarCountKind::L1 && s.open_time == candles[28].open_time),
            "expected L1 at bar 28, got {:?}",
            out.bar_counts
        );
        assert!(
            out.bar_counts
                .iter()
                .any(|s| s.kind == BarCountKind::L2 && s.open_time == candles[30].open_time),
            "expected L2 at bar 30, got {:?}",
            out.bar_counts
        );
        assert!(out.bar_counts.iter().all(|s| !s.kind.is_bull()));
    }

    #[test]
    fn test_detect_bull_breakout_and_pullback_confirmation() {
        // 先建立温和偏多结构
        let mut candles: Vec<Candle> = (0..22)
            .map(|i| {
                let base = 100.0 + i as f64 * 0.4;
                c(i, base, base + 0.8, base - 0.5, base + 0.3)
            })
            .collect();

        // 构造清晰的 Swing High @ idx 22 (high = 113.0)
        candles.push(c(22, 109.0, 113.0, 108.8, 112.2));
        // 23-26: 回调盘整（右侧 >= 2 根低于 113.0，使 idx 22 成为确认的 Swing High）
        candles.push(c(23, 112.2, 112.4, 110.8, 111.1));
        candles.push(c(24, 111.1, 111.6, 110.3, 110.9));
        candles.push(c(25, 110.9, 111.8, 110.6, 111.5));
        candles.push(c(26, 111.5, 112.3, 111.2, 112.1));
        // 27: 强势大阳线有效突破 113.0 -> 触发 Bull BO
        candles.push(c(27, 112.1, 115.6, 112.0, 115.3));
        // 28: 温和回踩测试突破位 113.0（low = 113.2，守住突破位）
        candles.push(c(28, 115.3, 115.4, 113.2, 113.6));
        // 29: 顺势恢复阳线 -> 确认 BP
        candles.push(c(29, 113.6, 116.2, 113.5, 115.9));

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: true,
            show_active_bo: true,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert_eq!(out.breakouts.len(), 1, "got {:?}", out.breakouts);
        let bo = out.breakouts[0];
        assert_eq!(bo.kind, BreakoutKind::Bull);
        assert!((bo.level - 113.0).abs() < 1e-9);
        assert_eq!(bo.bo_time, candles[27].open_time);
        assert_eq!(bo.bp_time, Some(candles[29].open_time));
    }

    #[test]
    fn test_failed_breakout_is_discarded() {
        let mut candles: Vec<Candle> = (0..22)
            .map(|i| {
                let base = 100.0 + i as f64 * 0.4;
                c(i, base, base + 0.8, base - 0.5, base + 0.3)
            })
            .collect();

        candles.push(c(22, 109.0, 113.0, 108.8, 112.2));
        candles.push(c(23, 112.2, 112.4, 110.8, 111.1));
        candles.push(c(24, 111.1, 111.6, 110.3, 110.9));
        candles.push(c(25, 110.9, 111.8, 110.6, 111.5));
        candles.push(c(26, 111.5, 112.3, 111.2, 112.1));
        // 27: 突破 113.0
        candles.push(c(27, 112.1, 115.4, 112.0, 115.1));
        // 28: 立刻大阴线深跌破突破位 113.0 -> 假突破失效
        candles.push(c(28, 115.1, 115.2, 110.0, 110.2));

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_bo_bp: true,
            show_active_bo: true,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert!(out.breakouts.is_empty(), "failed BO should be discarded");
    }

    #[test]
    fn test_cache_reuses_result_for_identical_input() {
        let candles: Vec<Candle> = (0..30)
            .map(|i| {
                let base = 100.0 + i as f64;
                c(i, base, base + 1.2, base - 0.4, base + 0.9)
            })
            .collect();
        let cfg = PriceActionConfig {
            enabled: true,
            ..Default::default()
        };
        let mut cache = PriceActionCache::default();
        let first_len = cache.get_or_compute(&candles, &cfg).bar_counts.len();
        let second_len = cache.get_or_compute(&candles, &cfg).bar_counts.len();
        assert_eq!(first_len, second_len);
    }

    #[test]
    fn test_latest_trade_plan_generated_for_h2_and_tracks_target_hit() {
        let mut candles: Vec<Candle> = (0..26)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.2;
                c(i, base, base + 1.4, base - 0.3, base + 1.1)
            })
            .collect();
        candles.push(c(26, 131.0, 131.1, 129.4, 129.6));
        candles.push(c(27, 129.6, 129.8, 128.5, 128.8));
        candles.push(c(28, 128.8, 130.3, 128.7, 130.1));
        candles.push(c(29, 130.1, 130.2, 128.2, 128.6));
        candles.push(c(30, 128.6, 130.9, 128.5, 130.7)); // H2 @ close=130.7

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_trade_plan: true,
            show_bo_bp: false,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        let plan = out.latest_plan.expect("expected active trade plan for H2");
        assert!(plan.is_long);
        assert_eq!(plan.status, TradePlanStatus::Active);
        assert!((plan.entry - 130.7).abs() < 1e-9);
        assert!(plan.stop < 128.2);
        let risk = plan.entry - plan.stop;
        let expected_rr = (plan.target - plan.entry) / risk;
        assert!((plan.rr_ratio - expected_rr).abs() < 1e-9);
        assert!(
            (MIN_DYNAMIC_RR..=MAX_DYNAMIC_RR).contains(&plan.rr_ratio),
            "expected dynamic R:R in [{MIN_DYNAMIC_RR}, {MAX_DYNAMIC_RR}], got {}",
            plan.rr_ratio
        );
        assert_eq!(plan.target_reason, "等距");

        // 追加一根直接突破目标价的阳线 -> 状态应变为 TargetHit
        candles.push(c(31, 130.7, plan.target + 1.0, 130.5, plan.target + 0.5));
        let out_hit = detect_price_action(&candles, &cfg);
        let hit_plan = out_hit.latest_plan.expect("expected closed trade plan");
        assert_eq!(hit_plan.status, TradePlanStatus::TargetHit);
        assert_eq!(hit_plan.end_time, candles[31].open_time);
    }

    #[test]
    fn test_dynamic_rr_rejects_weak_signal_and_targets_prior_extreme_for_20gb() {
        // 1. 构造强趋势 20GB 多头回踩确认：目标应自动锚定前高且动态盈亏比 > 1.5R
        let mut candles: Vec<Candle> = (0..42)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                c(i, base, base + 1.6, base - 0.2, base + 1.3)
            })
            .collect();
        let prior_high = candles[41].high;
        let ema_prev = *compute_ema(&candles, EMA_PERIOD).last().unwrap();
        candles.push(c(
            42,
            prior_high - 1.0,
            prior_high - 0.8,
            ema_prev - 0.2,
            ema_prev + 0.4,
        ));
        let ev42 = *compute_ema(&candles, EMA_PERIOD).last().unwrap();
        candles.push(c(43, ev42 + 0.4, ev42 + 4.0, ev42 + 0.1, ev42 + 3.8));

        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: true,
            show_trade_plan: true,
            ..Default::default()
        };
        let out = detect_price_action(&candles, &cfg);
        let plan = out.latest_plan.expect("expected dynamic 20GB plan");
        assert_eq!(plan.target_reason, "前高");
        assert!((plan.target - prior_high).abs() < 1e-9);
        assert!(
            plan.rr_ratio >= 1.5 && plan.rr_ratio <= MAX_DYNAMIC_RR,
            "got dynamic rr {}",
            plan.rr_ratio
        );
        assert!(plan.quality >= 2);

        // 2. 超大异常信号 K 线应被推荐计划过滤，避免追高承担过大风险
        let giant = c(1, 100.5, 112.0, 100.0, 111.5);
        assert!(!is_plan_signal_bar_ok(
            giant,
            true,
            1.5,
            PaSensitivity::Standard
        ));
    }

    #[test]
    fn test_dynamic_rr_caps_extreme_targets_and_rejects_low_rr() {
        let mut latest = None;
        let good_bar = c(10, 100.0, 102.0, 99.8, 101.8);
        // 极远前高 -> 自动封顶 MAX_DYNAMIC_RR
        try_update_candidate(
            &mut latest,
            10,
            good_bar,
            "20GB",
            true,
            101.8,
            99.5,
            99.8,
            Some(130.0),
            None,
            true,
            false,
            2,
            2.0,
            PaSensitivity::Standard,
            &[],
        );
        let (_, rr, reason) = compute_dynamic_target(&latest.unwrap()).expect("should cap target");
        assert!((rr - MAX_DYNAMIC_RR).abs() < 1e-9);
        assert_eq!(reason, "前高");

        // 无足够盈亏比空间（前高贴近且等距仍不足 1.2R）-> 过滤不推荐
        let cand_low = PlanCandidate {
            idx: 10,
            label: "H2",
            is_long: true,
            entry: 101.8,
            stop: 99.0,
            pb_extreme: 100.0,
            ref_extreme: Some(102.2),
            bo_level: None,
            is_gap_bar: false,
            is_breakout_pb: false,
            quality: 1,
            opposing_swings: [0.0; 4],
            opposing_len: 0,
        };
        assert!(compute_dynamic_target(&cand_low).is_none());
    }

    #[test]
    fn test_detect_bull_20_gap_bar_multi_bar_pullback_and_retest() {
        // 0..42 持续稳步上涨：从 idx=19 (首个 EMA20) 到 idx=41 共 23 根严格位于 EMA20 上方
        let mut candles: Vec<Candle> = (0..42)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                c(i, base, base + 1.6, base - 0.2, base + 1.3)
            })
            .collect();
        let prior_high = candles[41].high;
        let ema_prev = *compute_ema(&candles, EMA_PERIOD).last().unwrap();

        // idx 42: 温和回踩，首次触碰 EMA20（未收强阳，进入待确认观察）
        candles.push(c(
            42,
            prior_high - 1.0,
            prior_high - 0.8,
            ema_prev - 0.2,
            ema_prev + 0.4,
        ));
        // idx 43: 强阳线在 EMA20 上方恢复 -> 确认 20GB 多头信号
        let ev42 = *compute_ema(&candles, EMA_PERIOD).last().unwrap();
        candles.push(c(43, ev42 + 0.4, ev42 + 4.0, ev42 + 0.1, ev42 + 3.8));

        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: true,
            show_trade_plan: true,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert_eq!(out.gap_bars.len(), 1, "got {:?}", out.gap_bars);
        let sig = out.gap_bars[0];
        assert!(sig.is_bull);
        assert_eq!(sig.status, GapBarStatus::Confirmed);
        assert_eq!(sig.streak_bars, 23);
        assert_eq!(sig.signal_time, candles[43].open_time);
        assert!((sig.prior_extreme - prior_high).abs() < 1e-9);

        let plan = out.latest_plan.expect("expected 20GB trade plan");
        assert!(plan.is_long);
        assert_eq!(plan.label, "20GB");
        assert!(plan.stop < candles[42].low);

        // idx 44: 顺势冲高重新测试前高 -> 前高参考线终点锁定在该根 K 线
        candles.push(c(
            44,
            ev42 + 3.8,
            prior_high + 1.0,
            ev42 + 3.5,
            prior_high + 0.5,
        ));
        let out_retest = detect_price_action(&candles, &cfg);
        assert_eq!(out_retest.gap_bars[0].end_time, candles[44].open_time);
    }

    #[test]
    fn test_detect_bear_20_gap_bar_single_bar_rejection() {
        // 0..41 持续稳步下跌：idx=19..=40 共 22 根严格位于 EMA20 下方
        let mut candles: Vec<Candle> = (0..41)
            .map(|i| {
                let base = 300.0 - i as f64 * 1.5;
                c(i, base, base + 0.2, base - 1.6, base - 1.3)
            })
            .collect();
        let prior_low = candles[40].low;
        let ema_prev = *compute_ema(&candles, EMA_PERIOD).last().unwrap();

        // idx 41: 单根反弹向上触碰 EMA20 后大幅回落收阴 -> 当根即确认空头 20GB
        candles.push(c(
            41,
            ema_prev - 1.0,
            ema_prev + 0.3,
            ema_prev - 4.2,
            ema_prev - 3.9,
        ));

        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: true,
            show_trade_plan: true,
            ..Default::default()
        };

        let out = detect_price_action(&candles, &cfg);
        assert_eq!(out.gap_bars.len(), 1, "got {:?}", out.gap_bars);
        let sig = out.gap_bars[0];
        assert!(!sig.is_bull);
        assert_eq!(sig.status, GapBarStatus::Confirmed);
        assert_eq!(sig.streak_bars, 22);
        assert_eq!(sig.signal_time, candles[41].open_time);
        assert!((sig.prior_extreme - prior_low).abs() < 1e-9);

        let plan = out.latest_plan.expect("expected bear 20GB trade plan");
        assert!(!plan.is_long);
        assert_eq!(plan.label, "20GB");
    }

    #[test]
    fn test_20_gap_bar_requires_20_bars_and_discards_deep_breakdown() {
        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: true,
            ..Default::default()
        };

        // 情况 A：仅 19 根连续脱离 EMA20 (idx 19..=37)，不足 20 根不应触发
        let mut short_run: Vec<Candle> = (0..38)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                c(i, base, base + 1.6, base - 0.2, base + 1.3)
            })
            .collect();
        let ev_short = *compute_ema(&short_run, EMA_PERIOD).last().unwrap();
        short_run.push(c(
            38,
            ev_short + 1.0,
            ev_short + 3.8,
            ev_short - 0.2,
            ev_short + 3.5,
        ));
        assert!(
            detect_price_action(&short_run, &cfg).gap_bars.is_empty(),
            "19 gap bars must not trigger 20GB"
        );

        // 情况 B：满 22 根后直接大阴线深穿 EMA20 -> 属于趋势破坏，应放弃信号
        let mut breakdown: Vec<Candle> = (0..41)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                c(i, base, base + 1.6, base - 0.2, base + 1.3)
            })
            .collect();
        let ev_bd = *compute_ema(&breakdown, EMA_PERIOD).last().unwrap();
        breakdown.push(c(41, ev_bd + 1.0, ev_bd + 1.2, ev_bd - 8.0, ev_bd - 7.5));
        breakdown.push(c(42, ev_bd - 7.5, ev_bd + 1.5, ev_bd - 7.8, ev_bd + 1.2));
        assert!(
            detect_price_action(&breakdown, &cfg).gap_bars.is_empty(),
            "deep breakdown through EMA20 should invalidate 20GB"
        );
    }

    #[test]
    fn test_20_gap_bar_live_brewing_and_touching_states() {
        let mut candles: Vec<Candle> = (0..41)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                c(i, base, base + 1.6, base - 0.2, base + 1.3)
            })
            .collect();
        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: true,
            show_trade_plan: true,
            ..Default::default()
        };

        // 仍在 EMA20 上方连续运行 22 根 -> 显示 Brewing 蓄势提示，且不生成交易计划
        let out_brew = detect_price_action(&candles, &cfg);
        assert_eq!(out_brew.gap_bars.len(), 1);
        assert_eq!(out_brew.gap_bars[0].status, GapBarStatus::Brewing);
        assert_eq!(out_brew.gap_bars[0].streak_bars, 22);
        assert!(out_brew.latest_plan.is_none());

        // 追加一根首次触碰 EMA20 的阴线（尚未确认反弹）-> 转为 Touching 待确认提示
        let ev = *compute_ema(&candles, EMA_PERIOD).last().unwrap();
        candles.push(c(41, ev + 3.0, ev + 3.2, ev - 0.1, ev + 0.1));
        let out_touch = detect_price_action(&candles, &cfg);
        assert_eq!(out_touch.gap_bars.len(), 1);
        assert_eq!(out_touch.gap_bars[0].status, GapBarStatus::Touching);
        assert!(out_touch.latest_plan.is_none());
    }
}
