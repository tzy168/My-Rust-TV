use crate::chart::ema::compute_ema;
use crate::chart::render::draw_dashed_segment;
use crate::chart::trade_plan::{
    draw_signal_trade_plan, SignalPlanKey, SignalPlanSource, SignalReason, SignalTradePlan,
    TradePlanStatus,
};
use crate::model::{format_price, Candle};
use crate::theme::ThemePalette;
use crate::transform::ChartTransform;
use egui::{Color32, FontId, Pos2, Rect, Rounding, Shape, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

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
const MIN_REVERSAL_RR: f64 = 1.8;
const MAX_DYNAMIC_RR: f64 = 4.0;
const MAX_RECENT_SWINGS: usize = 16;
const MAX_REVERSAL_SIGNALS: usize = 10;

/// 图表上已绘制的单个信号胶囊命中项（用于点击任意信号点查看原因）
#[derive(Debug, Clone)]
pub struct ChartSignalHit {
    pub rect: Rect,
    pub is_long: bool,
    pub badge: &'static str,
    pub signal_time: i64,
    pub reason: Arc<SignalReason>,
}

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
    pub show_reversals: bool,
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
            show_reversals: true,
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
    H3,
    L1,
    L2,
    L3,
}

impl BarCountKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::H1 => "H1",
            Self::H2 => "H2",
            Self::H3 => "H3",
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
        }
    }

    pub fn is_bull(self) -> bool {
        matches!(self, Self::H1 | Self::H2 | Self::H3)
    }

    pub fn is_major(self) -> bool {
        matches!(self, Self::H2 | Self::H3 | Self::L2 | Self::L3)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BarCountSignal {
    pub kind: BarCountKind,
    pub open_time: i64,
    pub anchor_price: f64,
    pub near_ema: bool,
    pub double_flag: bool,
    pub reason: Arc<SignalReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakoutKind {
    Bull,
    Bear,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BreakoutPullback {
    pub kind: BreakoutKind,
    pub level: f64,
    pub pivot_time: i64,
    pub bo_time: i64,
    pub bo_anchor: f64,
    pub bp_time: Option<i64>,
    pub bp_anchor: Option<f64>,
    pub end_time: i64,
    pub bo_reason: Arc<SignalReason>,
    pub bp_reason: Option<Arc<SignalReason>>,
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

#[derive(Debug, Clone, PartialEq)]
pub struct GapBarSignal {
    pub is_bull: bool,
    pub streak_bars: usize,
    pub extreme_time: i64,
    pub prior_extreme: f64,
    pub signal_time: i64,
    pub anchor_price: f64,
    pub end_time: i64,
    pub status: GapBarStatus,
    pub reason: Arc<SignalReason>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReversalKind {
    /// 主要趋势反转（破线/过均线后测试极值形成更高低点 HL MTR 或更低高点 LH MTR）
    Mtr,
    /// 双底 / 双顶反转（二次测试同一水平极值遭拒绝）
    DoubleExtreme,
    /// 楔形三推反转（Wedge Top / Bottom，三推耗尽后预期两段式十根调整 TBTL）
    Wedge,
    /// 假突破反转（80% 区间惯性原则：突破前极值无跟随迅速收回）
    FailedBreakout,
}

impl ReversalKind {
    pub fn label(self, is_long: bool) -> &'static str {
        match (self, is_long) {
            (Self::Mtr, _) => "MTR",
            (Self::DoubleExtreme, true) => "DB",
            (Self::DoubleExtreme, false) => "DT",
            (Self::Wedge, _) => "W3",
            (Self::FailedBreakout, _) => "FBO",
        }
    }

    pub fn plan_label(self, is_long: bool) -> &'static str {
        self.label(is_long)
    }

    pub fn glossary_id(self) -> &'static str {
        match self {
            Self::Mtr => "mtr",
            Self::DoubleExtreme => "dt_db",
            Self::Wedge => "wedge",
            Self::FailedBreakout => "failed_breakout",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReversalSignal {
    pub kind: ReversalKind,
    pub is_long: bool,
    pub open_time: i64,
    pub anchor_price: f64,
    pub ref_level: f64,
    pub reason: Arc<SignalReason>,
}

pub type PaTradePlan = SignalTradePlan;

fn pa_strategy_badge(label: &'static str) -> &'static str {
    match label {
        "20GB" => "PA · 20GB",
        "20GB+H2" => "PA · 20GB+H2",
        "20GB+L2" => "PA · 20GB+L2",
        "20GB+BP" => "PA · 20GB+BP",
        "20GB+共振" => "PA · 共振",
        "H2·E" => "PA · H2·E",
        "H2" => "PA · H2",
        "H3" => "PA · H3楔旗",
        "L2·E" => "PA · L2·E",
        "L2" => "PA · L2",
        "L3" => "PA · L3楔旗",
        "BP" => "PA · BP",
        "H2+BP" => "PA · H2+BP",
        "L2+BP" => "PA · L2+BP",
        "MTR" => "PA · MTR",
        "DB" => "PA · 双底",
        "DT" => "PA · 双顶",
        "W3" => "PA · 楔形",
        "FBO" => "PA · 假突破",
        _ => "PA",
    }
}

#[derive(Debug, Default, Clone)]
pub struct PriceActionAnalysis {
    pub bar_counts: Vec<BarCountSignal>,
    pub breakouts: Vec<BreakoutPullback>,
    pub gap_bars: Vec<GapBarSignal>,
    pub reversals: Vec<ReversalSignal>,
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
            self.analysis.reversals.clear();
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarketCycle {
    TightChannel,
    BroadChannel,
    TradingRange,
    Barbwire,
}

#[derive(Debug, Clone, Copy)]
struct MarketContext {
    bias: TrendBias,
    cycle: MarketCycle,
    is_climax: bool,
    ema_dist_atr: f64,
}

impl MarketContext {
    fn summary(self, is_long: bool) -> String {
        let dir_txt = match self.bias {
            TrendBias::Bull => "多头主导（AIL，价格运行于 EMA20 上方）",
            TrendBias::Bear => "空头主导（AIS，价格受压于 EMA20 下方）",
            TrendBias::Neutral => "多空均衡（价格围绕 EMA20 反复穿越）",
        };
        let cycle_txt = match self.cycle {
            MarketCycle::TightChannel => "紧密通道 / 强趋势（回撤浅、顺势惯性强）",
            MarketCycle::BroadChannel => "宽幅通道（顺势仍占优、适合两段回调或边界反转）",
            MarketCycle::TradingRange => "交易区间（适用 80% 突破失败与 BLSHS 边界法则）",
            MarketCycle::Barbwire => "铁丝网窄幅纠结区（重叠密集，宜谨慎追突破单）",
        };
        let climax_note = if self.is_climax {
            "；近期远离均线出现高潮放量，需防范动能短期透支"
        } else if (is_long && self.ema_dist_atr > 2.0) || (!is_long && self.ema_dist_atr < -2.0) {
            "；价格相对 EMA20 乖离偏大，注意控制追单风险"
        } else {
            ""
        };
        format!("{dir_txt}；当前阶段：{cycle_txt}{climax_note}。")
    }
}

fn describe_signal_bar(c: Candle, is_long: bool, atr: f64) -> String {
    let range = (c.high - c.low).max(1e-12);
    let body = (c.close - c.open).abs();
    let body_pct = ((body / range) * 100.0).round() as u32;
    let same_dir = if is_long {
        c.close > c.open
    } else {
        c.close < c.open
    };
    let close_pos = if is_long {
        ((c.close - c.low) / range * 100.0).round() as u32
    } else {
        ((c.high - c.close) / range * 100.0).round() as u32
    };
    let tail_pct = if is_long {
        ((c.open.min(c.close) - c.low) / range * 100.0).round() as u32
    } else {
        ((c.high - c.open.max(c.close)) / range * 100.0).round() as u32
    };
    let atr_ratio = range / atr.max(1e-9);
    let dir_name = if is_long { "看涨" } else { "看跌" };
    let tail_name = if is_long { "下影线" } else { "上影线" };

    if same_dir && close_pos >= 75 && body_pct >= 50 {
        format!(
            "强{dir_name}趋势 K 线（实体占比 {body_pct}%，收盘位于极值 {close_pos}% 处，振幅 {:.1}×ATR），收盘表达坚决。",
            atr_ratio
        )
    } else if tail_pct >= 32 && close_pos >= 60 {
        format!(
            "{dir_name}反转 K 线（{tail_name}占 {tail_pct}% 体现拒绝扫损，收盘回到优势侧 {close_pos}% 处，振幅 {:.1}×ATR）。",
            atr_ratio
        )
    } else if same_dir && close_pos >= 50 {
        format!(
            "顺向{dir_name} K 线（实体占比 {body_pct}%，收盘位于优势侧 {close_pos}% 处，振幅 {:.1}×ATR）。",
            atr_ratio
        )
    } else {
        format!(
            "中性确认 K 线（收盘位于优势侧 {close_pos}% 处，振幅 {:.1}×ATR），宜结合背景与右侧突破确认。",
            atr_ratio
        )
    }
}

fn enrich_plan_reason(
    cand: &PlanCandidate,
    target: f64,
    rr_ratio: f64,
    target_reason: &'static str,
) -> Arc<SignalReason> {
    let base = &cand.reason;
    let dir_txt = if cand.is_long { "做多" } else { "做空" };
    let sl_pct = ((cand.entry - cand.stop).abs() / cand.entry.max(1e-9)) * 100.0;
    let tp_pct = ((target - cand.entry).abs() / cand.entry.max(1e-9)) * 100.0;
    let eq_note = if cand.is_reversal {
        "（阿布反转单胜率约 40%，按交易者方程强制要求盈亏比 ≥ 1.8R）"
    } else if cand.quality >= 3 {
        "（多信号同根共振，属于阿布「双重理由入场」高置信顺势机会）"
    } else {
        "（顺势结构单，符合正向交易者方程）"
    };
    let title = if cand.label.contains('+') {
        format!("PA · {} 共振{dir_txt}", cand.label)
    } else {
        base.title.clone()
    };
    Arc::new(SignalReason {
        title,
        context: base.context.clone(),
        setup: base.setup.clone(),
        signal_bar: base.signal_bar.clone(),
        management: format!(
            "参考入场 {}，结构止损 {}（-{:.2}%），目标锚定「{}」{}（+{:.2}%），动态盈亏比 {:.1}R{}。",
            format_price(cand.entry),
            format_price(cand.stop),
            sl_pct,
            target_reason,
            format_price(target),
            tp_pct,
            rr_ratio,
            eq_note
        ),
        glossary_id: base.glossary_id,
    })
}

#[derive(Debug, Clone, Copy)]
struct SwingPoint {
    idx: usize,
    time: i64,
    price: f64,
    consumed: bool,
}

#[derive(Debug, Clone)]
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
    follow_through: bool,
    bo_reason: Arc<SignalReason>,
}

#[derive(Debug, Clone, Copy)]
struct MtrWatch {
    extreme_idx: usize,
    extreme_price: f64,
    break_idx: usize,
    break_extreme: f64,
}

#[derive(Debug, Clone)]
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
    is_reversal: bool,
    quality: u8,
    opposing_swings: [f64; 4],
    opposing_len: usize,
    reason: Arc<SignalReason>,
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
    let min_rr = if cand.is_reversal {
        MIN_REVERSAL_RR
    } else {
        MIN_DYNAMIC_RR
    };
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

    // 在合法盈亏比区间 [min_rr, MAX_DYNAMIC_RR] 内查找最近的历史阻力/支撑位
    let nearest_valid_swing = cand.opposing_swings[..cand.opposing_len]
        .iter()
        .copied()
        .find_map(|p| {
            let rr = rr_of(p)?;
            (min_rr..=MAX_DYNAMIC_RR)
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

    if cand.is_reversal {
        // 反转形态（MTR / 双顶底 / 楔形 / 假突破）：按阿布交易者方程要求 >= 1.8R，优先对侧波段或等距测量
        if let Some(sw) = nearest_valid_swing {
            return Some(sw);
        }
        if let Some((ext, rr)) = cand
            .ref_extreme
            .and_then(|ext| rr_of(ext).filter(|&r| r >= min_rr).map(|r| (ext, r)))
        {
            return Some(cap_target(ext, rr, extreme_reason));
        }
        return mm_pb
            .and_then(|mm| rr_of(mm).filter(|&r| r >= min_rr).map(|r| (mm, r)))
            .map(|(mm, rr)| cap_target(mm, rr, "等距"));
    }

    if cand.is_gap_bar {
        // 20GB 核心交易逻辑：优先重新测试前高/前低
        if let Some((ext, rr)) = cand
            .ref_extreme
            .and_then(|ext| rr_of(ext).filter(|&r| r >= min_rr).map(|r| (ext, r)))
        {
            if rr > MAX_DYNAMIC_RR {
                return nearest_valid_swing.or_else(|| Some(cap_target(ext, rr, extreme_reason)));
            }
            return Some(cap_target(ext, rr, extreme_reason));
        }
        if let Some(sw) = nearest_valid_swing {
            return Some(sw);
        }
        return mm_pb
            .and_then(|mm| rr_of(mm).filter(|&r| r >= min_rr).map(|r| (mm, r)))
            .map(|(mm, rr)| cap_target(mm, rr, "等距"));
    }

    if cand.is_breakout_pb {
        // 突破回调（BP）：优先尊重前方近距阻力/支撑，否则取突破/回踩等距测算目标
        let best_mm = mm_pb
            .and_then(|p| rr_of(p).filter(|&r| r >= min_rr).map(|r| (p, r)))
            .or_else(|| mm_bo.and_then(|p| rr_of(p).filter(|&r| r >= min_rr).map(|r| (p, r))));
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
            .and_then(|ext| rr_of(ext).filter(|&r| r >= min_rr).map(|r| (ext, r)))
            .map(|(ext, rr)| cap_target(ext, rr, extreme_reason));
    }

    // H2 / H2·E / H3 / L2 / L2·E / L3：优先前波段极值，若已贴近则切换前阻/前撑或回调等距目标
    if let Some((ext, rr)) = cand
        .ref_extreme
        .and_then(|ext| rr_of(ext).filter(|&r| r >= min_rr).map(|r| (ext, r)))
    {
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
        .and_then(|mm| rr_of(mm).filter(|&r| r >= min_rr).map(|r| (mm, r)))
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
    is_reversal: bool,
    quality: u8,
    atr: f64,
    sens: PaSensitivity,
    swings: &[f64],
    reason: Arc<SignalReason>,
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
        is_reversal,
        quality,
        opposing_swings,
        opposing_len,
        reason,
    };

    // 同根 K 线同方向共振合并：升级为高置信标签并保留更优结构止损（阿布双重理由入场）
    if let Some(prev) = latest
        .as_ref()
        .filter(|p| p.idx == idx && p.is_long == is_long)
        .cloned()
    {
        cand.label = if is_gap_bar {
            match prev.label {
                "H2" | "H2·E" | "H3" => "20GB+H2",
                "L2" | "L2·E" | "L3" => "20GB+L2",
                "BP" => "20GB+BP",
                _ => "20GB+共振",
            }
        } else if is_breakout_pb {
            match prev.label {
                "H2" | "H2·E" | "H3" => "H2+BP",
                "L2" | "L2·E" | "L3" => "L2+BP",
                _ => "BP+共振",
            }
        } else {
            prev.label
        };
        cand.quality = 3;
        cand.is_gap_bar |= prev.is_gap_bar;
        cand.is_breakout_pb |= prev.is_breakout_pb;
        cand.is_reversal = cand.is_reversal && prev.is_reversal;
        cand.bo_level = cand.bo_level.or(prev.bo_level);
        // 合并双重共振理由
        if prev.reason.setup != cand.reason.setup {
            cand.reason = Arc::new(SignalReason {
                title: cand.reason.title.clone(),
                context: cand.reason.context.clone(),
                setup: format!("双重共振：① {} ② {}", prev.reason.setup, cand.reason.setup),
                signal_bar: cand.reason.signal_bar.clone(),
                management: cand.reason.management.clone(),
                glossary_id: cand.reason.glossary_id.or(prev.reason.glossary_id),
            });
        }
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
    mctx: MarketContext,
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
            let dir_txt = if is_bull { "做多" } else { "做空" };
            let ext_txt = if is_bull { "前高" } else { "前低" };
            let reason = Arc::new(SignalReason {
                title: format!("PA · 20 根均线缺口{dir_txt} (20GB·{})", p.streak_bars),
                context: mctx.summary(is_bull),
                setup: format!(
                    "价格连续 {} 根 K 线完全脱离 EMA20（20 Gap Bar）后首次回踩均线并企稳，此前踏空的机构资金在 EMA20 顺势介入，按阿布体系预期至少重新测试{} {}。",
                    p.streak_bars,
                    ext_txt,
                    format_price(p.prior_extreme)
                ),
                signal_bar: describe_signal_bar(c, is_bull, atr),
                management: format!(
                    "结构止损参考回踩极值 {} 外留 ATR 缓冲，第一目标回测{} {}。",
                    format_price(p.pb_extreme),
                    ext_txt,
                    format_price(p.prior_extreme)
                ),
                glossary_id: Some("gap_bar_20"),
            });
            let sig = GapBarSignal {
                is_bull,
                streak_bars: p.streak_bars,
                extreme_time: p.extreme_time,
                prior_extreme: p.prior_extreme,
                signal_time: c.open_time,
                anchor_price: pb_px,
                end_time: c.open_time,
                status: GapBarStatus::Confirmed,
                reason,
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
            let dir_txt = if is_bull { "做多" } else { "做空" };
            let ext_txt = if is_bull { "前高" } else { "前低" };
            let reason = Arc::new(SignalReason {
                title: format!("PA · 20 根均线缺口{dir_txt} (20GB·{})", p.streak_bars),
                context: mctx.summary(is_bull),
                setup: format!(
                    "价格连续 {} 根 K 线脱离 EMA20 后首次触及均线即当根强势拒绝拉回，机构顺势承接意愿强，预期优先测试{} {}。",
                    p.streak_bars,
                    ext_txt,
                    format_price(p.prior_extreme)
                ),
                signal_bar: describe_signal_bar(c, is_bull, atr),
                management: format!(
                    "结构止损参考回踩极值 {} 外留 ATR 缓冲，第一目标回测{} {}。",
                    format_price(p.pb_extreme),
                    ext_txt,
                    format_price(p.prior_extreme)
                ),
                glossary_id: Some("gap_bar_20"),
            });
            let sig = GapBarSignal {
                is_bull,
                streak_bars: p.streak_bars,
                extreme_time: p.extreme_time,
                prior_extreme: p.prior_extreme,
                signal_time: c.open_time,
                anchor_price: pb_px,
                end_time: c.open_time,
                status: GapBarStatus::Confirmed,
                reason,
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
    leg1_extreme: Option<f64>,
    count: u8,
    waiting_new_leg: bool,
    bars: usize,
}

impl PullbackTracker {
    fn reset_pullback(&mut self) {
        self.active = false;
        self.leg1_extreme = None;
        self.count = 0;
        self.waiting_new_leg = false;
        self.bars = 0;
    }
}

fn is_barbwire_at(candles: &[Candle], ema: &[f64], atr: f64, idx: usize) -> bool {
    if idx < 3 || atr <= 1e-9 {
        return false;
    }
    let slice = &candles[idx - 2..=idx];
    let mut doji_count = 0usize;
    let mut overlap_pairs = 0usize;
    let mut near_ema_count = 0usize;
    for (k, &bar) in slice.iter().enumerate() {
        let range = (bar.high - bar.low).max(1e-12);
        let body = (bar.close - bar.open).abs();
        if range > 1.35 * atr {
            return false;
        }
        if body / range <= 0.42 {
            doji_count += 1;
        }
        if let Some(ev) = ema_at(ema, idx - 2 + k) {
            if bar.low <= ev + 0.35 * atr && bar.high >= ev - 0.35 * atr {
                near_ema_count += 1;
            }
        }
        if k > 0 {
            let prev = slice[k - 1];
            let ov_hi = bar.high.min(prev.high);
            let ov_lo = bar.low.max(prev.low);
            let union = (bar.high.max(prev.high) - bar.low.min(prev.low)).max(1e-12);
            if ov_hi > ov_lo && (ov_hi - ov_lo) / union >= 0.55 {
                overlap_pairs += 1;
            }
        }
    }
    let total_hi = slice
        .iter()
        .map(|b| b.high)
        .fold(f64::NEG_INFINITY, f64::max);
    let total_lo = slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    doji_count >= 1
        && overlap_pairs == 2
        && near_ema_count >= 2
        && (total_hi - total_lo) <= 1.75 * atr
}

fn detect_market_context(candles: &[Candle], ema: &[f64], atr: f64, idx: usize) -> MarketContext {
    let bias = trend_bias_at(candles, ema, atr, idx);
    let c = candles[idx];
    let ema_now = ema_at(ema, idx);
    let ema_dist_atr = ema_now.map_or(0.0, |ev| (c.close - ev) / atr.max(1e-9));
    let range = (c.high - c.low).max(1e-12);
    let body = (c.close - c.open).abs();
    let is_climax = range >= 2.25 * atr && body / range >= 0.55 && ema_dist_atr.abs() >= 2.2;

    if is_barbwire_at(candles, ema, atr, idx) {
        return MarketContext {
            bias,
            cycle: MarketCycle::Barbwire,
            is_climax,
            ema_dist_atr,
        };
    }

    let cycle = if idx < EMA_PERIOD + 3 {
        MarketCycle::TradingRange
    } else {
        let win_start = idx.saturating_sub(9).max(EMA_PERIOD - 1);
        let win_len = idx - win_start + 1;
        let mut same_side = 0usize;
        let mut gap_bars = 0usize;
        for (k, bar) in candles.iter().enumerate().take(idx + 1).skip(win_start) {
            if let Some(ev) = ema_at(ema, k) {
                match bias {
                    TrendBias::Bull => {
                        if bar.close > ev {
                            same_side += 1;
                        }
                        if bar.low > ev {
                            gap_bars += 1;
                        }
                    }
                    TrendBias::Bear => {
                        if bar.close < ev {
                            same_side += 1;
                        }
                        if bar.high < ev {
                            gap_bars += 1;
                        }
                    }
                    TrendBias::Neutral => {}
                }
            }
        }
        match bias {
            TrendBias::Bull | TrendBias::Bear
                if same_side * 10 >= win_len * 8 && gap_bars * 10 >= win_len * 6 =>
            {
                MarketCycle::TightChannel
            }
            TrendBias::Bull | TrendBias::Bear => MarketCycle::BroadChannel,
            TrendBias::Neutral => MarketCycle::TradingRange,
        }
    };

    MarketContext {
        bias,
        cycle,
        is_climax,
        ema_dist_atr,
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
/// - 市场周期与背景（紧通道 / 宽通道 / 交易区间 / 铁丝网 Barbwire / 高潮耗尽）
/// - H1/H2/H3（多头回调数 K 线与楔形牛旗）与 L1/L2/L3（空头反弹数 K 线与楔形熊旗）
/// - 突破回调（BO/BP：强突破 + 跟随 K 线 FT → 浅幅回踩突破位/EMA20 → 顺势恢复）
/// - 20 根均线缺口（20GB：连续 ≥20 根不碰 EMA20 后首次回踩 EMA20 的高胜率顺势信号）
/// - 经典反转形态（MTR 主要趋势反转 / 双底双顶 DB·DT / 三推楔形 W3 / 80% 区间假突破 FBO）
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
    let mut swing_high_pts: Vec<SwingPoint> = Vec::with_capacity(8);
    let mut swing_low_pts: Vec<SwingPoint> = Vec::with_capacity(8);
    let mut active_bull_bo: Option<ActiveBreakout> = None;
    let mut active_bear_bo: Option<ActiveBreakout> = None;
    let mut bull_gap_streak = GapStreakTracker::default();
    let mut bear_gap_streak = GapStreakTracker::default();
    let mut pending_bull_gb: Option<PendingGapBar> = None;
    let mut pending_bear_gb: Option<PendingGapBar> = None;
    let mut bull_mtr_watch: Option<MtrWatch> = None;
    let mut bear_mtr_watch: Option<MtrWatch> = None;
    let mut last_wedge_top_idx: usize = 0;
    let mut last_wedge_bot_idx: usize = 0;
    let mut last_fbo_high_idx: usize = 0;
    let mut last_fbo_low_idx: usize = 0;

    let mut raw_counts: Vec<BarCountSignal> = Vec::new();
    let mut raw_breakouts: Vec<BreakoutPullback> = Vec::new();
    let mut raw_gap_bars: Vec<(usize, GapBarSignal)> = Vec::new();
    let mut raw_reversals: Vec<ReversalSignal> = Vec::new();
    let mut latest_candidate: Option<PlanCandidate> = None;

    for i in 1..candles.len() {
        let c = candles[i];
        let prev = candles[i - 1];
        let atr = atr_series[i].max(1e-9);
        let ema_now = ema_at(&ema, i);
        let ema_prev4 = i.checked_sub(4).and_then(|k| ema_at(&ema, k));
        let mctx = detect_market_context(candles, &ema, atr, i);
        let bias = mctx.bias;
        let in_barbwire = mctx.cycle == MarketCycle::Barbwire;

        // ------------------------------------------------------------------
        // 1. 因果 Swing High / Swing Low 提取（左 5 根 + 右 2 根确认，无未来函数）
        // ------------------------------------------------------------------
        if i >= SWING_LEFT + SWING_RIGHT {
            let p = i - SWING_RIGHT;
            let pc = candles[p];
            let is_sh = (p - SWING_LEFT..p).all(|k| pc.high > candles[k].high)
                && (p + 1..=i).all(|k| pc.high >= candles[k].high);
            if is_sh {
                let sp = SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.high,
                    consumed: false,
                };
                last_swing_high = Some(sp);
                push_recent_swing(&mut recent_swing_highs, pc.high);
                swing_high_pts.push(sp);
                if swing_high_pts.len() > 6 {
                    swing_high_pts.remove(0);
                }
            }
            let is_sl = (p - SWING_LEFT..p).all(|k| pc.low < candles[k].low)
                && (p + 1..=i).all(|k| pc.low <= candles[k].low);
            if is_sl {
                let sp = SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.low,
                    consumed: false,
                };
                last_swing_low = Some(sp);
                push_recent_swing(&mut recent_swing_lows, pc.low);
                swing_low_pts.push(sp);
                if swing_low_pts.len() > 6 {
                    swing_low_pts.remove(0);
                }
            }
        }

        // ------------------------------------------------------------------
        // 2. H1 / H2 / H3 & L1 / L2 / L3 逐根数 K 状态机
        // ------------------------------------------------------------------
        if config.show_h1_l1 || config.show_h2_l2 {
            let allow_bull = !config.ema_filter || bias == TrendBias::Bull;
            let allow_bear = !config.ema_filter || bias == TrendBias::Bear;

            // 非 EMA 过滤模式下，外包 K 线按实体方向决断，避免同一根 K 线同时打 H/L
            let outside_bar = c.high > prev.high && c.low < prev.low;
            let prefer_bull_outside = !outside_bar || c.close >= c.open;
            let prefer_bear_outside = !outside_bar || c.close < c.open;

            // --- 多头回调计数 (H1 / H2 / H3 楔形牛旗) ---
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
                        if (bull_pb.count == 1 || bull_pb.count == 2)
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
                            let double_flag = bull_pb.count == 2
                                && bull_pb.leg1_extreme.is_some_and(|l1| {
                                    (bull_pb.pb_extreme - l1).abs() <= 0.45 * atr
                                });

                            if bull_pb.count == 1 {
                                bull_pb.leg1_extreme = Some(bull_pb.pb_extreme);
                                if config.show_h1_l1 {
                                    let reason = Arc::new(SignalReason {
                                        title: "PA · H1 首次顺势回调恢复".into(),
                                        context: mctx.summary(true),
                                        setup: if mctx.cycle == MarketCycle::TightChannel {
                                            "紧密多头通道中浅幅回调后，第一根向上突破前 K 高点尝试恢复涨势（H1），在强趋势中 H1 常直接延续主趋势。".into()
                                        } else {
                                            "上涨回调中首次向上突破前 K 高点（H1）。若当前处于宽通道或回调刚起步，建议观察是否演变为两段式 H2 再确认。".into()
                                        },
                                        signal_bar: describe_signal_bar(c, true, atr),
                                        management: format!(
                                            "H1 属首次尝试信号，回调低点 {} 为结构参考，优先结合强紧通道背景使用。",
                                            format_price(bull_pb.pb_extreme)
                                        ),
                                        glossary_id: Some("h1_l1"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::H1,
                                        open_time: c.open_time,
                                        anchor_price: c.low,
                                        near_ema,
                                        double_flag: false,
                                        reason,
                                    });
                                }
                                bull_pb.waiting_new_leg = true;
                            } else if bull_pb.count == 2 {
                                if config.show_h2_l2 {
                                    let ema_note = if near_ema {
                                        "并精准回踩 EMA20 获动态支撑"
                                    } else {
                                        "且保持在上升结构上方"
                                    };
                                    let flag_note = if double_flag {
                                        "（构成经典双底牛旗 Double Bottom Bull Flag）"
                                    } else {
                                        "（标准两段式 ABC 回调）"
                                    };
                                    let reason = Arc::new(SignalReason {
                                        title: if near_ema {
                                            "PA · H2·E 均线二次回调做多".into()
                                        } else {
                                            "PA · H2 二段式回调做多".into()
                                        },
                                        context: mctx.summary(true),
                                        setup: format!(
                                            "H1 首次尝试后走出第二段回调{flag_note}，{ema_note}，再次向上突破前 K 高点确认恢复多头——阿布课程最核心的高胜率顺势买点。"
                                        ),
                                        signal_bar: describe_signal_bar(c, true, atr),
                                        management: format!(
                                            "回调极值 {} 下方为结构止损参考，第一目标看向前波段高点 {} 或回调等距延伸。",
                                            format_price(bull_pb.pb_extreme),
                                            format_price(bull_pb.leg_extreme)
                                        ),
                                        glossary_id: Some("h2_l2"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::H2,
                                        open_time: c.open_time,
                                        anchor_price: c.low,
                                        near_ema,
                                        double_flag,
                                        reason: Arc::clone(&reason),
                                    });
                                    if !in_barbwire {
                                        let entry = c.close;
                                        let stop = (bull_pb.pb_extreme - 0.15 * atr)
                                            .min(entry - 0.25 * atr);
                                        let quality = if near_ema && double_flag {
                                            3
                                        } else if near_ema || double_flag {
                                            2
                                        } else {
                                            1
                                        };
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
                                            false,
                                            quality,
                                            atr,
                                            sens,
                                            &recent_swing_highs,
                                            reason,
                                        );
                                    }
                                }
                                bull_pb.waiting_new_leg = true;
                            } else if bull_pb.count == 3 {
                                if config.show_h2_l2 {
                                    let reason = Arc::new(SignalReason {
                                        title: "PA · H3 楔形牛旗做多".into(),
                                        context: mctx.summary(true),
                                        setup: format!(
                                            "上涨趋势回调走出三段下推（H3 / Wedge Bull Flag）{}，空头三推回撤动能耗尽后再次向上突破前 K 高点恢复多头。",
                                            if near_ema { "并回踩 EMA20 企稳" } else { "" }
                                        ),
                                        signal_bar: describe_signal_bar(c, true, atr),
                                        management: format!(
                                            "结构止损参考三推低点 {} 下方，目标回测前波段高点 {}。",
                                            format_price(bull_pb.pb_extreme),
                                            format_price(bull_pb.leg_extreme)
                                        ),
                                        glossary_id: Some("h3_l3"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::H3,
                                        open_time: c.open_time,
                                        anchor_price: c.low,
                                        near_ema,
                                        double_flag: false,
                                        reason: Arc::clone(&reason),
                                    });
                                    if !in_barbwire {
                                        let entry = c.close;
                                        let stop = (bull_pb.pb_extreme - 0.15 * atr)
                                            .min(entry - 0.25 * atr);
                                        try_update_candidate(
                                            &mut latest_candidate,
                                            i,
                                            c,
                                            "H3",
                                            true,
                                            entry,
                                            stop,
                                            bull_pb.pb_extreme,
                                            Some(bull_pb.leg_extreme),
                                            None,
                                            false,
                                            false,
                                            false,
                                            if near_ema { 2 } else { 1 },
                                            atr,
                                            sens,
                                            &recent_swing_highs,
                                            reason,
                                        );
                                    }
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
                    bull_pb.leg1_extreme = None;
                    bull_pb.count = 0;
                    bull_pb.waiting_new_leg = false;
                    bull_pb.bars = 1;
                }
            } else {
                bull_pb.reset_pullback();
                bull_pb.leg_extreme = 0.0;
            }

            // --- 空头反弹计数 (L1 / L2 / L3 楔形熊旗) ---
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
                        if (bear_pb.count == 1 || bear_pb.count == 2)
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
                            let double_flag = bear_pb.count == 2
                                && bear_pb.leg1_extreme.is_some_and(|l1| {
                                    (bear_pb.pb_extreme - l1).abs() <= 0.45 * atr
                                });

                            if bear_pb.count == 1 {
                                bear_pb.leg1_extreme = Some(bear_pb.pb_extreme);
                                if config.show_h1_l1 {
                                    let reason = Arc::new(SignalReason {
                                        title: "PA · L1 首次顺势反弹恢复".into(),
                                        context: mctx.summary(false),
                                        setup: if mctx.cycle == MarketCycle::TightChannel {
                                            "紧密空头通道中浅幅反弹后，第一根向下跌破前 K 低点尝试恢复跌势（L1），强空趋势中 L1 常直接续跌。".into()
                                        } else {
                                            "下跌反弹中首次跌破前 K 低点（L1）。若处于宽通道中，等待二段式反弹 L2 确认通常胜率更高。".into()
                                        },
                                        signal_bar: describe_signal_bar(c, false, atr),
                                        management: format!(
                                            "L1 属首次恢复信号，反弹高点 {} 上方为结构参考。",
                                            format_price(bear_pb.pb_extreme)
                                        ),
                                        glossary_id: Some("h1_l1"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::L1,
                                        open_time: c.open_time,
                                        anchor_price: c.high,
                                        near_ema,
                                        double_flag: false,
                                        reason,
                                    });
                                }
                                bear_pb.waiting_new_leg = true;
                            } else if bear_pb.count == 2 {
                                if config.show_h2_l2 {
                                    let ema_note = if near_ema {
                                        "并精准回测 EMA20 受动态压制"
                                    } else {
                                        "且保持在空头结构下方"
                                    };
                                    let flag_note = if double_flag {
                                        "（构成经典双顶熊旗 Double Top Bear Flag）"
                                    } else {
                                        "（标准两段式 ABC 反弹）"
                                    };
                                    let reason = Arc::new(SignalReason {
                                        title: if near_ema {
                                            "PA · L2·E 均线二次反弹做空".into()
                                        } else {
                                            "PA · L2 二段式反弹做空".into()
                                        },
                                        context: mctx.summary(false),
                                        setup: format!(
                                            "L1 首次下破后再走第二段反弹{flag_note}，{ema_note}，再次向下跌破前 K 低点确认恢复空头——阿布体系经典高胜率顺势卖点。"
                                        ),
                                        signal_bar: describe_signal_bar(c, false, atr),
                                        management: format!(
                                            "反弹极值 {} 上方为结构止损参考，目标看向前波段低点 {} 或反弹等距延伸。",
                                            format_price(bear_pb.pb_extreme),
                                            format_price(bear_pb.leg_extreme)
                                        ),
                                        glossary_id: Some("h2_l2"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::L2,
                                        open_time: c.open_time,
                                        anchor_price: c.high,
                                        near_ema,
                                        double_flag,
                                        reason: Arc::clone(&reason),
                                    });
                                    if !in_barbwire {
                                        let entry = c.close;
                                        let stop = (bear_pb.pb_extreme + 0.15 * atr)
                                            .max(entry + 0.25 * atr);
                                        let quality = if near_ema && double_flag {
                                            3
                                        } else if near_ema || double_flag {
                                            2
                                        } else {
                                            1
                                        };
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
                                            false,
                                            quality,
                                            atr,
                                            sens,
                                            &recent_swing_lows,
                                            reason,
                                        );
                                    }
                                }
                                bear_pb.waiting_new_leg = true;
                            } else if bear_pb.count == 3 {
                                if config.show_h2_l2 {
                                    let reason = Arc::new(SignalReason {
                                        title: "PA · L3 楔形熊旗做空".into(),
                                        context: mctx.summary(false),
                                        setup: format!(
                                            "下跌趋势反弹走出三段上推（L3 / Wedge Bear Flag）{}，多头反弹动能耗尽后再次向下跌破前 K 低点恢复空头。",
                                            if near_ema { "并受阻于 EMA20" } else { "" }
                                        ),
                                        signal_bar: describe_signal_bar(c, false, atr),
                                        management: format!(
                                            "结构止损参考三推高点 {} 上方，目标回测前波段低点 {}。",
                                            format_price(bear_pb.pb_extreme),
                                            format_price(bear_pb.leg_extreme)
                                        ),
                                        glossary_id: Some("h3_l3"),
                                    });
                                    raw_counts.push(BarCountSignal {
                                        kind: BarCountKind::L3,
                                        open_time: c.open_time,
                                        anchor_price: c.high,
                                        near_ema,
                                        double_flag: false,
                                        reason: Arc::clone(&reason),
                                    });
                                    if !in_barbwire {
                                        let entry = c.close;
                                        let stop = (bear_pb.pb_extreme + 0.15 * atr)
                                            .max(entry + 0.25 * atr);
                                        try_update_candidate(
                                            &mut latest_candidate,
                                            i,
                                            c,
                                            "L3",
                                            false,
                                            entry,
                                            stop,
                                            bear_pb.pb_extreme,
                                            Some(bear_pb.leg_extreme),
                                            None,
                                            false,
                                            false,
                                            false,
                                            if near_ema { 2 } else { 1 },
                                            atr,
                                            sens,
                                            &recent_swing_lows,
                                            reason,
                                        );
                                    }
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
                    bear_pb.leg1_extreme = None;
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
        // 3. 突破回调（BO / BP）追踪与检测（含跟随 K 线 FT 评估）
        // ------------------------------------------------------------------
        if config.show_bo_bp {
            // 3a. 推进活跃看涨突破 -> 等待回踩测试与恢复确认
            if let Some(mut bo) = active_bull_bo.take() {
                let age = i.saturating_sub(bo.bo_idx);
                if age == 1 && c.close > c.open && c.close >= prev.close {
                    bo.follow_through = true;
                }
                let ema_invalid =
                    config.ema_filter && ema_now.is_some_and(|ev| c.close < ev - 0.75 * atr);
                if age > MAX_BO_AGE_BARS || c.close < bo.level - 0.55 * atr || ema_invalid {
                    // 假突破或深度回撤失效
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
                        let ft_note = if bo.follow_through {
                            "突破后伴随有效跟随 K 线（FT），"
                        } else {
                            ""
                        };
                        let bp_reason = Arc::new(SignalReason {
                            title: "PA · 突破回调确认做多 (BO PB)".into(),
                            context: mctx.summary(true),
                            setup: format!(
                                "价格强势向上突破前波段高点 {}，{ft_note}随后浅幅回踩突破位/EMA20（未跌回原区间）并收阳恢复——被套空头保本平仓与踏空多头合力推动。",
                                format_price(bo.level)
                            ),
                            signal_bar: describe_signal_bar(c, true, atr),
                            management: format!(
                                "止损锚定回踩低点/突破位 {} 下方，目标按突破等距测算（Measured Move）或前方阻力位自动推导。",
                                format_price(bo.pb_extreme.min(bo.level))
                            ),
                            glossary_id: Some("bo_pb"),
                        });
                        raw_breakouts.push(BreakoutPullback {
                            kind: BreakoutKind::Bull,
                            level: bo.level,
                            pivot_time: bo.pivot_time,
                            bo_time: bo.bo_time,
                            bo_anchor: bo.bo_anchor,
                            bp_time: Some(c.open_time),
                            bp_anchor: Some(c.low),
                            end_time: c.open_time,
                            bo_reason: bo.bo_reason,
                            bp_reason: Some(Arc::clone(&bp_reason)),
                        });
                        if !in_barbwire {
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
                                false,
                                if bo.follow_through { 3 } else { 2 },
                                atr,
                                sens,
                                &recent_swing_highs,
                                bp_reason,
                            );
                        }
                    } else {
                        active_bull_bo = Some(bo);
                    }
                }
            }

            // 3b. 推进活跃看跌突破 -> 等待回踩测试与恢复确认
            if let Some(mut bo) = active_bear_bo.take() {
                let age = i.saturating_sub(bo.bo_idx);
                if age == 1 && c.close < c.open && c.close <= prev.close {
                    bo.follow_through = true;
                }
                let ema_invalid =
                    config.ema_filter && ema_now.is_some_and(|ev| c.close > ev + 0.75 * atr);
                if age > MAX_BO_AGE_BARS || c.close > bo.level + 0.55 * atr || ema_invalid {
                    // 假突破或深度反弹失效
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
                        let ft_note = if bo.follow_through {
                            "跌破后伴随有效跟随阴线（FT），"
                        } else {
                            ""
                        };
                        let bp_reason = Arc::new(SignalReason {
                            title: "PA · 跌破回抽确认做空 (BO PB)".into(),
                            context: mctx.summary(false),
                            setup: format!(
                                "价格强势向下跌破前波段低点 {}，{ft_note}随后温和回抽测试破位水平/EMA20 受阻并收阴恢复，顶底转换成立。",
                                format_price(bo.level)
                            ),
                            signal_bar: describe_signal_bar(c, false, atr),
                            management: format!(
                                "止损锚定回抽高点/破位水平 {} 上方，目标按等距测算或前方支撑位推导。",
                                format_price(bo.pb_extreme.max(bo.level))
                            ),
                            glossary_id: Some("bo_pb"),
                        });
                        raw_breakouts.push(BreakoutPullback {
                            kind: BreakoutKind::Bear,
                            level: bo.level,
                            pivot_time: bo.pivot_time,
                            bo_time: bo.bo_time,
                            bo_anchor: bo.bo_anchor,
                            bp_time: Some(c.open_time),
                            bp_anchor: Some(c.high),
                            end_time: c.open_time,
                            bo_reason: bo.bo_reason,
                            bp_reason: Some(Arc::clone(&bp_reason)),
                        });
                        if !in_barbwire {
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
                                false,
                                if bo.follow_through { 3 } else { 2 },
                                atr,
                                sens,
                                &recent_swing_lows,
                                bp_reason,
                            );
                        }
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
                    let bo_reason = Arc::new(SignalReason {
                        title: "PA · 看涨强突破 (Bull BO)".into(),
                        context: mctx.summary(true),
                        setup: format!(
                            "强趋势阳线实体有效收于前波段高点 {} 上方，确立多头突破动能；重点观察下一根跟随 K 线（FT）及后续浅幅回踩（BP）。",
                            format_price(sh.price)
                        ),
                        signal_bar: describe_signal_bar(c, true, atr),
                        management: format!(
                            "若未追单可耐心等待回踩 {} 附近形成突破回调（BP）低风险上车。",
                            format_price(sh.price)
                        ),
                        glossary_id: Some("breakout"),
                    });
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
                        follow_through: false,
                        bo_reason,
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
                    let bo_reason = Arc::new(SignalReason {
                        title: "PA · 看跌强突破 (Bear BO)".into(),
                        context: mctx.summary(false),
                        setup: format!(
                            "强趋势阴线实体有效跌破前波段低点 {}，确立空头突破动能；观察跟随阴线（FT）及回抽破位水平（BP）的做空确认。",
                            format_price(sl.price)
                        ),
                        signal_bar: describe_signal_bar(c, false, atr),
                        management: format!(
                            "可等待温和回抽 {} 附近受阻形成 BP 后顺势跟进。",
                            format_price(sl.price)
                        ),
                        glossary_id: Some("breakout"),
                    });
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
                        follow_through: false,
                        bo_reason,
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
                    mctx,
                    &mut bull_gap_streak,
                    &mut pending_bull_gb,
                ) {
                    let sig_reason = Arc::clone(&sig.reason);
                    let prior_ext = sig.prior_extreme;
                    raw_gap_bars.push((i, sig));
                    if !in_barbwire {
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
                            Some(prior_ext),
                            None,
                            true,
                            false,
                            false,
                            2,
                            atr,
                            sens,
                            &recent_swing_highs,
                            sig_reason,
                        );
                    }
                }
                if let Some((sig, pb_extreme)) = step_gap_bar_side(
                    false,
                    i,
                    c,
                    prev,
                    ev,
                    atr,
                    sens,
                    mctx,
                    &mut bear_gap_streak,
                    &mut pending_bear_gb,
                ) {
                    let sig_reason = Arc::clone(&sig.reason);
                    let prior_ext = sig.prior_extreme;
                    raw_gap_bars.push((i, sig));
                    if !in_barbwire {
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
                            Some(prior_ext),
                            None,
                            true,
                            false,
                            false,
                            2,
                            atr,
                            sens,
                            &recent_swing_lows,
                            sig_reason,
                        );
                    }
                }
            }
        }

        // ------------------------------------------------------------------
        // 5. 阿布经典反转形态：MTR / 双顶双底（DB·DT）/ 楔形三推（W3）/ 假突破（FBO）
        // ------------------------------------------------------------------
        if config.show_reversals && !in_barbwire {
            // 5a. 追踪 MTR 第一步：强势破线/穿越 EMA20 后建立反转观察窗口
            if let Some(ev) = ema_now {
                if let Some(sl) = swing_low_pts.last().copied() {
                    let sl_below_ema =
                        ema_at(&ema, sl.idx).is_some_and(|e| sl.price < e - 0.15 * atr);
                    let broke_up = i > sl.idx + 1
                        && i.saturating_sub(sl.idx) <= 22
                        && sl_below_ema
                        && c.close > ev + 0.28 * atr
                        && c.close > c.open;
                    if broke_up && bull_mtr_watch.is_none_or(|w| w.extreme_idx != sl.idx) {
                        bull_mtr_watch = Some(MtrWatch {
                            extreme_idx: sl.idx,
                            extreme_price: sl.price,
                            break_idx: i,
                            break_extreme: c.high,
                        });
                    }
                }
                if let Some(sh) = swing_high_pts.last().copied() {
                    let sh_above_ema =
                        ema_at(&ema, sh.idx).is_some_and(|e| sh.price > e + 0.15 * atr);
                    let broke_down = i > sh.idx + 1
                        && i.saturating_sub(sh.idx) <= 22
                        && sh_above_ema
                        && c.close < ev - 0.28 * atr
                        && c.close < c.open;
                    if broke_down && bear_mtr_watch.is_none_or(|w| w.extreme_idx != sh.idx) {
                        bear_mtr_watch = Some(MtrWatch {
                            extreme_idx: sh.idx,
                            extreme_price: sh.price,
                            break_idx: i,
                            break_extreme: c.low,
                        });
                    }
                }
            }

            // 5b. 推进多头 MTR / 双底（DB）二次测试确认
            let mut emitted_bull_rev = false;
            if let Some(mut w) = bull_mtr_watch.take() {
                w.break_extreme = w.break_extreme.max(c.high);
                let age = i.saturating_sub(w.break_idx);
                if age > 28 || c.close < w.extreme_price - 0.55 * atr {
                    // 超时或深度破新低，反转结构失效
                } else if age >= 2
                    && c.low <= w.extreme_price + 1.25 * atr
                    && c.low >= w.extreme_price - 0.35 * atr
                    && c.low < w.break_extreme - 0.65 * atr
                    && is_plan_signal_bar_ok(c, true, atr, sens)
                {
                    let is_db = (c.low - w.extreme_price).abs() <= 0.35 * atr;
                    let kind = if is_db {
                        ReversalKind::DoubleExtreme
                    } else {
                        ReversalKind::Mtr
                    };
                    let title = if is_db {
                        "PA · 双底反转做多 (DB MTR)"
                    } else {
                        "PA · 更高低点主要趋势反转做多 (HL MTR)"
                    };
                    let setup = if is_db {
                        format!(
                            "先向上强破下跌压制并站上 EMA20（冲高至 {}），随后二次回踩前低 {} 附近遭买盘拒绝形成双底，符合阿布三步 MTR 反转结构。",
                            format_price(w.break_extreme),
                            format_price(w.extreme_price)
                        )
                    } else {
                        format!(
                            "先强力向上突破下跌趋势线/EMA20（高点 {}），随后空头回测前低 {} 失败并抬高低点至 {}（HL MTR），趋势反转概率显著提升。",
                            format_price(w.break_extreme),
                            format_price(w.extreme_price),
                            format_price(c.low)
                        )
                    };
                    let stop = (c.low.min(w.extreme_price) - 0.15 * atr).min(c.close - 0.25 * atr);
                    let reason = Arc::new(SignalReason {
                        title: title.into(),
                        context: mctx.summary(true),
                        setup,
                        signal_bar: describe_signal_bar(c, true, atr),
                        management: format!(
                            "反转交易胜率约 40%，止损锚定前低结构 {} 下方，按阿布交易者方程要求目标盈亏比 ≥ 1.8R。",
                            format_price(stop)
                        ),
                        glossary_id: Some(kind.glossary_id()),
                    });
                    raw_reversals.push(ReversalSignal {
                        kind,
                        is_long: true,
                        open_time: c.open_time,
                        anchor_price: c.low,
                        ref_level: w.extreme_price,
                        reason: Arc::clone(&reason),
                    });
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        kind.plan_label(true),
                        true,
                        c.close,
                        stop,
                        c.low.min(w.extreme_price),
                        Some(w.break_extreme),
                        None,
                        false,
                        false,
                        true,
                        2,
                        atr,
                        sens,
                        &recent_swing_highs,
                        reason,
                    );
                    emitted_bull_rev = true;
                } else {
                    bull_mtr_watch = Some(w);
                }
            }

            // 5c. 推进空头 MTR / 双顶（DT）二次测试确认
            let mut emitted_bear_rev = false;
            if let Some(mut w) = bear_mtr_watch.take() {
                w.break_extreme = w.break_extreme.min(c.low);
                let age = i.saturating_sub(w.break_idx);
                if age > 28 || c.close > w.extreme_price + 0.55 * atr {
                    // 超时或强势创新高，反转失效
                } else if age >= 2
                    && c.high >= w.extreme_price - 1.25 * atr
                    && c.high <= w.extreme_price + 0.35 * atr
                    && c.high > w.break_extreme + 0.65 * atr
                    && is_plan_signal_bar_ok(c, false, atr, sens)
                {
                    let is_dt = (c.high - w.extreme_price).abs() <= 0.35 * atr;
                    let kind = if is_dt {
                        ReversalKind::DoubleExtreme
                    } else {
                        ReversalKind::Mtr
                    };
                    let title = if is_dt {
                        "PA · 双顶反转做空 (DT MTR)"
                    } else {
                        "PA · 更低高点主要趋势反转做空 (LH MTR)"
                    };
                    let setup = if is_dt {
                        format!(
                            "先向下强破上升支撑并跌破 EMA20（探底至 {}），随后二次反抽前高 {} 附近遭卖盘拒绝形成双顶，符合阿布三步 MTR 反转结构。",
                            format_price(w.break_extreme),
                            format_price(w.extreme_price)
                        )
                    } else {
                        format!(
                            "先强力向下突破上升趋势线/EMA20（低点 {}），随后多头反抽前高 {} 失败并形成更低高点 {}（LH MTR），空头反转确立。",
                            format_price(w.break_extreme),
                            format_price(w.extreme_price),
                            format_price(c.high)
                        )
                    };
                    let stop = (c.high.max(w.extreme_price) + 0.15 * atr).max(c.close + 0.25 * atr);
                    let reason = Arc::new(SignalReason {
                        title: title.into(),
                        context: mctx.summary(false),
                        setup,
                        signal_bar: describe_signal_bar(c, false, atr),
                        management: format!(
                            "反转交易胜率约 40%，止损锚定前高结构 {} 上方，按阿布交易者方程要求目标盈亏比 ≥ 1.8R。",
                            format_price(stop)
                        ),
                        glossary_id: Some(kind.glossary_id()),
                    });
                    raw_reversals.push(ReversalSignal {
                        kind,
                        is_long: false,
                        open_time: c.open_time,
                        anchor_price: c.high,
                        ref_level: w.extreme_price,
                        reason: Arc::clone(&reason),
                    });
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        kind.plan_label(false),
                        false,
                        c.close,
                        stop,
                        c.high.max(w.extreme_price),
                        Some(w.break_extreme),
                        None,
                        false,
                        false,
                        true,
                        2,
                        atr,
                        sens,
                        &recent_swing_lows,
                        reason,
                    );
                    emitted_bear_rev = true;
                } else {
                    bear_mtr_watch = Some(w);
                }
            }

            // 5d. 三推楔形反转（Wedge Top / Wedge Bottom）
            if !emitted_bear_rev && swing_high_pts.len() >= 3 {
                let n = swing_high_pts.len();
                let (h1, h2, h3) = (
                    swing_high_pts[n - 3],
                    swing_high_pts[n - 2],
                    swing_high_pts[n - 1],
                );
                let d12 = h2.idx.saturating_sub(h1.idx);
                let d23 = h3.idx.saturating_sub(h2.idx);
                let fresh = i >= h3.idx + SWING_RIGHT && i <= h3.idx + SWING_RIGHT + 3;
                let push_slowing = (h3.price - h2.price) <= (h2.price - h1.price) * 1.15;
                if h3.idx != last_wedge_top_idx
                    && fresh
                    && (3..=28).contains(&d12)
                    && (3..=28).contains(&d23)
                    && h1.price < h2.price
                    && h2.price < h3.price
                    && (push_slowing || mctx.ema_dist_atr >= 1.5)
                    && c.high >= h3.price - 0.75 * atr
                    && is_plan_signal_bar_ok(c, false, atr, sens)
                {
                    last_wedge_top_idx = h3.idx;
                    let stop = (h3.price.max(c.high) + 0.15 * atr).max(c.close + 0.25 * atr);
                    let reason = Arc::new(SignalReason {
                        title: "PA · 楔形顶三推看跌反转 (Wedge Top)".into(),
                        context: mctx.summary(false),
                        setup: format!(
                            "连续走出三推抬高波峰（{} → {} → {}），第三推上攻斜率趋缓/乖离扩大呈现买盘耗尽，预期至少触发两段式十根调整（TBTL）并回测楔形起点。",
                            format_price(h1.price),
                            format_price(h2.price),
                            format_price(h3.price)
                        ),
                        signal_bar: describe_signal_bar(c, false, atr),
                        management: format!(
                            "止损置于第三推极值 {} 上方，目标优先指向楔形起点/前支撑且要求盈亏比 ≥ 1.8R。",
                            format_price(stop)
                        ),
                        glossary_id: Some("wedge"),
                    });
                    raw_reversals.push(ReversalSignal {
                        kind: ReversalKind::Wedge,
                        is_long: false,
                        open_time: c.open_time,
                        anchor_price: c.high,
                        ref_level: h3.price,
                        reason: Arc::clone(&reason),
                    });
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        "W3",
                        false,
                        c.close,
                        stop,
                        h3.price.max(c.high),
                        Some(h1.price),
                        None,
                        false,
                        false,
                        true,
                        2,
                        atr,
                        sens,
                        &recent_swing_lows,
                        reason,
                    );
                    emitted_bear_rev = true;
                }
            }

            if !emitted_bull_rev && swing_low_pts.len() >= 3 {
                let n = swing_low_pts.len();
                let (l1, l2, l3) = (
                    swing_low_pts[n - 3],
                    swing_low_pts[n - 2],
                    swing_low_pts[n - 1],
                );
                let d12 = l2.idx.saturating_sub(l1.idx);
                let d23 = l3.idx.saturating_sub(l2.idx);
                let fresh = i >= l3.idx + SWING_RIGHT && i <= l3.idx + SWING_RIGHT + 3;
                let push_slowing = (l2.price - l3.price) <= (l1.price - l2.price) * 1.15;
                if l3.idx != last_wedge_bot_idx
                    && fresh
                    && (3..=28).contains(&d12)
                    && (3..=28).contains(&d23)
                    && l1.price > l2.price
                    && l2.price > l3.price
                    && (push_slowing || mctx.ema_dist_atr <= -1.5)
                    && c.low <= l3.price + 0.75 * atr
                    && is_plan_signal_bar_ok(c, true, atr, sens)
                {
                    last_wedge_bot_idx = l3.idx;
                    let stop = (l3.price.min(c.low) - 0.15 * atr).min(c.close - 0.25 * atr);
                    let reason = Arc::new(SignalReason {
                        title: "PA · 楔形底三推看涨反转 (Wedge Bottom)".into(),
                        context: mctx.summary(true),
                        setup: format!(
                            "连续走出三推下探波谷（{} → {} → {}），第三推下行动能趋缓/超跌远离 EMA20，空头耗尽后收强看涨反转 K 线，预期两段式十根反弹（TBTL）。",
                            format_price(l1.price),
                            format_price(l2.price),
                            format_price(l3.price)
                        ),
                        signal_bar: describe_signal_bar(c, true, atr),
                        management: format!(
                            "止损置于第三推极值 {} 下方，目标指向楔形起点/前阻力且要求盈亏比 ≥ 1.8R。",
                            format_price(stop)
                        ),
                        glossary_id: Some("wedge"),
                    });
                    raw_reversals.push(ReversalSignal {
                        kind: ReversalKind::Wedge,
                        is_long: true,
                        open_time: c.open_time,
                        anchor_price: c.low,
                        ref_level: l3.price,
                        reason: Arc::clone(&reason),
                    });
                    try_update_candidate(
                        &mut latest_candidate,
                        i,
                        c,
                        "W3",
                        true,
                        c.close,
                        stop,
                        l3.price.min(c.low),
                        Some(l1.price),
                        None,
                        false,
                        false,
                        true,
                        2,
                        atr,
                        sens,
                        &recent_swing_highs,
                        reason,
                    );
                    emitted_bull_rev = true;
                }
            }

            // 5e. 假突破反转（FBO — 阿布 80% 区间突破失败惯性原则，避开强紧通道逆势）
            if matches!(
                mctx.cycle,
                MarketCycle::TradingRange | MarketCycle::BroadChannel
            ) {
                let range = (c.high - c.low).max(1e-12);
                if !emitted_bear_rev {
                    if let Some(sh) = last_swing_high {
                        let age = i.saturating_sub(sh.idx);
                        let single_fbo = c.high > sh.price + 0.08 * atr
                            && (c.high - sh.price) <= 1.45 * atr
                            && c.close < sh.price - 0.05 * atr
                            && (c.high - c.close) / range >= 0.60;
                        let two_bar_fbo = prev.high > sh.price + 0.08 * atr
                            && prev.close > sh.price
                            && c.close < sh.price - 0.08 * atr
                            && c.close < c.open;
                        if sh.idx != last_fbo_high_idx
                            && (4..=60).contains(&age)
                            && (single_fbo || two_bar_fbo)
                            && is_plan_signal_bar_ok(c, false, atr, sens)
                        {
                            last_fbo_high_idx = sh.idx;
                            let ext_hi = if two_bar_fbo {
                                prev.high.max(c.high)
                            } else {
                                c.high
                            };
                            let stop = (ext_hi + 0.15 * atr).max(c.close + 0.25 * atr);
                            let reason = Arc::new(SignalReason {
                                title: "PA · 向上假突破反转做空 (FBO)".into(),
                                context: mctx.summary(false),
                                setup: format!(
                                    "遵循阿布 80% 惯性法则：价格刺破前高 {} 后缺乏多头跟随并迅速收回阻力下方，形成多头陷阱（Bull Trap），追高止损盘转为下行动能。",
                                    format_price(sh.price)
                                ),
                                signal_bar: describe_signal_bar(c, false, atr),
                                management: format!(
                                    "止损设于假突破极值 {} 上方，目标看回区间中轴/对侧支撑（盈亏比 ≥ 1.8R）。",
                                    format_price(stop)
                                ),
                                glossary_id: Some("failed_breakout"),
                            });
                            raw_reversals.push(ReversalSignal {
                                kind: ReversalKind::FailedBreakout,
                                is_long: false,
                                open_time: c.open_time,
                                anchor_price: c.high,
                                ref_level: sh.price,
                                reason: Arc::clone(&reason),
                            });
                            try_update_candidate(
                                &mut latest_candidate,
                                i,
                                c,
                                "FBO",
                                false,
                                c.close,
                                stop,
                                ext_hi,
                                last_swing_low.map(|l| l.price),
                                None,
                                false,
                                false,
                                true,
                                2,
                                atr,
                                sens,
                                &recent_swing_lows,
                                reason,
                            );
                        }
                    }
                }
                if !emitted_bull_rev {
                    if let Some(sl) = last_swing_low {
                        let age = i.saturating_sub(sl.idx);
                        let single_fbo = c.low < sl.price - 0.08 * atr
                            && (sl.price - c.low) <= 1.45 * atr
                            && c.close > sl.price + 0.05 * atr
                            && (c.close - c.low) / range >= 0.60;
                        let two_bar_fbo = prev.low < sl.price - 0.08 * atr
                            && prev.close < sl.price
                            && c.close > sl.price + 0.08 * atr
                            && c.close > c.open;
                        if sl.idx != last_fbo_low_idx
                            && (4..=60).contains(&age)
                            && (single_fbo || two_bar_fbo)
                            && is_plan_signal_bar_ok(c, true, atr, sens)
                        {
                            last_fbo_low_idx = sl.idx;
                            let ext_lo = if two_bar_fbo {
                                prev.low.min(c.low)
                            } else {
                                c.low
                            };
                            let stop = (ext_lo - 0.15 * atr).min(c.close - 0.25 * atr);
                            let reason = Arc::new(SignalReason {
                                title: "PA · 向下假突破反转做多 (FBO)".into(),
                                context: mctx.summary(true),
                                setup: format!(
                                    "遵循阿布 80% 惯性法则：价格刺破前低 {} 后缺乏空头跟随并迅速拉回支撑上方，形成空头陷阱（Bear Trap），诱空回补推动反抽。",
                                    format_price(sl.price)
                                ),
                                signal_bar: describe_signal_bar(c, true, atr),
                                management: format!(
                                    "止损设于假突破极值 {} 下方，目标看回区间中轴/对侧阻力（盈亏比 ≥ 1.8R）。",
                                    format_price(stop)
                                ),
                                glossary_id: Some("failed_breakout"),
                            });
                            raw_reversals.push(ReversalSignal {
                                kind: ReversalKind::FailedBreakout,
                                is_long: true,
                                open_time: c.open_time,
                                anchor_price: c.low,
                                ref_level: sl.price,
                                reason: Arc::clone(&reason),
                            });
                            try_update_candidate(
                                &mut latest_candidate,
                                i,
                                c,
                                "FBO",
                                true,
                                c.close,
                                stop,
                                ext_lo,
                                last_swing_high.map(|h| h.price),
                                None,
                                false,
                                false,
                                true,
                                2,
                                atr,
                                sens,
                                &recent_swing_highs,
                                reason,
                            );
                        }
                    }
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
                bo_reason: bo.bo_reason,
                bp_reason: None,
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
        let last_atr = atr_series[last_idx].max(1e-9);
        let last_ctx = detect_market_context(candles, &ema, last_atr, last_idx);
        for (is_bull, pending, streak) in [
            (true, pending_bull_gb, &bull_gap_streak),
            (false, pending_bear_gb, &bear_gap_streak),
        ] {
            let dir_txt = if is_bull { "多头" } else { "空头" };
            let ext_txt = if is_bull { "前高" } else { "前低" };
            if let Some(p) = pending {
                let reason = Arc::new(SignalReason {
                    title: format!("PA · 20GB 回踩观察中 ({dir_txt}·{}根)", p.streak_bars),
                    context: last_ctx.summary(is_bull),
                    setup: format!(
                        "连续 {} 根脱离 EMA20 后已首次触碰均线，正等待一根顺势收强确认 K 线触发正式 20GB 信号。",
                        p.streak_bars
                    ),
                    signal_bar: describe_signal_bar(last_bar, is_bull, last_atr),
                    management: format!(
                        "确认后第一目标优先看回测{} {}；若大幅跌破/站破 EMA20 则放弃。",
                        ext_txt,
                        format_price(p.prior_extreme)
                    ),
                    glossary_id: Some("gap_bar_20"),
                });
                final_gap_bars.push(GapBarSignal {
                    is_bull,
                    streak_bars: p.streak_bars,
                    extreme_time: p.extreme_time,
                    prior_extreme: p.prior_extreme,
                    signal_time: p.touch_time,
                    anchor_price: p.touch_anchor,
                    end_time: last_time,
                    status: GapBarStatus::Touching,
                    reason,
                });
            } else if streak.streak >= GAP_BAR_MIN_STREAK {
                let reason = Arc::new(SignalReason {
                    title: format!("PA · 20GB 强趋势蓄势中 ({dir_txt}·{}根)", streak.streak),
                    context: last_ctx.summary(is_bull),
                    setup: format!(
                        "价格已连续 {} 根 K 线悬浮在 EMA20 同侧未触碰均线，趋势动能极强；切忌逆势摸顶/抄底，耐心等待首次回踩 EMA20。",
                        streak.streak
                    ),
                    signal_bar: describe_signal_bar(last_bar, is_bull, last_atr),
                    management: format!(
                        "待首次温和回踩 EMA20 并企稳后顺势介入，目标优先测试{} {}。",
                        ext_txt,
                        format_price(streak.extreme)
                    ),
                    glossary_id: Some("gap_bar_20"),
                });
                final_gap_bars.push(GapBarSignal {
                    is_bull,
                    streak_bars: streak.streak,
                    extreme_time: streak.extreme_time,
                    prior_extreme: streak.extreme,
                    signal_time: last_time,
                    anchor_price: if is_bull { last_bar.low } else { last_bar.high },
                    end_time: last_time,
                    status: GapBarStatus::Brewing,
                    reason,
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

    if raw_reversals.len() > MAX_REVERSAL_SIGNALS {
        let drop_n = raw_reversals.len() - MAX_REVERSAL_SIGNALS;
        raw_reversals.drain(..drop_n);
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
                    let plan_reason = enrich_plan_reason(&cand, target, rr_ratio, target_reason);
                    analysis.latest_plan = Some(SignalTradePlan {
                        source: SignalPlanSource::Pa,
                        strategy_badge: pa_strategy_badge(cand.label),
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
                        reason: plan_reason,
                    });
                }
            }
        }
    }

    analysis.bar_counts = raw_counts;
    analysis.breakouts = raw_breakouts;
    analysis.gap_bars = final_gap_bars;
    analysis.reversals = raw_reversals;
    analysis
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_signal_pill(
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
) -> Option<Rect> {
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
        return None;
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
    Some(rect)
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
    selected_plan: Option<SignalPlanKey>,
    reason_open_for_plan: bool,
    pointer_pos: Option<Pos2>,
    touch_ui: bool,
    occupied: &mut HashMap<(i64, bool), usize>,
    signal_hits: &mut Vec<ChartSignalHit>,
    palette: &ThemePalette,
) {
    if !config.enabled || candles.len() < 10 {
        return;
    }

    let analysis = cache.get_or_compute(candles, config);
    if analysis.bar_counts.is_empty()
        && analysis.breakouts.is_empty()
        && analysis.gap_bars.is_empty()
        && analysis.reversals.is_empty()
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
            let is_selected = selected_plan == Some(plan.key());
            let info_hovered = is_selected
                && pointer_pos.is_some_and(|p| {
                    plan.hit_test_info_btn(p, plot_rect, transform, interval_ms, touch_ui)
                });
            draw_signal_trade_plan(
                painter,
                plot_rect,
                transform,
                interval_ms,
                plan,
                is_selected,
                is_selected && reason_open_for_plan,
                info_hovered,
                touch_ui,
                is_dark,
                palette,
            );
        }
    }

    let candle_px = (transform.time_to_x(interval_ms as f64) - transform.time_to_x(0.0)).abs();
    let hide_minor_labels = candle_px < 2.8;

    // 同一根 K 线同侧（上方/下方）多信号自动垂直错位，避免与同类及 ICT/SMC 信号重叠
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
            let pill_rect = match sig.status {
                GapBarStatus::Confirmed => {
                    let slot = next_slot(sig.signal_time, below);
                    let label = if candle_px >= 5.0 {
                        format!("20GB·{}", sig.streak_bars)
                    } else {
                        "20GB".to_string()
                    };
                    draw_signal_pill(
                        painter, x, y, below, slot, &label, base, true, is_dark, plot_rect,
                    )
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
                    )
                }
                GapBarStatus::Brewing if !hide_minor_labels => {
                    let slot = next_slot(sig.signal_time, below);
                    let label = format!("20GB蓄势·{}", sig.streak_bars);
                    draw_signal_pill(
                        painter, x, y, below, slot, &label, base, false, is_dark, plot_rect,
                    )
                }
                _ => None,
            };
            if let Some(rect) = pill_rect {
                signal_hits.push(ChartSignalHit {
                    rect,
                    is_long: sig.is_bull,
                    badge: "PA · 20GB",
                    signal_time: sig.signal_time,
                    reason: Arc::clone(&sig.reason),
                });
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
                if let Some(rect) = draw_signal_pill(
                    painter, x, y, below, slot, "BO", base, false, is_dark, plot_rect,
                ) {
                    signal_hits.push(ChartSignalHit {
                        rect,
                        is_long: bo.kind == BreakoutKind::Bull,
                        badge: "PA · BO",
                        signal_time: bo.bo_time,
                        reason: Arc::clone(&bo.bo_reason),
                    });
                }
            }

            // 回踩确认突出 BP 胶囊
            if let (Some(bp_t), Some(bp_p)) = (bo.bp_time, bo.bp_anchor) {
                if (bp_t as f64) >= t_min && (bp_t as f64) <= t_max {
                    let x = transform.time_to_x(bp_t as f64);
                    let y = transform.price_to_y(bp_p);
                    let below = bo.kind == BreakoutKind::Bull;
                    let slot = next_slot(bp_t, below);
                    if let Some(rect) = draw_signal_pill(
                        painter, x, y, below, slot, "BP", base, true, is_dark, plot_rect,
                    ) {
                        if let Some(ref reason) = bo.bp_reason {
                            signal_hits.push(ChartSignalHit {
                                rect,
                                is_long: bo.kind == BreakoutKind::Bull,
                                badge: "PA · BP",
                                signal_time: bp_t,
                                reason: Arc::clone(reason),
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. 绘制 H1 / H2 / H3 & L1 / L2 / L3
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
        if let Some(rect) = draw_signal_pill(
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
        ) {
            signal_hits.push(ChartSignalHit {
                rect,
                is_long: below,
                badge: pa_strategy_badge(label),
                signal_time: sig.open_time,
                reason: Arc::clone(&sig.reason),
            });
        }
    }

    // 4. 绘制阿布经典反转信号（MTR / DB / DT / W3 楔形 / FBO 假突破）
    if config.show_reversals {
        for sig in &analysis.reversals {
            if (sig.open_time as f64) < t_min || (sig.open_time as f64) > t_max {
                continue;
            }
            let x = transform.time_to_x(sig.open_time as f64);
            let y = transform.price_to_y(sig.anchor_price);
            let below = sig.is_long;
            let base = if sig.is_long {
                palette.bull
            } else {
                palette.bear
            };
            let slot = next_slot(sig.open_time, below);
            let label = sig.kind.label(sig.is_long);
            if let Some(rect) = draw_signal_pill(
                painter, x, y, below, slot, label, base, true, is_dark, plot_rect,
            ) {
                signal_hits.push(ChartSignalHit {
                    rect,
                    is_long: sig.is_long,
                    badge: pa_strategy_badge(label),
                    signal_time: sig.open_time,
                    reason: Arc::clone(&sig.reason),
                });
            }
        }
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
        let bo = &out.breakouts[0];
        assert_eq!(bo.kind, BreakoutKind::Bull);
        assert!((bo.level - 113.0).abs() < 1e-9);
        assert_eq!(bo.bo_time, candles[27].open_time);
        assert_eq!(bo.bp_time, Some(candles[29].open_time));
        assert!(!bo.bo_reason.setup.is_empty());
        assert!(bo
            .bp_reason
            .as_ref()
            .is_some_and(|r| !r.setup.is_empty() && !r.signal_bar.is_empty()));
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
        let dummy_reason = Arc::new(SignalReason {
            title: "测试信号".into(),
            context: "测试背景".into(),
            setup: "测试形态".into(),
            signal_bar: "测试K线".into(),
            management: "测试风控".into(),
            glossary_id: None,
        });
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
            false,
            2,
            2.0,
            PaSensitivity::Standard,
            &[],
            Arc::clone(&dummy_reason),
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
            is_reversal: false,
            quality: 1,
            opposing_swings: [0.0; 4],
            opposing_len: 0,
            reason: Arc::clone(&dummy_reason),
        };
        assert!(compute_dynamic_target(&cand_low).is_none());

        // 反转形态（如 MTR / W3）按阿布交易者方程要求 >= 1.8R：
        // 相同 1.5R 测算空间下，顺势形态允许通过，反转形态被拒绝
        let mut cand_rev_low = PlanCandidate {
            idx: 10,
            label: "MTR",
            is_long: true,
            entry: 102.0,
            stop: 100.0,
            pb_extreme: 102.0,
            ref_extreme: Some(103.5), // 等距 mm = 105.0 -> 恰好 1.5R
            bo_level: None,
            is_gap_bar: false,
            is_breakout_pb: false,
            is_reversal: true,
            quality: 2,
            opposing_swings: [0.0; 4],
            opposing_len: 0,
            reason: dummy_reason,
        };
        assert!(compute_dynamic_target(&cand_rev_low).is_none());
        cand_rev_low.is_reversal = false;
        assert!(compute_dynamic_target(&cand_rev_low).is_some());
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
        let sig = &out.gap_bars[0];
        assert!(sig.is_bull);
        assert_eq!(sig.status, GapBarStatus::Confirmed);
        assert_eq!(sig.streak_bars, 23);
        assert_eq!(sig.signal_time, candles[43].open_time);
        assert!((sig.prior_extreme - prior_high).abs() < 1e-9);
        assert!(!sig.reason.setup.is_empty());
        assert_eq!(sig.reason.glossary_id, Some("gap_bar_20"));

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
        let sig = &out.gap_bars[0];
        assert!(!sig.is_bull);
        assert_eq!(sig.status, GapBarStatus::Confirmed);
        assert_eq!(sig.streak_bars, 22);
        assert_eq!(sig.signal_time, candles[41].open_time);
        assert!((sig.prior_extreme - prior_low).abs() < 1e-9);
        assert!(!sig.reason.setup.is_empty());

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

    #[test]
    fn test_detect_h3_wedge_flag_and_signal_reasons_populated() {
        // 前 26 根多头趋势
        let mut candles: Vec<Candle> = (0..26)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.2;
                c(i, base, base + 1.4, base - 0.3, base + 1.1)
            })
            .collect();
        // 第一腿回调 -> H1 @ 28
        candles.push(c(26, 131.0, 131.1, 129.4, 129.6));
        candles.push(c(27, 129.6, 129.8, 128.5, 128.8));
        candles.push(c(28, 128.8, 130.3, 128.7, 130.1));
        // 第二腿回调（与第一腿低点近似双底牛旗）-> H2 @ 30
        candles.push(c(29, 130.1, 130.2, 128.4, 128.7));
        candles.push(c(30, 128.7, 130.8, 128.6, 130.5));
        // 第三腿回调 -> H3 楔形牛旗 @ 32
        candles.push(c(31, 130.5, 130.6, 128.0, 128.4));
        candles.push(c(32, 128.4, 131.2, 128.3, 131.0));

        let cfg = PriceActionConfig {
            enabled: true,
            ema_filter: true,
            show_h1_l1: true,
            show_h2_l2: true,
            show_bo_bp: false,
            show_gap_bar: false,
            show_reversals: false,
            show_trade_plan: true,
            ..Default::default()
        };
        let out = detect_price_action(&candles, &cfg);
        assert!(
            out.bar_counts
                .iter()
                .any(|s| s.kind == BarCountKind::H3 && s.open_time == candles[32].open_time),
            "expected H3 wedge bull flag at bar 32, got {:?}",
            out.bar_counts
        );
        for sig in &out.bar_counts {
            assert!(!sig.reason.title.is_empty());
            assert!(!sig.reason.context.is_empty());
            assert!(!sig.reason.setup.is_empty());
            assert!(!sig.reason.signal_bar.is_empty());
            assert!(!sig.reason.management.is_empty());
        }
        if let Some(plan) = out.latest_plan {
            assert!(!plan.reason.title.is_empty());
            assert!(!plan.reason.management.is_empty());
        }
    }

    #[test]
    fn test_barbwire_detected_and_blocks_low_prob_plans() {
        let mut candles: Vec<Candle> = (0..22)
            .map(|i| {
                let offset = if i % 2 == 0 { 0.3 } else { -0.3 };
                c(i, 110.0 + offset, 111.0, 109.0, 110.0 - offset)
            })
            .collect();
        // 紧贴 EMA20 的连续 5 根高度重叠十字星/内包线（典型阿布铁丝网）
        candles.push(c(22, 110.0, 110.8, 109.3, 110.1));
        candles.push(c(23, 110.1, 110.7, 109.4, 110.0));
        candles.push(c(24, 110.0, 110.6, 109.5, 110.1));
        candles.push(c(25, 110.1, 110.7, 109.4, 110.0));
        candles.push(c(26, 110.0, 110.6, 109.5, 110.1));

        let atr = compute_atr_series(&candles);
        let ema = compute_ema(&candles, EMA_PERIOD);
        assert!(is_barbwire_at(&candles, &ema, atr[26].max(1e-9), 26));
    }

    #[test]
    fn test_detect_bull_mtr_and_fbo_reversals_with_reasons() {
        // 1. 构造空头趋势 -> 强阳突破 EMA20 -> 回测前低形成多头 MTR/DB 反转
        let mut candles: Vec<Candle> = (0..24)
            .map(|i| {
                let base = 200.0 - i as f64 * 1.5;
                c(i, base, base + 0.5, base - 1.8, base - 1.4)
            })
            .collect();
        // 24: 波段最低点 161.0
        candles.push(c(24, 164.0, 164.2, 161.0, 162.5));
        // 25-26: 右侧抬高确认 24 为 Swing Low
        candles.push(c(25, 162.5, 165.5, 162.2, 165.0));
        candles.push(c(26, 165.0, 168.5, 164.8, 168.0));
        // 27-28: 强阳线站上 EMA20，开启 bull_mtr_watch
        candles.push(c(27, 168.0, 174.5, 167.8, 174.0));
        candles.push(c(28, 174.0, 179.0, 173.5, 178.2));
        // 29-30: 空头二次回测前低 161.0 附近
        candles.push(c(29, 178.2, 178.4, 169.0, 169.5));
        candles.push(c(30, 169.5, 170.0, 163.0, 164.0));
        // 31: 拒绝新低并在前低附近收强看涨反转阳线 -> 触发 HL MTR / DB
        candles.push(c(31, 163.2, 168.0, 161.8, 167.6));

        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: false,
            show_reversals: true,
            show_trade_plan: true,
            ..Default::default()
        };
        let out = detect_price_action(&candles, &cfg);
        let mtr = out
            .reversals
            .iter()
            .find(|r| {
                r.is_long && matches!(r.kind, ReversalKind::Mtr | ReversalKind::DoubleExtreme)
            })
            .unwrap_or_else(|| panic!("expected bull MTR/DB reversal, got {:?}", out.reversals));
        assert!(!mtr.reason.title.is_empty());
        assert!(!mtr.reason.setup.is_empty());
        assert!(mtr.reason.glossary_id.is_some());

        // 2. 构造震荡区间前高假突破（FBO 做空）
        let mut range_bars: Vec<Candle> = (0..22)
            .map(|i| {
                let wave = if i % 4 < 2 { 100.0 } else { 102.0 };
                c(i, wave, wave + 1.5, wave - 1.5, wave + 0.3)
            })
            .collect();
        // 22: 清晰区间高点 106.0
        range_bars.push(c(22, 103.0, 106.0, 102.5, 105.2));
        // 23-26: 右侧回落区间内（确认 idx 22 为 Swing High）
        range_bars.push(c(23, 105.2, 105.4, 102.0, 102.4));
        range_bars.push(c(24, 102.4, 103.2, 100.5, 101.2));
        range_bars.push(c(25, 101.2, 103.6, 100.8, 103.0));
        range_bars.push(c(26, 103.0, 105.0, 102.6, 104.8));
        // 27: 向上刺破前高 106.0 至 107.2 后迅速收阴跌回 104.2 -> 触发 FBO 做空
        range_bars.push(c(27, 104.8, 107.2, 103.8, 104.1));

        let out_fbo = detect_price_action(&range_bars, &cfg);
        let fbo = out_fbo
            .reversals
            .iter()
            .find(|r| !r.is_long && r.kind == ReversalKind::FailedBreakout)
            .unwrap_or_else(|| panic!("expected bear FBO reversal, got {:?}", out_fbo.reversals));
        assert_eq!(fbo.reason.glossary_id, Some("failed_breakout"));
        assert!(!fbo.reason.setup.is_empty());
    }

    #[test]
    fn test_detect_wedge_top_reversal_with_reason() {
        let mut candles: Vec<Candle> = (0..18)
            .map(|i| {
                let base = 100.0 + i as f64 * 0.4;
                c(i, base, base + 1.0, base - 0.6, base + 0.5)
            })
            .collect();
        // Push 1: Swing High @ 18 (112.0)
        candles.push(c(18, 108.0, 112.0, 107.8, 111.2));
        candles.push(c(19, 111.2, 111.4, 109.2, 109.6));
        candles.push(c(20, 109.6, 110.2, 108.8, 109.5));
        candles.push(c(21, 109.5, 111.5, 109.2, 111.2));
        // Push 2: Swing High @ 22 (116.0, +4.0)
        candles.push(c(22, 111.2, 116.0, 111.0, 115.2));
        candles.push(c(23, 115.2, 115.4, 113.0, 113.4));
        candles.push(c(24, 113.4, 114.0, 112.6, 113.2));
        candles.push(c(25, 113.2, 115.6, 113.0, 115.3));
        // Push 3: Swing High @ 26 (118.5, +2.5 动能趋缓)
        candles.push(c(26, 115.3, 118.5, 115.0, 117.6));
        candles.push(c(27, 117.6, 118.2, 116.2, 116.5));
        // 28: 确认 h3 为 Swing High，并在第三推极值附近收强看跌反转阴线 -> 触发 W3
        candles.push(c(28, 117.8, 118.1, 114.8, 115.0));

        let cfg = PriceActionConfig {
            enabled: true,
            show_h1_l1: false,
            show_h2_l2: false,
            show_bo_bp: false,
            show_gap_bar: false,
            show_reversals: true,
            show_trade_plan: true,
            ..Default::default()
        };
        let out = detect_price_action(&candles, &cfg);
        let wedge = out
            .reversals
            .iter()
            .find(|r| !r.is_long && r.kind == ReversalKind::Wedge)
            .unwrap_or_else(|| panic!("expected Wedge Top reversal, got {:?}", out.reversals));
        assert_eq!(wedge.reason.glossary_id, Some("wedge"));
        assert!(!wedge.reason.setup.is_empty());
    }
}
