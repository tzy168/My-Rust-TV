use crate::chart::fvg::{
    scan_fvgs_all, FvgConfig, FvgMitigationMode, FvgThresholdMode, FvgZone, FvgZoneKind,
};
use crate::chart::price_action::{draw_signal_pill, ChartSignalHit};
use crate::chart::render::draw_dashed_segment;
use crate::chart::trade_plan::{
    draw_signal_trade_plan, SignalPlanKey, SignalPlanSource, SignalReason, SignalTradePlan,
    TradePlanStatus,
};
use crate::model::{format_price, Candle};
use crate::theme::ThemePalette;
use crate::transform::ChartTransform;
use egui::{Color32, FontId, Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

const ATR_PERIOD: usize = 14;
const SWING_LEFT: usize = 4;
const SWING_RIGHT: usize = 2;
const INTERNAL_LEFT: usize = 2;
const INTERNAL_RIGHT: usize = 2;
const MAX_LIQUIDITY_POOL: usize = 14;
const MAX_SWEEP_LOOKBACK: usize = 120;
const MAX_SWEEP_TO_SHIFT_BARS: usize = 16;
const MAX_2022_WAIT_BARS: usize = 24;
const MAX_IFVG_RETEST_BARS: usize = 10;
const MAX_ACTIVE_PLAN_AGE: usize = 35;
const MAX_CLOSED_PLAN_AGE: usize = 12;
const MIN_DOL_RR: f64 = 1.5;
const MAX_DOL_RR: f64 = 4.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SmcSensitivity {
    Relaxed,
    #[default]
    Standard,
    Strict,
}

impl SmcSensitivity {
    fn sweep_min_wick_atr(self) -> f64 {
        match self {
            Self::Relaxed => 0.03,
            Self::Standard => 0.06,
            Self::Strict => 0.12,
        }
    }

    fn sweep_max_depth_atr(self) -> f64 {
        match self {
            Self::Relaxed => 2.2,
            Self::Standard => 1.75,
            Self::Strict => 1.35,
        }
    }

    fn bos_close_atr_mult(self) -> f64 {
        match self {
            Self::Relaxed => 0.05,
            Self::Standard => 0.12,
            Self::Strict => 0.22,
        }
    }

    fn fvg_touch_tol_atr(self) -> f64 {
        match self {
            Self::Relaxed => 0.12,
            Self::Standard => 0.05,
            Self::Strict => 0.0,
        }
    }

    fn pd_margin(self) -> f64 {
        match self {
            Self::Relaxed => 0.08,
            Self::Standard => 0.0,
            Self::Strict => -0.05,
        }
    }

    fn confirm_close_pos(self) -> f64 {
        match self {
            Self::Relaxed => 0.48,
            Self::Standard => 0.55,
            Self::Strict => 0.62,
        }
    }

    fn max_risk_atr(self) -> f64 {
        match self {
            Self::Relaxed => 4.8,
            Self::Standard => 3.8,
            Self::Strict => 3.0,
        }
    }

    fn max_bar_atr(self) -> f64 {
        match self {
            Self::Relaxed => 3.6,
            Self::Standard => 3.0,
            Self::Strict => 2.4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmcConfig {
    pub enabled: bool,
    pub show_structure: bool,
    pub show_sweep: bool,
    pub show_ict_2022: bool,
    pub show_ifvg_reversal: bool,
    pub show_trade_plan: bool,
    pub premium_discount_filter: bool,
    pub killzone_filter: bool,
    pub sensitivity: SmcSensitivity,
    pub max_structures: usize,
    pub max_signals: usize,
}

impl Default for SmcConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_structure: true,
            show_sweep: true,
            show_ict_2022: true,
            show_ifvg_reversal: true,
            show_trade_plan: true,
            premium_discount_filter: true,
            killzone_filter: false,
            sensitivity: SmcSensitivity::Standard,
            max_structures: 8,
            max_signals: 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureKind {
    BullBos,
    BearBos,
    BullMss,
    BearMss,
}

impl StructureKind {
    pub fn is_bull(self) -> bool {
        matches!(self, Self::BullBos | Self::BullMss)
    }

    pub fn is_mss(self) -> bool {
        matches!(self, Self::BullMss | Self::BearMss)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BullBos | Self::BearBos => "BOS",
            Self::BullMss | Self::BearMss => "MSS",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StructureBreak {
    pub kind: StructureKind,
    pub level: f64,
    pub pivot_time: i64,
    pub break_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiquiditySweep {
    pub is_bull: bool,
    pub level: f64,
    pub pivot_time: i64,
    pub sweep_time: i64,
    pub extreme_price: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmcSignalKind {
    /// ICT 2022 模型：Liquidity Sweep → MSS + 位移 FVG → 回踩 FVG 确认
    Ict2022,
    /// Sweep + IFVG 反转买/卖点（复用 FVG/IFVG 反转逻辑）
    IfvgReversal,
    /// 同根共振（2022 + IFVG）
    Confluence,
}

impl SmcSignalKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ict2022 => "2022",
            Self::IfvgReversal => "IFVG",
            Self::Confluence => "2022+IFVG",
        }
    }

    pub fn strategy_badge(self) -> &'static str {
        match self {
            Self::Ict2022 => "ICT · 2022",
            Self::IfvgReversal => "ICT · IFVG",
            Self::Confluence => "ICT · 共振",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmcSignal {
    pub kind: SmcSignalKind,
    pub is_long: bool,
    pub open_time: i64,
    pub anchor_price: f64,
    pub reason: Arc<SignalReason>,
}

#[derive(Debug, Default, Clone)]
pub struct SmcAnalysis {
    pub structures: Vec<StructureBreak>,
    pub sweeps: Vec<LiquiditySweep>,
    pub signals: Vec<SmcSignal>,
    pub latest_plan: Option<SignalTradePlan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SmcCacheKey {
    len: usize,
    first_time: i64,
    last_time: i64,
    last_open: u64,
    last_high: u64,
    last_low: u64,
    last_close: u64,
    smc: SmcConfig,
    fvg_mitigation: FvgMitigationMode,
    fvg_threshold: FvgThresholdMode,
}

#[derive(Default)]
pub struct SmcCache {
    key: Option<SmcCacheKey>,
    analysis: SmcAnalysis,
}

impl SmcCache {
    pub fn get_or_compute(
        &mut self,
        candles: &[Candle],
        smc_config: &SmcConfig,
        fvg_config: &FvgConfig,
    ) -> &SmcAnalysis {
        let Some((first, last)) = candles.first().zip(candles.last()) else {
            self.key = None;
            self.analysis.structures.clear();
            self.analysis.sweeps.clear();
            self.analysis.signals.clear();
            self.analysis.latest_plan = None;
            return &self.analysis;
        };
        let next_key = SmcCacheKey {
            len: candles.len(),
            first_time: first.open_time,
            last_time: last.open_time,
            last_open: last.open.to_bits(),
            last_high: last.high.to_bits(),
            last_low: last.low.to_bits(),
            last_close: last.close.to_bits(),
            smc: *smc_config,
            fvg_mitigation: fvg_config.mitigation_mode,
            fvg_threshold: fvg_config.threshold,
        };
        if self.key != Some(next_key) {
            self.analysis = detect_smc(candles, smc_config, fvg_config);
            self.key = Some(next_key);
        }
        &self.analysis
    }
}

#[derive(Debug, Clone, Copy)]
struct SwingPoint {
    idx: usize,
    time: i64,
    price: f64,
    consumed: bool,
}

#[derive(Debug, Clone, Copy)]
struct PendingSweep {
    sweep_idx: usize,
    sweep_time: i64,
    extreme: f64,
    expire_idx: usize,
}

#[derive(Debug, Clone, Copy)]
struct PendingMssFvg {
    sweep_idx: usize,
    sweep_time: i64,
    sweep_extreme: f64,
    leg_peak: f64,
    deadline_idx: usize,
}

#[derive(Debug, Clone, Copy)]
struct Pending2022 {
    sweep_time: i64,
    sweep_extreme: f64,
    leg_peak: f64,
    fvg_top: f64,
    fvg_bottom: f64,
    touched: bool,
    pb_extreme: f64,
    expire_idx: usize,
}

#[derive(Debug, Clone, Copy)]
struct PendingIfvg {
    sweep_time: i64,
    sweep_extreme: f64,
    ifvg_top: f64,
    ifvg_bottom: f64,
    touched: bool,
    pb_extreme: f64,
    expire_idx: usize,
}

#[derive(Debug, Clone)]
struct SmcPlanCandidate {
    idx: usize,
    kind: SmcSignalKind,
    is_long: bool,
    entry: f64,
    stop: f64,
    leg_span: f64,
    quality: u8,
    dol_swings: [f64; 4],
    dol_swings_len: usize,
    dol_fvgs: [f64; 4],
    dol_fvgs_len: usize,
    reason: Arc<SignalReason>,
}

/// 判断毫秒 UTC 时间戳是否落在 ICT Killzone（伦敦盘 / 纽约上午 / 纽约下午含 Silver Bullet 窗口）
pub fn is_in_killzone(ts_ms: i64) -> bool {
    let mins = (ts_ms.div_euclid(60_000)).rem_euclid(1440);
    // 伦敦盘 07:00-10:00 UTC | 纽约上午 12:00-15:30 UTC | 纽约下午 18:00-20:30 UTC
    (420..600).contains(&mins) || (720..930).contains(&mins) || (1080..1230).contains(&mins)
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

fn push_pool(pool: &mut Vec<SwingPoint>, sp: SwingPoint) {
    pool.push(sp);
    if pool.len() > MAX_LIQUIDITY_POOL {
        pool.remove(0);
    }
}

fn is_confirm_candle(c: Candle, is_long: bool, atr: f64, sens: SmcSensitivity) -> bool {
    let range = (c.high - c.low).max(1e-12);
    if range > atr * sens.max_bar_atr() {
        return false;
    }
    let (same_dir, close_pos) = if is_long {
        (c.close > c.open, (c.close - c.low) / range)
    } else {
        (c.close < c.open, (c.high - c.close) / range)
    };
    let strong_body = same_dir && close_pos >= sens.confirm_close_pos();
    let pin_rejection = close_pos >= 0.64 && range >= 0.35 * atr;
    strong_body || pin_rejection
}

fn is_strong_ifvg_displacement(c: Candle, is_long: bool, atr: f64, sens: SmcSensitivity) -> bool {
    let range = (c.high - c.low).max(1e-12);
    if range > atr * sens.max_bar_atr() {
        return false;
    }
    let (body, close_pos) = if is_long {
        (c.close - c.open, (c.close - c.low) / range)
    } else {
        (c.open - c.close, (c.high - c.close) / range)
    };
    body > 0.0
        && body >= atr * 0.42
        && (body / range) >= 0.48
        && close_pos >= sens.confirm_close_pos()
}

fn capture_nearest_ahead(
    values: impl Iterator<Item = f64>,
    entry: f64,
    is_long: bool,
) -> ([f64; 4], usize) {
    let mut out = [0.0_f64; 4];
    let mut len = 0usize;
    for p in values {
        let ahead = if is_long { p > entry } else { p < entry };
        if !ahead {
            continue;
        }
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

fn compute_dol_target(cand: &SmcPlanCandidate) -> Option<(f64, f64, &'static str)> {
    let risk = (cand.entry - cand.stop).abs();
    if risk <= 1e-9 {
        return None;
    }
    let dir = if cand.is_long { 1.0 } else { -1.0 };
    let rr_of = |price: f64| -> Option<f64> {
        let dist = (price - cand.entry) * dir;
        (dist > 1e-9).then_some(dist / risk)
    };
    let swing_reason = if cand.is_long {
        "DOL前高"
    } else {
        "DOL前低"
    };

    // 1. 优先选择对侧未扫荡的外部流动性池（BSL / SSL）
    if let Some((p, rr)) = cand.dol_swings[..cand.dol_swings_len]
        .iter()
        .copied()
        .find_map(|p| {
            let rr = rr_of(p)?;
            (MIN_DOL_RR..=MAX_DOL_RR).contains(&rr).then_some((p, rr))
        })
    {
        return Some((p, rr, swing_reason));
    }

    // 2. 次选对侧未回补 FVG 边缘作为流动性磁铁
    if let Some((p, rr)) = cand.dol_fvgs[..cand.dol_fvgs_len]
        .iter()
        .copied()
        .find_map(|p| {
            let rr = rr_of(p)?;
            (MIN_DOL_RR..=MAX_DOL_RR).contains(&rr).then_some((p, rr))
        })
    {
        return Some((p, rr, "DOL缺口"));
    }

    // 3. 若最近对侧流动性偏远（> MAX_DOL_RR），则按封顶 4.0R 保护盈亏比
    if let Some(p) = cand.dol_swings[..cand.dol_swings_len].first().copied() {
        if rr_of(p).is_some_and(|r| r > MAX_DOL_RR) {
            return Some((cand.entry + dir * risk * 4.0, 4.0, swing_reason));
        }
    }

    // 4. 兜底使用位移腿等距测算目标（要求至少达到 MIN_DOL_RR）
    let mm_target = cand.entry + dir * cand.leg_span.max(risk * 2.0);
    let mm_rr = rr_of(mm_target)?;
    if mm_rr >= MIN_DOL_RR {
        let capped_rr = mm_rr.min(4.0);
        Some((cand.entry + dir * risk * capped_rr, capped_rr, "DOL等距"))
    } else {
        None
    }
}

fn describe_smc_confirm_bar(c: Candle, is_long: bool, atr: f64) -> String {
    let range = (c.high - c.low).max(1e-12);
    let body_pct = (((c.close - c.open).abs() / range) * 100.0).round() as u32;
    let close_pos = if is_long {
        ((c.close - c.low) / range * 100.0).round() as u32
    } else {
        ((c.high - c.close) / range * 100.0).round() as u32
    };
    let dir_txt = if is_long { "看涨" } else { "看跌" };
    format!(
        "{dir_txt}确认 K 线（实体占比 {body_pct}%，收盘位于优势侧 {close_pos}% 处，振幅 {:.1}×ATR）。",
        range / atr.max(1e-9)
    )
}

#[allow(clippy::too_many_arguments)]
fn build_smc_reason(
    kind: SmcSignalKind,
    is_long: bool,
    c: Candle,
    atr: f64,
    sweep_extreme: f64,
    zone_low: f64,
    zone_high: f64,
    stop: f64,
    pd_ok_label: &'static str,
    in_kz: bool,
) -> Arc<SignalReason> {
    let dir_txt = if is_long { "做多" } else { "做空" };
    let sweep_txt = if is_long {
        "卖方流动性 SSL"
    } else {
        "买方流动性 BSL"
    };
    let kz_txt = if in_kz {
        "处于 ICT Killzone 活跃时段"
    } else {
        "常规交易时段"
    };
    let (title, setup, management) = match kind {
        SmcSignalKind::Ict2022 => (
            format!("ICT · 2022 模型{dir_txt}"),
            format!(
                "先扫荡{sweep_txt}（极值 {}），随后强势位移触发 MSS 并留下 FVG [{} - {}]，回踩 FVG 后收出确认 K 线。",
                format_price(sweep_extreme),
                format_price(zone_low),
                format_price(zone_high)
            ),
            format!(
                "结构止损设于回踩/FVG 边界 {}，目标优先锁定对侧未扫荡流动性（DOL）。",
                format_price(stop)
            ),
        ),
        SmcSignalKind::IfvgReversal | SmcSignalKind::Confluence => (
            format!("ICT · IFVG 反转{dir_txt}"),
            format!(
                "扫荡{sweep_txt}（极值 {}）后反向位移穿透原 FVG [{} - {}] 完成极性翻转（IFVG），多空主导权切换。",
                format_price(sweep_extreme),
                format_price(zone_low),
                format_price(zone_high)
            ),
            format!(
                "结构止损锚定 IFVG/扫荡极值 {}，目标优先指向对侧外部流动性（DOL）。",
                format_price(stop)
            ),
        ),
    };
    Arc::new(SignalReason {
        title,
        context: format!("{pd_ok_label}；{kz_txt}。"),
        setup,
        signal_bar: describe_smc_confirm_bar(c, is_long, atr),
        management,
        glossary_id: None,
    })
}

fn enrich_smc_plan_reason(
    cand: &SmcPlanCandidate,
    target: f64,
    rr_ratio: f64,
    target_reason: &'static str,
) -> Arc<SignalReason> {
    let base = &cand.reason;
    let sl_pct = ((cand.entry - cand.stop).abs() / cand.entry.max(1e-9)) * 100.0;
    let tp_pct = ((target - cand.entry).abs() / cand.entry.max(1e-9)) * 100.0;
    let dir_txt = if cand.is_long { "做多" } else { "做空" };
    let title = if cand.kind == SmcSignalKind::Confluence {
        format!("ICT · 2022 + IFVG 双模型共振{dir_txt}")
    } else {
        base.title.clone()
    };
    Arc::new(SignalReason {
        title,
        context: base.context.clone(),
        setup: base.setup.clone(),
        signal_bar: base.signal_bar.clone(),
        management: format!(
            "参考入场 {}，结构止损 {}（-{:.2}%），目标锚定「{}」{}（+{:.2}%），动态盈亏比 {:.1}R。",
            format_price(cand.entry),
            format_price(cand.stop),
            sl_pct,
            target_reason,
            format_price(target),
            tp_pct,
            rr_ratio
        ),
        glossary_id: base.glossary_id,
    })
}

#[allow(clippy::too_many_arguments)]
fn record_signal_and_candidate(
    signals: &mut Vec<SmcSignal>,
    latest_candidate: &mut Option<SmcPlanCandidate>,
    idx: usize,
    c: Candle,
    kind: SmcSignalKind,
    is_long: bool,
    stop: f64,
    leg_span: f64,
    atr: f64,
    sens: SmcSensitivity,
    opposing_pool: &[SwingPoint],
    active_zones: &[FvgZone],
    reason: Arc<SignalReason>,
) {
    // 合并同根同向的 2022 + IFVG 共振信号
    let (merged_kind, merged_reason) = if let Some(last) = signals
        .last_mut()
        .filter(|s| s.open_time == c.open_time && s.is_long == is_long)
    {
        if last.kind != kind {
            last.kind = SmcSignalKind::Confluence;
            let dir_txt = if is_long { "做多" } else { "做空" };
            let combined = Arc::new(SignalReason {
                title: format!("ICT · 2022 + IFVG 双模型共振{dir_txt}"),
                context: last.reason.context.clone(),
                setup: format!("{} 同时满足：{}", last.reason.setup, reason.setup),
                signal_bar: reason.signal_bar.clone(),
                management: reason.management.clone(),
                glossary_id: None,
            });
            last.reason = Arc::clone(&combined);
            (last.kind, combined)
        } else {
            (last.kind, Arc::clone(&last.reason))
        }
    } else {
        signals.push(SmcSignal {
            kind,
            is_long,
            open_time: c.open_time,
            anchor_price: if is_long { c.low } else { c.high },
            reason: Arc::clone(&reason),
        });
        (kind, reason)
    };

    let entry = c.close;
    let risk = (entry - stop).abs();
    if risk <= 1e-9 || risk > atr * sens.max_risk_atr() {
        return;
    }

    let (dol_swings, dol_swings_len) = capture_nearest_ahead(
        opposing_pool
            .iter()
            .filter(|sp| !sp.consumed)
            .map(|sp| sp.price),
        entry,
        is_long,
    );
    let (dol_fvgs, dol_fvgs_len) = capture_nearest_ahead(
        active_zones.iter().filter_map(|z| {
            if is_long && z.kind == FvgZoneKind::BearFvg {
                Some(z.bottom)
            } else if !is_long && z.kind == FvgZoneKind::BullFvg {
                Some(z.top)
            } else {
                None
            }
        }),
        entry,
        is_long,
    );

    let quality = if merged_kind == SmcSignalKind::Confluence {
        3
    } else {
        2
    };

    let mut cand = SmcPlanCandidate {
        idx,
        kind: merged_kind,
        is_long,
        entry,
        stop,
        leg_span,
        quality,
        dol_swings,
        dol_swings_len,
        dol_fvgs,
        dol_fvgs_len,
        reason: merged_reason,
    };

    if let Some(prev) = latest_candidate
        .as_ref()
        .filter(|p| p.idx == idx && p.is_long == is_long)
    {
        let tighter_stop = if is_long {
            cand.stop.max(prev.stop).min(entry - 0.25 * atr)
        } else {
            cand.stop.min(prev.stop).max(entry + 0.25 * atr)
        };
        cand.stop = tighter_stop;
        cand.quality = 3;
    }

    if compute_dol_target(&cand).is_some() {
        *latest_candidate = Some(cand);
    }
}

/// 扫描 K 线序列，因果识别 ICT / SMC 核心结构与高确定性买卖点：
/// - 结构层：BOS（结构突破）、MSS（市场结构转变）、Liquidity Sweep（流动性扫荡）
/// - 买/卖点模型 1：ICT 2022（Sweep → MSS + 位移 FVG → 回踩 FVG 确认）
/// - 买/卖点模型 2：Sweep + IFVG 反转（复用 FVG/IFVG 极性翻转状态机）
/// - 动态 DOL 交易计划（自动锁定对侧外部流动性 / 未回补 FVG 目标位）
pub fn detect_smc(candles: &[Candle], config: &SmcConfig, fvg_config: &FvgConfig) -> SmcAnalysis {
    let mut analysis = SmcAnalysis::default();
    if candles.len() < 12 {
        return analysis;
    }

    let atr_series = compute_atr_series(candles);
    let sens = config.sensitivity;
    let all_zones = scan_fvgs_all(
        candles,
        fvg_config.mitigation_mode,
        fvg_config.threshold,
        true,
    );

    // 按 created_idx 分桶索引，保持主扫描 O(N) 且严格因果
    let mut zones_by_bar: Vec<Vec<usize>> = vec![Vec::new(); candles.len()];
    for (zi, z) in all_zones.iter().enumerate() {
        if z.created_idx < candles.len() {
            zones_by_bar[z.created_idx].push(zi);
        }
    }

    let mut bsl_pool: Vec<SwingPoint> = Vec::with_capacity(MAX_LIQUIDITY_POOL);
    let mut ssl_pool: Vec<SwingPoint> = Vec::with_capacity(MAX_LIQUIDITY_POOL);
    let mut latest_sh: Option<SwingPoint> = None;
    let mut latest_sl: Option<SwingPoint> = None;
    let mut internal_sh: Option<SwingPoint> = None;
    let mut internal_sl: Option<SwingPoint> = None;
    let mut market_bias: Option<bool> = None;

    let mut active_bull_fvgs: Vec<FvgZone> = Vec::new();
    let mut active_bear_fvgs: Vec<FvgZone> = Vec::new();

    let mut pending_bull_sweep: Option<PendingSweep> = None;
    let mut pending_bear_sweep: Option<PendingSweep> = None;
    let mut pending_bull_mss_fvg: Option<PendingMssFvg> = None;
    let mut pending_bear_mss_fvg: Option<PendingMssFvg> = None;
    let mut pending_bull_2022: Option<Pending2022> = None;
    let mut pending_bear_2022: Option<Pending2022> = None;
    let mut pending_bull_ifvg: Option<PendingIfvg> = None;
    let mut pending_bear_ifvg: Option<PendingIfvg> = None;

    let mut raw_structures: Vec<StructureBreak> = Vec::new();
    let mut raw_sweeps: Vec<LiquiditySweep> = Vec::new();
    let mut raw_signals: Vec<SmcSignal> = Vec::new();
    let mut latest_candidate: Option<SmcPlanCandidate> = None;

    let sweep_min_wick = sens.sweep_min_wick_atr();
    let sweep_max_depth = sens.sweep_max_depth_atr();
    let bos_close_mult = sens.bos_close_atr_mult();
    let touch_tol = sens.fvg_touch_tol_atr();

    for i in 1..candles.len() {
        let c = candles[i];
        let prev = candles[i - 1];
        let atr = atr_series[i].max(1e-9);

        // 清理已过期挂起状态
        if pending_bull_sweep.is_some_and(|s| i > s.expire_idx) {
            pending_bull_sweep = None;
        }
        if pending_bear_sweep.is_some_and(|s| i > s.expire_idx) {
            pending_bear_sweep = None;
        }

        // 推进活跃 FVG 集合（剔除在本根之前已完全失效的 FVG）
        active_bull_fvgs.retain(|z| !(z.filled && z.end_idx < i));
        active_bear_fvgs.retain(|z| !(z.filled && z.end_idx < i));

        // ------------------------------------------------------------------
        // 1. 因果 Swing High / Swing Low 提取
        //    - 外部结构（左 4 + 右 2）：流动性池 BSL/SSL、DOL 目标与 BOS
        //    - 内部结构（左 2 + 右 2）：流动性扫荡后的快速 MSS 结构转变确认
        // ------------------------------------------------------------------
        if i >= INTERNAL_LEFT + INTERNAL_RIGHT {
            let p = i - INTERNAL_RIGHT;
            let pc = candles[p];
            let is_ish = (p - INTERNAL_LEFT..p).all(|k| pc.high > candles[k].high)
                && (p + 1..=i).all(|k| pc.high >= candles[k].high);
            if is_ish {
                internal_sh = Some(SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.high,
                    consumed: false,
                });
            }
            let is_isl = (p - INTERNAL_LEFT..p).all(|k| pc.low < candles[k].low)
                && (p + 1..=i).all(|k| pc.low <= candles[k].low);
            if is_isl {
                internal_sl = Some(SwingPoint {
                    idx: p,
                    time: pc.open_time,
                    price: pc.low,
                    consumed: false,
                });
            }
        }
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
                latest_sh = Some(sp);
                push_pool(&mut bsl_pool, sp);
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
                latest_sl = Some(sp);
                push_pool(&mut ssl_pool, sp);
            }
        }

        // ------------------------------------------------------------------
        // 2. 注入本根新闭合的 FVG，并记录本根新翻转的 IFVG
        // ------------------------------------------------------------------
        let mut new_bull_ifvgs: Vec<FvgZone> = Vec::new();
        let mut new_bear_ifvgs: Vec<FvgZone> = Vec::new();
        for &zi in &zones_by_bar[i] {
            let z = all_zones[zi];
            match z.kind {
                FvgZoneKind::BullFvg => active_bull_fvgs.push(z),
                FvgZoneKind::BearFvg => active_bear_fvgs.push(z),
                FvgZoneKind::BullIfvg => new_bull_ifvgs.push(z),
                FvgZoneKind::BearIfvg => new_bear_ifvgs.push(z),
            }
        }

        // ------------------------------------------------------------------
        // 3. 流动性扫荡（Liquidity Sweep）检测
        // ------------------------------------------------------------------
        // 3a. 扫低收回（SSL Sweep -> 潜在看涨反转）
        let mut bull_sweep_hit: Option<(usize, f64)> = None;
        for idx in (0..ssl_pool.len()).rev() {
            let sp = ssl_pool[idx];
            if sp.consumed {
                continue;
            }
            let age = i.saturating_sub(sp.idx);
            if !(3..=MAX_SWEEP_LOOKBACK).contains(&age) {
                continue;
            }
            let single_sweep = c.low < sp.price - sweep_min_wick * atr
                && (sp.price - c.low) <= sweep_max_depth * atr
                && c.close > sp.price
                && c.open.min(c.close) >= sp.price - 0.18 * atr;
            let two_bar_sweep = prev.low < sp.price - sweep_min_wick * atr
                && (sp.price - prev.low) <= sweep_max_depth * atr
                && prev.close <= sp.price
                && c.close > sp.price
                && c.close > c.open;
            if single_sweep || two_bar_sweep {
                let extreme = if two_bar_sweep {
                    prev.low.min(c.low)
                } else {
                    c.low
                };
                bull_sweep_hit = Some((idx, extreme));
                break;
            }
        }
        if let Some((pool_idx, extreme)) = bull_sweep_hit {
            ssl_pool[pool_idx].consumed = true;
            let sp = ssl_pool[pool_idx];
            raw_sweeps.push(LiquiditySweep {
                is_bull: true,
                level: sp.price,
                pivot_time: sp.time,
                sweep_time: c.open_time,
                extreme_price: extreme,
            });
            pending_bull_sweep = Some(PendingSweep {
                sweep_idx: i,
                sweep_time: c.open_time,
                extreme,
                expire_idx: i + MAX_SWEEP_TO_SHIFT_BARS,
            });
        } else if let Some(ref mut s) = pending_bull_sweep {
            if c.close < s.extreme - 0.35 * atr {
                pending_bull_sweep = None;
            } else {
                s.extreme = s.extreme.min(c.low);
            }
        }

        // 3b. 扫高收回（BSL Sweep -> 潜在看跌反转）
        let mut bear_sweep_hit: Option<(usize, f64)> = None;
        for idx in (0..bsl_pool.len()).rev() {
            let sp = bsl_pool[idx];
            if sp.consumed {
                continue;
            }
            let age = i.saturating_sub(sp.idx);
            if !(3..=MAX_SWEEP_LOOKBACK).contains(&age) {
                continue;
            }
            let single_sweep = c.high > sp.price + sweep_min_wick * atr
                && (c.high - sp.price) <= sweep_max_depth * atr
                && c.close < sp.price
                && c.open.max(c.close) <= sp.price + 0.18 * atr;
            let two_bar_sweep = prev.high > sp.price + sweep_min_wick * atr
                && (prev.high - sp.price) <= sweep_max_depth * atr
                && prev.close >= sp.price
                && c.close < sp.price
                && c.close < c.open;
            if single_sweep || two_bar_sweep {
                let extreme = if two_bar_sweep {
                    prev.high.max(c.high)
                } else {
                    c.high
                };
                bear_sweep_hit = Some((idx, extreme));
                break;
            }
        }
        if let Some((pool_idx, extreme)) = bear_sweep_hit {
            bsl_pool[pool_idx].consumed = true;
            let sp = bsl_pool[pool_idx];
            raw_sweeps.push(LiquiditySweep {
                is_bull: false,
                level: sp.price,
                pivot_time: sp.time,
                sweep_time: c.open_time,
                extreme_price: extreme,
            });
            pending_bear_sweep = Some(PendingSweep {
                sweep_idx: i,
                sweep_time: c.open_time,
                extreme,
                expire_idx: i + MAX_SWEEP_TO_SHIFT_BARS,
            });
        } else if let Some(ref mut s) = pending_bear_sweep {
            if c.close > s.extreme + 0.35 * atr {
                pending_bear_sweep = None;
            } else {
                s.extreme = s.extreme.max(c.high);
            }
        }

        // 清理被实体收盘击穿的历史流动性池点，保证 DOL 目标只指向未被扫荡的真实流动性
        for sp in &mut bsl_pool {
            if !sp.consumed && i > sp.idx && c.close > sp.price {
                sp.consumed = true;
            }
        }
        for sp in &mut ssl_pool {
            if !sp.consumed && i > sp.idx && c.close < sp.price {
                sp.consumed = true;
            }
        }

        // ------------------------------------------------------------------
        // 4. 推进挂起中的 ICT 2022（等待回踩位移 FVG 确认）
        // ------------------------------------------------------------------
        if config.show_ict_2022 {
            // 4a. 多头 2022
            if let Some(mut setup) = pending_bull_2022 {
                setup.leg_peak = setup.leg_peak.max(c.high);
                let invalidated = i > setup.expire_idx
                    || c.close < setup.sweep_extreme
                    || c.close < setup.fvg_bottom - 0.12 * atr;
                if invalidated {
                    pending_bull_2022 = None;
                } else {
                    if c.low <= setup.fvg_top + touch_tol * atr
                        && c.close >= setup.fvg_bottom - 0.05 * atr
                    {
                        setup.touched = true;
                        setup.pb_extreme = setup.pb_extreme.min(c.low);
                    }
                    let span = (setup.leg_peak - setup.sweep_extreme).max(1e-9);
                    let eq = setup.sweep_extreme + span * (0.5 + sens.pd_margin());
                    let pd_ok = !config.premium_discount_filter || setup.pb_extreme <= eq;
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(setup.sweep_time);
                    if setup.touched
                        && pd_ok
                        && kz_ok
                        && c.close >= setup.fvg_bottom
                        && is_confirm_candle(c, true, atr, sens)
                    {
                        let stop = (setup.pb_extreme.min(setup.fvg_bottom) - 0.15 * atr)
                            .min(c.close - 0.25 * atr)
                            .max(setup.sweep_extreme - 0.15 * atr);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(setup.sweep_time);
                        let pd_label = if setup.pb_extreme <= eq {
                            "回踩落于折价区（Discount）"
                        } else {
                            "回踩测试位移 FVG 区域"
                        };
                        let reason = build_smc_reason(
                            SmcSignalKind::Ict2022,
                            true,
                            c,
                            atr,
                            setup.sweep_extreme,
                            setup.fvg_bottom,
                            setup.fvg_top,
                            stop,
                            pd_label,
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::Ict2022,
                            true,
                            stop,
                            span,
                            atr,
                            sens,
                            &bsl_pool,
                            &active_bear_fvgs,
                            reason,
                        );
                        pending_bull_2022 = None;
                    } else {
                        pending_bull_2022 = Some(setup);
                    }
                }
            }

            // 4b. 空头 2022
            if let Some(mut setup) = pending_bear_2022 {
                setup.leg_peak = setup.leg_peak.min(c.low);
                let invalidated = i > setup.expire_idx
                    || c.close > setup.sweep_extreme
                    || c.close > setup.fvg_top + 0.12 * atr;
                if invalidated {
                    pending_bear_2022 = None;
                } else {
                    if c.high >= setup.fvg_bottom - touch_tol * atr
                        && c.close <= setup.fvg_top + 0.05 * atr
                    {
                        setup.touched = true;
                        setup.pb_extreme = setup.pb_extreme.max(c.high);
                    }
                    let span = (setup.sweep_extreme - setup.leg_peak).max(1e-9);
                    let eq = setup.sweep_extreme - span * (0.5 + sens.pd_margin());
                    let pd_ok = !config.premium_discount_filter || setup.pb_extreme >= eq;
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(setup.sweep_time);
                    if setup.touched
                        && pd_ok
                        && kz_ok
                        && c.close <= setup.fvg_top
                        && is_confirm_candle(c, false, atr, sens)
                    {
                        let stop = (setup.pb_extreme.max(setup.fvg_top) + 0.15 * atr)
                            .max(c.close + 0.25 * atr)
                            .min(setup.sweep_extreme + 0.15 * atr);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(setup.sweep_time);
                        let pd_label = if setup.pb_extreme >= eq {
                            "反抽落于溢价区（Premium）"
                        } else {
                            "反抽测试位移 FVG 区域"
                        };
                        let reason = build_smc_reason(
                            SmcSignalKind::Ict2022,
                            false,
                            c,
                            atr,
                            setup.sweep_extreme,
                            setup.fvg_bottom,
                            setup.fvg_top,
                            stop,
                            pd_label,
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::Ict2022,
                            false,
                            stop,
                            span,
                            atr,
                            sens,
                            &ssl_pool,
                            &active_bull_fvgs,
                            reason,
                        );
                        pending_bear_2022 = None;
                    } else {
                        pending_bear_2022 = Some(setup);
                    }
                }
            }

            // 4c. MSS 发生后宽容 1 根等待位移 FVG 闭合
            if let Some(mut wait) = pending_bull_mss_fvg {
                wait.leg_peak = wait.leg_peak.max(c.high);
                if let Some(z) = active_bull_fvgs
                    .iter()
                    .rev()
                    .find(|z| z.start_idx >= wait.sweep_idx && z.created_idx <= i)
                    .copied()
                {
                    pending_bull_2022 = Some(Pending2022 {
                        sweep_time: wait.sweep_time,
                        sweep_extreme: wait.sweep_extreme,
                        leg_peak: wait.leg_peak,
                        fvg_top: z.top,
                        fvg_bottom: z.bottom,
                        touched: false,
                        pb_extreme: f64::INFINITY,
                        expire_idx: i + MAX_2022_WAIT_BARS,
                    });
                    pending_bull_mss_fvg = None;
                } else if i >= wait.deadline_idx {
                    pending_bull_mss_fvg = None;
                } else {
                    pending_bull_mss_fvg = Some(wait);
                }
            }

            if let Some(mut wait) = pending_bear_mss_fvg {
                wait.leg_peak = wait.leg_peak.min(c.low);
                if let Some(z) = active_bear_fvgs
                    .iter()
                    .rev()
                    .find(|z| z.start_idx >= wait.sweep_idx && z.created_idx <= i)
                    .copied()
                {
                    pending_bear_2022 = Some(Pending2022 {
                        sweep_time: wait.sweep_time,
                        sweep_extreme: wait.sweep_extreme,
                        leg_peak: wait.leg_peak,
                        fvg_top: z.top,
                        fvg_bottom: z.bottom,
                        touched: false,
                        pb_extreme: f64::NEG_INFINITY,
                        expire_idx: i + MAX_2022_WAIT_BARS,
                    });
                    pending_bear_mss_fvg = None;
                } else if i >= wait.deadline_idx {
                    pending_bear_mss_fvg = None;
                } else {
                    pending_bear_mss_fvg = Some(wait);
                }
            }
        }

        // ------------------------------------------------------------------
        // 5. 检测 BOS / MSS 结构突破，并激活 ICT 2022 模型
        // ------------------------------------------------------------------
        // 看涨突破：若存在活跃扫低（PendingSweep），优先用更贴近的内部高点（internal_sh）确认 MSS
        let mut bull_break_info: Option<(f64, i64, bool)> = None;
        if let Some(sh) = latest_sh.as_mut() {
            let age = i.saturating_sub(sh.idx);
            if !sh.consumed && (3..=90).contains(&age) && c.close > sh.price + bos_close_mult * atr
            {
                sh.consumed = true;
                if let Some(ish) = internal_sh.as_mut() {
                    if ish.idx <= sh.idx {
                        ish.consumed = true;
                    }
                }
                let is_mss = pending_bull_sweep.is_some() || market_bias == Some(false);
                bull_break_info = Some((sh.price, sh.time, is_mss));
            }
        }
        if bull_break_info.is_none() && pending_bull_sweep.is_some() {
            if let Some(ish) = internal_sh.as_mut() {
                let age = i.saturating_sub(ish.idx);
                if !ish.consumed
                    && (2..=45).contains(&age)
                    && c.close > ish.price + bos_close_mult * atr
                {
                    ish.consumed = true;
                    bull_break_info = Some((ish.price, ish.time, true));
                }
            }
        }
        if let Some((level, pivot_time, is_mss)) = bull_break_info {
            raw_structures.push(StructureBreak {
                kind: if is_mss {
                    StructureKind::BullMss
                } else {
                    StructureKind::BullBos
                },
                level,
                pivot_time,
                break_time: c.open_time,
            });
            market_bias = Some(true);

            // Sweep → MSS 成立：寻找位移腿内同向 FVG，启动 ICT 2022 等待回踩
            if config.show_ict_2022 && is_mss {
                if let Some(sw) = pending_bull_sweep {
                    let leg_peak = candles[sw.sweep_idx..=i]
                        .iter()
                        .map(|b| b.high)
                        .fold(c.high, f64::max);
                    if let Some(z) = active_bull_fvgs
                        .iter()
                        .rev()
                        .find(|z| z.start_idx >= sw.sweep_idx && z.created_idx <= i)
                        .copied()
                    {
                        pending_bull_2022 = Some(Pending2022 {
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            leg_peak,
                            fvg_top: z.top,
                            fvg_bottom: z.bottom,
                            touched: false,
                            pb_extreme: f64::INFINITY,
                            expire_idx: i + MAX_2022_WAIT_BARS,
                        });
                        pending_bull_mss_fvg = None;
                    } else {
                        pending_bull_mss_fvg = Some(PendingMssFvg {
                            sweep_idx: sw.sweep_idx,
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            leg_peak,
                            deadline_idx: i + 2,
                        });
                    }
                }
            }
        }

        // 看跌突破：对称逻辑
        let mut bear_break_info: Option<(f64, i64, bool)> = None;
        if let Some(sl) = latest_sl.as_mut() {
            let age = i.saturating_sub(sl.idx);
            if !sl.consumed && (3..=90).contains(&age) && c.close < sl.price - bos_close_mult * atr
            {
                sl.consumed = true;
                if let Some(isl) = internal_sl.as_mut() {
                    if isl.idx <= sl.idx {
                        isl.consumed = true;
                    }
                }
                let is_mss = pending_bear_sweep.is_some() || market_bias == Some(true);
                bear_break_info = Some((sl.price, sl.time, is_mss));
            }
        }
        if bear_break_info.is_none() && pending_bear_sweep.is_some() {
            if let Some(isl) = internal_sl.as_mut() {
                let age = i.saturating_sub(isl.idx);
                if !isl.consumed
                    && (2..=45).contains(&age)
                    && c.close < isl.price - bos_close_mult * atr
                {
                    isl.consumed = true;
                    bear_break_info = Some((isl.price, isl.time, true));
                }
            }
        }
        if let Some((level, pivot_time, is_mss)) = bear_break_info {
            raw_structures.push(StructureBreak {
                kind: if is_mss {
                    StructureKind::BearMss
                } else {
                    StructureKind::BearBos
                },
                level,
                pivot_time,
                break_time: c.open_time,
            });
            market_bias = Some(false);

            if config.show_ict_2022 && is_mss {
                if let Some(sw) = pending_bear_sweep {
                    let leg_peak = candles[sw.sweep_idx..=i]
                        .iter()
                        .map(|b| b.low)
                        .fold(c.low, f64::min);
                    if let Some(z) = active_bear_fvgs
                        .iter()
                        .rev()
                        .find(|z| z.start_idx >= sw.sweep_idx && z.created_idx <= i)
                        .copied()
                    {
                        pending_bear_2022 = Some(Pending2022 {
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            leg_peak,
                            fvg_top: z.top,
                            fvg_bottom: z.bottom,
                            touched: false,
                            pb_extreme: f64::NEG_INFINITY,
                            expire_idx: i + MAX_2022_WAIT_BARS,
                        });
                        pending_bear_mss_fvg = None;
                    } else {
                        pending_bear_mss_fvg = Some(PendingMssFvg {
                            sweep_idx: sw.sweep_idx,
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            leg_peak,
                            deadline_idx: i + 2,
                        });
                    }
                }
            }
        }

        // ------------------------------------------------------------------
        // 6. 模型 2：Sweep + IFVG 反转买/卖点（即时强位移确认 / 首次回踩确认）
        // ------------------------------------------------------------------
        if config.show_ifvg_reversal {
            // 6a. 推进挂起中的 IFVG 回踩观察
            if let Some(mut setup) = pending_bull_ifvg {
                let invalidated = i > setup.expire_idx
                    || c.close < setup.sweep_extreme
                    || c.close < setup.ifvg_bottom - 0.08 * atr;
                if invalidated {
                    pending_bull_ifvg = None;
                } else {
                    if c.low <= setup.ifvg_top + touch_tol * atr && c.close >= setup.ifvg_bottom {
                        setup.touched = true;
                        setup.pb_extreme = setup.pb_extreme.min(c.low);
                    }
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(setup.sweep_time);
                    if setup.touched && kz_ok && is_confirm_candle(c, true, atr, sens) {
                        let stop = (setup.pb_extreme.min(setup.ifvg_bottom) - 0.15 * atr)
                            .min(c.close - 0.25 * atr)
                            .max(setup.sweep_extreme - 0.15 * atr);
                        let span = (c.high - setup.sweep_extreme).max(atr * 2.0);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(setup.sweep_time);
                        let reason = build_smc_reason(
                            SmcSignalKind::IfvgReversal,
                            true,
                            c,
                            atr,
                            setup.sweep_extreme,
                            setup.ifvg_bottom,
                            setup.ifvg_top,
                            stop,
                            "IFVG 回踩确认（极性翻转支撑有效）",
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::IfvgReversal,
                            true,
                            stop,
                            span,
                            atr,
                            sens,
                            &bsl_pool,
                            &active_bear_fvgs,
                            reason,
                        );
                        pending_bull_ifvg = None;
                    } else {
                        pending_bull_ifvg = Some(setup);
                    }
                }
            }

            if let Some(mut setup) = pending_bear_ifvg {
                let invalidated = i > setup.expire_idx
                    || c.close > setup.sweep_extreme
                    || c.close > setup.ifvg_top + 0.08 * atr;
                if invalidated {
                    pending_bear_ifvg = None;
                } else {
                    if c.high >= setup.ifvg_bottom - touch_tol * atr && c.close <= setup.ifvg_top {
                        setup.touched = true;
                        setup.pb_extreme = setup.pb_extreme.max(c.high);
                    }
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(setup.sweep_time);
                    if setup.touched && kz_ok && is_confirm_candle(c, false, atr, sens) {
                        let stop = (setup.pb_extreme.max(setup.ifvg_top) + 0.15 * atr)
                            .max(c.close + 0.25 * atr)
                            .min(setup.sweep_extreme + 0.15 * atr);
                        let span = (setup.sweep_extreme - c.low).max(atr * 2.0);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(setup.sweep_time);
                        let reason = build_smc_reason(
                            SmcSignalKind::IfvgReversal,
                            false,
                            c,
                            atr,
                            setup.sweep_extreme,
                            setup.ifvg_bottom,
                            setup.ifvg_top,
                            stop,
                            "IFVG 反抽确认（极性翻转阻力有效）",
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::IfvgReversal,
                            false,
                            stop,
                            span,
                            atr,
                            sens,
                            &ssl_pool,
                            &active_bull_fvgs,
                            reason,
                        );
                        pending_bear_ifvg = None;
                    } else {
                        pending_bear_ifvg = Some(setup);
                    }
                }
            }

            // 6b. 检查本根是否刚形成与活跃 Sweep 同向的 IFVG
            if let (Some(sw), Some(z)) = (pending_bull_sweep, new_bull_ifvgs.last().copied()) {
                if i >= sw.sweep_idx {
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(sw.sweep_time);
                    let immediate_stop = (z.bottom.min(sw.extreme) - 0.15 * atr)
                        .min(c.close - 0.25 * atr)
                        .max(sw.extreme - 0.15 * atr);
                    let risk_ok = (c.close - immediate_stop) <= atr * sens.max_risk_atr();
                    if kz_ok && risk_ok && is_strong_ifvg_displacement(c, true, atr, sens) {
                        let span = (c.high - sw.extreme).max(atr * 2.0);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(sw.sweep_time);
                        let reason = build_smc_reason(
                            SmcSignalKind::IfvgReversal,
                            true,
                            c,
                            atr,
                            sw.extreme,
                            z.bottom,
                            z.top,
                            immediate_stop,
                            "强位移即时反转突破原看跌缺口",
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::IfvgReversal,
                            true,
                            immediate_stop,
                            span,
                            atr,
                            sens,
                            &bsl_pool,
                            &active_bear_fvgs,
                            reason,
                        );
                        pending_bull_sweep = None;
                        pending_bull_ifvg = None;
                    } else {
                        pending_bull_ifvg = Some(PendingIfvg {
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            ifvg_top: z.top,
                            ifvg_bottom: z.bottom,
                            touched: false,
                            pb_extreme: f64::INFINITY,
                            expire_idx: i + MAX_IFVG_RETEST_BARS,
                        });
                    }
                }
            }

            if let (Some(sw), Some(z)) = (pending_bear_sweep, new_bear_ifvgs.last().copied()) {
                if i >= sw.sweep_idx {
                    let kz_ok = !config.killzone_filter
                        || is_in_killzone(c.open_time)
                        || is_in_killzone(sw.sweep_time);
                    let immediate_stop = (z.top.max(sw.extreme) + 0.15 * atr)
                        .max(c.close + 0.25 * atr)
                        .min(sw.extreme + 0.15 * atr);
                    let risk_ok = (immediate_stop - c.close) <= atr * sens.max_risk_atr();
                    if kz_ok && risk_ok && is_strong_ifvg_displacement(c, false, atr, sens) {
                        let span = (sw.extreme - c.low).max(atr * 2.0);
                        let in_kz = is_in_killzone(c.open_time) || is_in_killzone(sw.sweep_time);
                        let reason = build_smc_reason(
                            SmcSignalKind::IfvgReversal,
                            false,
                            c,
                            atr,
                            sw.extreme,
                            z.bottom,
                            z.top,
                            immediate_stop,
                            "强位移即时反转跌穿原看涨缺口",
                            in_kz,
                        );
                        record_signal_and_candidate(
                            &mut raw_signals,
                            &mut latest_candidate,
                            i,
                            c,
                            SmcSignalKind::IfvgReversal,
                            false,
                            immediate_stop,
                            span,
                            atr,
                            sens,
                            &ssl_pool,
                            &active_bull_fvgs,
                            reason,
                        );
                        pending_bear_sweep = None;
                        pending_bear_ifvg = None;
                    } else {
                        pending_bear_ifvg = Some(PendingIfvg {
                            sweep_time: sw.sweep_time,
                            sweep_extreme: sw.extreme,
                            ifvg_top: z.top,
                            ifvg_bottom: z.bottom,
                            touched: false,
                            pb_extreme: f64::NEG_INFINITY,
                            expire_idx: i + MAX_IFVG_RETEST_BARS,
                        });
                    }
                }
            }
        }
    }

    // 限制保留数量，保持画布清爽
    let max_struct = config.max_structures.max(1);
    if raw_structures.len() > max_struct {
        raw_structures.drain(..raw_structures.len() - max_struct);
    }
    if raw_sweeps.len() > max_struct {
        raw_sweeps.drain(..raw_sweeps.len() - max_struct);
    }
    let max_sig = config.max_signals.max(1);
    if raw_signals.len() > max_sig {
        raw_signals.drain(..raw_signals.len() - max_sig);
    }

    // 评估最新优质信号的动态 DOL 交易计划
    if config.show_trade_plan {
        if let Some(cand) = latest_candidate {
            if let Some((target, rr_ratio, target_reason)) = compute_dol_target(&cand) {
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
                    let plan_reason =
                        enrich_smc_plan_reason(&cand, target, rr_ratio, target_reason);
                    analysis.latest_plan = Some(SignalTradePlan {
                        source: SignalPlanSource::Smc,
                        strategy_badge: cand.kind.strategy_badge(),
                        label: cand.kind.label(),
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

    analysis.structures = raw_structures;
    analysis.sweeps = raw_sweeps;
    analysis.signals = raw_signals;
    analysis
}

#[allow(clippy::too_many_arguments)]
pub fn draw_smc(
    painter: &egui::Painter,
    plot_rect: Rect,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    smc_config: &SmcConfig,
    fvg_config: &FvgConfig,
    cache: &mut SmcCache,
    selected_plan: Option<SignalPlanKey>,
    reason_open_for_plan: bool,
    pointer_pos: Option<Pos2>,
    touch_ui: bool,
    occupied: &mut HashMap<(i64, bool), usize>,
    signal_hits: &mut Vec<ChartSignalHit>,
    palette: &ThemePalette,
) {
    if !smc_config.enabled || candles.len() < 12 {
        return;
    }

    let analysis = cache.get_or_compute(candles, smc_config, fvg_config);
    if analysis.structures.is_empty()
        && analysis.sweeps.is_empty()
        && analysis.signals.is_empty()
        && analysis.latest_plan.is_none()
    {
        return;
    }

    let t_min = transform.viewport.t_min;
    let t_max = transform.viewport.t_max;
    let p_min = transform.viewport.p_min;
    let p_max = transform.viewport.p_max;
    let is_dark = palette.plot_bg.r() < 128;

    // 0. 绘制最新 ICT/SMC 交易计划盈亏比框（置于标签之下）
    if smc_config.show_trade_plan {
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

    // 1. 绘制精简 BOS / MSS 结构线与标签
    if smc_config.show_structure {
        for st in &analysis.structures {
            if (st.break_time as f64) < t_min
                || (st.pivot_time as f64) > t_max
                || st.level < p_min
                || st.level > p_max
            {
                continue;
            }
            let x1 = transform
                .time_to_x(st.pivot_time as f64)
                .max(plot_rect.left());
            let x2 = transform
                .time_to_x(st.break_time as f64)
                .min(plot_rect.right());
            let y = transform.price_to_y(st.level);
            if x2 <= x1 + 2.0 || y < plot_rect.top() || y > plot_rect.bottom() {
                continue;
            }
            let base = if st.kind.is_bull() {
                palette.bull
            } else {
                palette.bear
            };
            let line_alpha = if st.kind.is_mss() {
                if is_dark {
                    185u8
                } else {
                    195u8
                }
            } else if is_dark {
                125u8
            } else {
                135u8
            };
            let col = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), line_alpha);
            if st.kind.is_mss() {
                painter.line_segment(
                    [Pos2::new(x1, y), Pos2::new(x2, y)],
                    Stroke::new(1.1_f32, col),
                );
            } else {
                draw_dashed_segment(
                    painter,
                    Pos2::new(x1, y),
                    Pos2::new(x2, y),
                    Stroke::new(1.0_f32, col),
                    4.0,
                    3.0,
                );
            }
            let px = transform.time_to_x(st.pivot_time as f64);
            if px >= plot_rect.left() && px <= plot_rect.right() {
                painter.circle_filled(Pos2::new(px, y), 2.1, col);
            }
            if !hide_minor_labels && x2 - x1 >= 24.0 {
                let galley = painter.layout_no_wrap(
                    st.kind.label().to_string(),
                    FontId::proportional(9.5),
                    col,
                );
                let tx = ((x1 + x2) * 0.5 - galley.size().x * 0.5).clamp(
                    plot_rect.left() + 3.0,
                    plot_rect.right() - galley.size().x - 3.0,
                );
                let ty = if st.kind.is_bull() {
                    (y - galley.size().y - 1.5).max(plot_rect.top() + 2.0)
                } else {
                    (y + 1.5).min(plot_rect.bottom() - galley.size().y - 2.0)
                };
                painter.galley(Pos2::new(tx, ty), galley, col);
            }
        }
    }

    // 2. 绘制 Liquidity Sweep（流动性扫荡短虚线 + 极点微标记）
    if smc_config.show_sweep {
        let sweep_base = palette.warning;
        for sw in &analysis.sweeps {
            if (sw.sweep_time as f64) < t_min
                || (sw.pivot_time as f64) > t_max
                || sw.level < p_min
                || sw.level > p_max
            {
                continue;
            }
            let x1 = transform
                .time_to_x(sw.pivot_time as f64)
                .max(plot_rect.left());
            let x2 = transform
                .time_to_x(sw.sweep_time as f64)
                .min(plot_rect.right());
            let y = transform.price_to_y(sw.level);
            if x2 > x1 + 2.0 && y >= plot_rect.top() && y <= plot_rect.bottom() {
                let col = Color32::from_rgba_unmultiplied(
                    sweep_base.r(),
                    sweep_base.g(),
                    sweep_base.b(),
                    if is_dark { 150u8 } else { 165u8 },
                );
                draw_dashed_segment(
                    painter,
                    Pos2::new(x1, y),
                    Pos2::new(x2, y),
                    Stroke::new(1.0_f32, col),
                    2.5,
                    3.0,
                );
                let sx = transform.time_to_x(sw.sweep_time as f64);
                let sy = transform.price_to_y(sw.extreme_price);
                if sx >= plot_rect.left()
                    && sx <= plot_rect.right()
                    && sy >= plot_rect.top()
                    && sy <= plot_rect.bottom()
                {
                    let d = 2.6_f32;
                    painter.line_segment(
                        [Pos2::new(sx - d, sy - d), Pos2::new(sx + d, sy + d)],
                        Stroke::new(1.2_f32, col),
                    );
                    painter.line_segment(
                        [Pos2::new(sx - d, sy + d), Pos2::new(sx + d, sy - d)],
                        Stroke::new(1.2_f32, col),
                    );
                }
                if !hide_minor_labels && x2 - x1 >= 26.0 {
                    let tag = if sw.is_bull { "SSL扫" } else { "BSL扫" };
                    let galley =
                        painter.layout_no_wrap(tag.to_string(), FontId::proportional(9.0), col);
                    let tx = (x2 - galley.size().x - 3.0).clamp(
                        plot_rect.left() + 3.0,
                        plot_rect.right() - galley.size().x - 3.0,
                    );
                    let ty = if sw.is_bull {
                        (y + 1.5).min(plot_rect.bottom() - galley.size().y - 2.0)
                    } else {
                        (y - galley.size().y - 1.5).max(plot_rect.top() + 2.0)
                    };
                    painter.galley(Pos2::new(tx, ty), galley, col);
                }
            }
        }
    }

    // 3. 绘制核心买卖点胶囊（ICT 2022 / IFVG 反转 / 共振，与 PA 共用防重叠槽位）
    for sig in &analysis.signals {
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
        let entry = occupied.entry((sig.open_time, below)).or_insert(0);
        let slot = *entry;
        *entry += 1;
        if let Some(rect) = draw_signal_pill(
            painter,
            x,
            y,
            below,
            slot,
            sig.kind.label(),
            base,
            true,
            is_dark,
            plot_rect,
        ) {
            signal_hits.push(ChartSignalHit {
                rect,
                is_long: sig.is_long,
                badge: sig.kind.strategy_badge(),
                signal_time: sig.open_time,
                reason: Arc::clone(&sig.reason),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(i: i64, open: f64, high: f64, low: f64, close: f64) -> Candle {
        // 使用 2026-12-28 13:00 UTC 基准（纽约上午 Killzone 内），每根 5m
        let base_ts: i64 = 1_798_462_800_000;
        Candle {
            open_time: base_ts + i * 300_000,
            open,
            high,
            low,
            close,
            volume: 100.0,
            close_time: base_ts + (i + 1) * 300_000 - 1,
        }
    }

    #[test]
    fn test_killzone_windows() {
        let london = 8 * 3_600_000; // 08:00 UTC
        let ny_am = 13 * 3_600_000; // 13:00 UTC
        let ny_pm = 19 * 3_600_000; // 19:00 UTC
        let asia = 3 * 3_600_000; // 03:00 UTC
        assert!(is_in_killzone(london));
        assert!(is_in_killzone(ny_am));
        assert!(is_in_killzone(ny_pm));
        assert!(!is_in_killzone(asia));
    }

    #[test]
    fn test_detect_ict_2022_bull_model_with_dol_plan() {
        // 构造：先形成前高 BSL(120) 与前低 SSL(100) -> 扫低 SSL(98.8 收回 101)
        // -> 强位移向上突破内部高点(105) 形成 MSS + Bull FVG -> 回踩折价区 FVG 企稳确认
        let candles = vec![
            bar(0, 112.0, 114.0, 110.0, 113.0),
            bar(1, 113.0, 116.0, 112.0, 115.0),
            bar(2, 115.0, 118.0, 114.0, 117.0),
            bar(3, 117.0, 119.0, 116.0, 118.0),
            bar(4, 118.0, 121.0, 117.0, 118.5), // Swing High (BSL = 121.0)
            bar(5, 118.5, 119.0, 113.0, 114.0),
            bar(6, 114.0, 115.0, 108.0, 109.0),
            bar(7, 109.0, 110.0, 104.0, 105.0),
            bar(8, 105.0, 106.0, 101.5, 102.5),
            bar(9, 102.5, 103.5, 100.0, 102.0), // Swing Low (SSL = 100.0)
            bar(10, 102.0, 104.0, 101.0, 103.5),
            bar(11, 103.5, 105.0, 102.5, 104.2), // 内部高点 (SH = 105.0)
            bar(12, 104.2, 104.5, 102.0, 102.5),
            bar(13, 102.5, 103.0, 101.0, 101.5),
            // 14: 扫荡 SSL=100.0 (low=99.0 收回 101.8)
            bar(14, 101.5, 102.0, 99.0, 101.8),
            // 15: 强位移上涨突破 SH=105.0 -> Bull MSS，并与 bar14/bar16 形成 Bull FVG
            bar(15, 101.8, 107.2, 101.6, 106.8),
            // 16: 继续冲高，c16.low(104.6) > c14.high(102.0) -> Bull FVG [102.0, 104.6]
            bar(16, 106.8, 109.2, 104.6, 108.5),
            // 17: 回踩进入 FVG [102.0, 104.6] 且处于折价区(<= 104.1) 并收出看涨确认 K 线
            bar(17, 106.0, 106.5, 103.2, 105.9),
            // 18: 继续上行
            bar(18, 105.9, 110.0, 105.5, 109.5),
        ];

        let smc_cfg = SmcConfig {
            enabled: true,
            show_ict_2022: true,
            show_ifvg_reversal: false,
            show_trade_plan: true,
            premium_discount_filter: true,
            ..Default::default()
        };
        let fvg_cfg = FvgConfig {
            enabled: true,
            threshold: FvgThresholdMode::Low,
            ..Default::default()
        };

        let out = detect_smc(&candles, &smc_cfg, &fvg_cfg);
        assert!(
            out.sweeps.iter().any(|s| s.is_bull),
            "expected bull liquidity sweep, got {:?}",
            out.sweeps
        );
        assert!(
            out.structures
                .iter()
                .any(|s| s.kind == StructureKind::BullMss),
            "expected bull MSS, got {:?}",
            out.structures
        );
        assert!(
            out.signals
                .iter()
                .any(|s| s.is_long && s.kind == SmcSignalKind::Ict2022),
            "expected ICT 2022 bull signal, got {:?}",
            out.signals
        );
        let plan = out.latest_plan.expect("expected DOL trade plan");
        assert!(plan.is_long);
        assert_eq!(plan.strategy_badge, "ICT · 2022");
        assert!(plan.rr_ratio >= MIN_DOL_RR);
        assert!(plan.target > plan.entry);
        assert!(!plan.reason.setup.is_empty());
        assert!(!plan.reason.management.is_empty());
    }

    #[test]
    fn test_detect_sweep_plus_ifvg_reversal_bull_signal() {
        // 构造：下跌过程中形成 Bear FVG -> 扫低 SSL 收回 -> 强阳线收盘穿透原 Bear FVG 生成 Bull IFVG
        let candles = vec![
            bar(0, 112.0, 114.0, 110.0, 113.0),
            bar(1, 113.0, 115.0, 112.0, 114.0),
            bar(2, 114.0, 116.0, 113.0, 115.0),
            bar(3, 115.0, 117.0, 114.0, 116.0),
            bar(4, 116.0, 120.0, 115.0, 118.0), // BSL = 120.0
            bar(5, 118.0, 118.5, 112.0, 113.0),
            bar(6, 113.0, 114.0, 108.0, 109.0),
            bar(7, 109.0, 110.0, 104.0, 105.0),
            bar(8, 105.0, 106.0, 102.0, 103.0),
            bar(9, 103.0, 104.0, 100.0, 102.5), // SSL = 100.0
            bar(10, 102.5, 106.5, 102.0, 106.0),
            bar(11, 106.0, 107.0, 105.2, 105.5), // Bear FVG c0 (low = 105.2)
            bar(12, 105.5, 105.8, 101.2, 101.8), // Bear FVG c1
            bar(13, 101.8, 103.5, 100.5, 101.0), // Bear FVG c2 (high = 103.5) -> Bear FVG [103.5, 105.2]
            // 14: 扫荡 SSL=100.0 (low=99.1 收回 101.5)
            bar(14, 101.0, 101.8, 99.1, 101.5),
            // 15: 强阳线收盘穿透原 Bear FVG 上沿(105.2) -> 生成 Bull IFVG 并即时触发 IFVG 反转买点
            bar(15, 101.5, 106.8, 101.3, 106.2),
        ];

        let smc_cfg = SmcConfig {
            enabled: true,
            show_ict_2022: false,
            show_ifvg_reversal: true,
            show_trade_plan: true,
            ..Default::default()
        };
        let fvg_cfg = FvgConfig {
            enabled: true,
            show_ifvg: true,
            threshold: FvgThresholdMode::Low,
            ..Default::default()
        };

        let out = detect_smc(&candles, &smc_cfg, &fvg_cfg);
        assert!(
            out.signals
                .iter()
                .any(|s| s.is_long && s.kind == SmcSignalKind::IfvgReversal),
            "expected IFVG reversal bull signal, got {:?}",
            out.signals
        );
        let plan = out.latest_plan.expect("expected IFVG DOL plan");
        assert_eq!(plan.strategy_badge, "ICT · IFVG");
        assert!(plan.rr_ratio >= MIN_DOL_RR);
    }

    #[test]
    fn test_killzone_filter_blocks_asia_session_signals() {
        // 03:00 UTC（亚洲盘，不在 Killzone 内）
        let asia_base: i64 = 1_798_426_800_000;
        let asia_bar = |i: i64, open: f64, high: f64, low: f64, close: f64| Candle {
            open_time: asia_base + i * 300_000,
            open,
            high,
            low,
            close,
            volume: 100.0,
            close_time: asia_base + (i + 1) * 300_000 - 1,
        };
        let candles = vec![
            asia_bar(0, 112.0, 114.0, 110.0, 113.0),
            asia_bar(1, 113.0, 115.0, 112.0, 114.0),
            asia_bar(2, 114.0, 116.0, 113.0, 115.0),
            asia_bar(3, 115.0, 117.0, 114.0, 116.0),
            asia_bar(4, 116.0, 120.0, 115.0, 118.0),
            asia_bar(5, 118.0, 118.5, 112.0, 113.0),
            asia_bar(6, 113.0, 114.0, 108.0, 109.0),
            asia_bar(7, 109.0, 110.0, 104.0, 105.0),
            asia_bar(8, 105.0, 106.0, 102.0, 103.0),
            asia_bar(9, 103.0, 104.0, 100.0, 102.5),
            asia_bar(10, 102.5, 106.5, 102.0, 106.0),
            asia_bar(11, 106.0, 107.0, 105.2, 105.5),
            asia_bar(12, 105.5, 105.8, 101.2, 101.8),
            asia_bar(13, 101.8, 103.5, 100.5, 101.0),
            asia_bar(14, 101.0, 101.8, 99.1, 101.5),
            asia_bar(15, 101.5, 106.8, 101.3, 106.2),
        ];

        let smc_cfg = SmcConfig {
            enabled: true,
            show_ict_2022: false,
            show_ifvg_reversal: true,
            killzone_filter: true,
            ..Default::default()
        };
        let fvg_cfg = FvgConfig {
            enabled: true,
            show_ifvg: true,
            threshold: FvgThresholdMode::Low,
            ..Default::default()
        };

        let out = detect_smc(&candles, &smc_cfg, &fvg_cfg);
        assert!(
            out.signals.is_empty(),
            "Killzone filter should block Asia session"
        );
    }
}
