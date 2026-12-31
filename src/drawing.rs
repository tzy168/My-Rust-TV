use crate::model::{load_json, save_json, Candle, Timeframe};
use crate::transform::ChartTransform;
use egui::{Color32, Pos2};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;

const MAX_UNDO: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub ts_ms: i64,
    pub price: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Cursor,
    HorizontalLine,
    TrendLine,
    Rectangle,
    LongPosition,
    ShortPosition,
    Measure,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawingStyle {
    pub color: [u8; 4],
    pub stroke_width: f32,
    pub dashed: bool,
    pub fill_alpha: u8,
}

impl Default for DrawingStyle {
    fn default() -> Self {
        Self {
            color: [41, 98, 255, 255],
            stroke_width: 1.6,
            dashed: false,
            fill_alpha: 36,
        }
    }
}

impl DrawingStyle {
    pub fn color32(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(self.color[0], self.color[1], self.color[2], self.color[3])
    }

    pub fn fill32(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(
            self.color[0],
            self.color[1],
            self.color[2],
            self.fill_alpha,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DrawingKind {
    HorizontalLine {
        price: f64,
        start_ts_ms: Option<i64>,
    },
    TrendLine {
        start: Anchor,
        end: Anchor,
        extend_right: bool,
    },
    Rectangle {
        start: Anchor,
        end: Anchor,
        show_midline: bool,
    },
    PositionBox {
        is_long: bool,
        entry: Anchor,
        stop_price: f64,
        target_price: f64,
        end_ts_ms: i64,
        risk_usdt: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Drawing {
    pub id: u64,
    pub symbol: String,
    pub kind: DrawingKind,
    pub style: DrawingStyle,
    pub visible_tfs: u16,
    pub locked: bool,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitPart {
    Handle(usize),
    Body,
}

#[derive(Debug, Clone, Copy)]
pub struct PositionMetrics {
    pub rr_ratio: f64,
    pub stop_pct: f64,
    pub target_pct: f64,
    pub position_usdt: f64,
    pub qty: f64,
}

pub fn calc_position_metrics(
    is_long: bool,
    entry: f64,
    stop: f64,
    target: f64,
    risk_usdt: f64,
) -> PositionMetrics {
    let (risk_dist, reward_dist) = if is_long {
        ((entry - stop).max(0.0), (target - entry).max(0.0))
    } else {
        ((stop - entry).max(0.0), (entry - target).max(0.0))
    };
    let entry_safe = entry.abs().max(1e-9);
    let stop_pct = (risk_dist / entry_safe) * 100.0;
    let target_pct = (reward_dist / entry_safe) * 100.0;
    let (rr_ratio, position_usdt) = if risk_dist > 1e-12 {
        (
            reward_dist / risk_dist,
            risk_usdt / (risk_dist / entry_safe),
        )
    } else {
        (0.0, 0.0)
    };
    PositionMetrics {
        rr_ratio,
        stop_pct,
        target_pct,
        position_usdt,
        qty: position_usdt / entry_safe,
    }
}

pub struct DrawingHandles {
    pts: [Pos2; 4],
    len: usize,
}

impl DrawingHandles {
    #[inline]
    pub fn as_slice(&self) -> &[Pos2] {
        &self.pts[..self.len]
    }
}

impl Drawing {
    pub fn is_visible_on(&self, symbol: &str, tf: Timeframe) -> bool {
        self.symbol.eq_ignore_ascii_case(symbol) && (self.visible_tfs & tf.bit()) != 0
    }

    pub fn handles(&self, transform: &ChartTransform) -> DrawingHandles {
        let mut pts = [Pos2::ZERO; 4];
        let len = match &self.kind {
            DrawingKind::HorizontalLine { price, start_ts_ms } => {
                let y = transform.price_to_y(*price);
                let x = start_ts_ms
                    .map(|ts| transform.time_to_x(ts as f64))
                    .unwrap_or_else(|| transform.rect.center().x);
                pts[0] = Pos2::new(x, y);
                1
            }
            DrawingKind::TrendLine { start, end, .. } => {
                pts[0] = transform.data_to_screen(start.ts_ms, start.price);
                pts[1] = transform.data_to_screen(end.ts_ms, end.price);
                2
            }
            DrawingKind::Rectangle { start, end, .. } => {
                pts[0] = transform.data_to_screen(start.ts_ms, start.price);
                pts[1] = transform.data_to_screen(end.ts_ms, start.price);
                pts[2] = transform.data_to_screen(end.ts_ms, end.price);
                pts[3] = transform.data_to_screen(start.ts_ms, end.price);
                4
            }
            DrawingKind::PositionBox {
                entry,
                stop_price,
                target_price,
                end_ts_ms,
                ..
            } => {
                let x0 = transform.time_to_x(entry.ts_ms as f64);
                let x1 = transform.time_to_x(*end_ts_ms as f64);
                let xm = (x0 + x1) * 0.5;
                let y_entry = transform.price_to_y(entry.price);
                pts[0] = Pos2::new(x0, y_entry);
                pts[1] = Pos2::new(xm, transform.price_to_y(*target_price));
                pts[2] = Pos2::new(xm, transform.price_to_y(*stop_price));
                pts[3] = Pos2::new(x1, y_entry);
                4
            }
        };
        DrawingHandles { pts, len }
    }

    pub fn hit_test(&self, pos: Pos2, transform: &ChartTransform) -> Option<HitPart> {
        const HANDLE_R: f32 = if cfg!(target_os = "android") {
            22.0
        } else {
            8.5
        };
        const LINE_R: f32 = if cfg!(target_os = "android") {
            18.0
        } else {
            6.5
        };
        const BOX_EXPAND: f32 = if cfg!(target_os = "android") {
            10.0
        } else {
            4.0
        };

        for (idx, &h) in self.handles(transform).as_slice().iter().enumerate() {
            if pos.distance(h) <= HANDLE_R {
                return Some(HitPart::Handle(idx));
            }
        }

        match &self.kind {
            DrawingKind::HorizontalLine { price, start_ts_ms } => {
                let y = transform.price_to_y(*price);
                let min_x = start_ts_ms
                    .map(|ts| transform.time_to_x(ts as f64))
                    .unwrap_or(transform.rect.left());
                if pos.x >= min_x - LINE_R && (pos.y - y).abs() <= LINE_R {
                    return Some(HitPart::Body);
                }
            }
            DrawingKind::TrendLine {
                start,
                end,
                extend_right,
            } => {
                let a = transform.data_to_screen(start.ts_ms, start.price);
                let b = transform.data_to_screen(end.ts_ms, end.price);
                let dist = if *extend_right {
                    let (left, right) = if a.x <= b.x { (a, b) } else { (b, a) };
                    if (right.x - left.x) > 1e-3 {
                        point_to_ray_dist(pos, left, right)
                    } else {
                        point_to_segment_dist(pos, a, b)
                    }
                } else {
                    point_to_segment_dist(pos, a, b)
                };
                if dist <= LINE_R {
                    return Some(HitPart::Body);
                }
            }
            DrawingKind::Rectangle { start, end, .. } => {
                let a = transform.data_to_screen(start.ts_ms, start.price);
                let b = transform.data_to_screen(end.ts_ms, end.price);
                let rect = egui::Rect::from_two_pos(a, b).expand(LINE_R);
                if rect.contains(pos) {
                    return Some(HitPart::Body);
                }
            }
            DrawingKind::PositionBox {
                entry,
                stop_price,
                target_price,
                end_ts_ms,
                ..
            } => {
                let x0 = transform.time_to_x(entry.ts_ms as f64);
                let x1 = transform.time_to_x(*end_ts_ms as f64);
                let y_tp = transform.price_to_y(*target_price);
                let y_sl = transform.price_to_y(*stop_price);
                let y_en = transform.price_to_y(entry.price);
                let rect = egui::Rect::from_min_max(
                    Pos2::new(x0.min(x1), y_tp.min(y_sl).min(y_en)),
                    Pos2::new(x0.max(x1), y_tp.max(y_sl).max(y_en)),
                )
                .expand(BOX_EXPAND);
                if rect.contains(pos) {
                    return Some(HitPart::Body);
                }
            }
        }
        None
    }

    /// 命中优先级：控制点(4) > 直线/水平线(3) > 矩形边框/仓位盒入场线(2) > 区域内部(1)
    /// 确保画在矩形/仓位盒内部的趋势线或水平线始终优先被点选与拖拽
    pub fn hit_priority(&self, part: HitPart, pos: Pos2, transform: &ChartTransform) -> u8 {
        if matches!(part, HitPart::Handle(_)) {
            return 4;
        }
        match &self.kind {
            DrawingKind::HorizontalLine { .. } | DrawingKind::TrendLine { .. } => 3,
            DrawingKind::Rectangle { start, end, .. } => {
                let a = transform.data_to_screen(start.ts_ms, start.price);
                let b = transform.data_to_screen(end.ts_ms, end.price);
                let rect = egui::Rect::from_two_pos(a, b);
                let near_edge = (pos.x - rect.left()).abs() <= 7.0
                    || (pos.x - rect.right()).abs() <= 7.0
                    || (pos.y - rect.top()).abs() <= 7.0
                    || (pos.y - rect.bottom()).abs() <= 7.0;
                if near_edge {
                    2
                } else {
                    1
                }
            }
            DrawingKind::PositionBox { entry, .. } => {
                let y_en = transform.price_to_y(entry.price);
                if (pos.y - y_en).abs() <= 7.0 {
                    2
                } else {
                    1
                }
            }
        }
    }

    pub fn move_handle(
        &mut self,
        handle_idx: usize,
        anchor: Anchor,
        shift_held: bool,
        log_scale: bool,
    ) {
        match &mut self.kind {
            DrawingKind::HorizontalLine { price, start_ts_ms } => {
                *price = anchor.price.max(1e-9);
                if start_ts_ms.is_some() {
                    *start_ts_ms = Some(anchor.ts_ms);
                }
            }
            DrawingKind::TrendLine { start, end, .. } => match handle_idx {
                0 => {
                    *start = anchor;
                    if shift_held {
                        start.price = end.price;
                    }
                }
                _ => {
                    *end = anchor;
                    if shift_held {
                        end.price = start.price;
                    }
                }
            },
            DrawingKind::Rectangle { start, end, .. } => match handle_idx {
                0 => *start = anchor,
                1 => {
                    end.ts_ms = anchor.ts_ms;
                    start.price = anchor.price;
                }
                2 => *end = anchor,
                _ => {
                    start.ts_ms = anchor.ts_ms;
                    end.price = anchor.price;
                }
            },
            DrawingKind::PositionBox {
                is_long,
                entry,
                stop_price,
                target_price,
                end_ts_ms,
                ..
            } => match handle_idx {
                0 => {
                    let dt = anchor.ts_ms - entry.ts_ms;
                    let old_entry = entry.price.max(1e-9);
                    let new_entry = anchor.price.max(1e-9);
                    let shift_p = |p: f64| -> f64 {
                        if log_scale {
                            (p * (new_entry / old_entry)).max(1e-9)
                        } else {
                            (p + (new_entry - old_entry)).max(1e-9)
                        }
                    };
                    entry.ts_ms = anchor.ts_ms;
                    entry.price = new_entry;
                    *end_ts_ms += dt;
                    *stop_price = shift_p(*stop_price);
                    *target_price = shift_p(*target_price);
                }
                1 => {
                    let eps = (entry.price * 1e-6).max(1e-9);
                    *target_price = if *is_long {
                        anchor.price.max(entry.price + eps)
                    } else {
                        anchor.price.clamp(1e-9, (entry.price - eps).max(1e-9))
                    };
                }
                2 => {
                    let eps = (entry.price * 1e-6).max(1e-9);
                    *stop_price = if *is_long {
                        anchor.price.clamp(1e-9, (entry.price - eps).max(1e-9))
                    } else {
                        anchor.price.max(entry.price + eps)
                    };
                }
                _ => *end_ts_ms = anchor.ts_ms.max(entry.ts_ms.saturating_add(1)),
            },
        }
    }

    pub fn translate(
        &mut self,
        delta_ts_ms: i64,
        start_price: f64,
        cur_price: f64,
        log_scale: bool,
    ) {
        let shift_price = |p: f64| -> f64 {
            if log_scale {
                let ratio = cur_price.max(1e-9) / start_price.max(1e-9);
                (p * ratio).max(1e-9)
            } else {
                (p + (cur_price - start_price)).max(1e-9)
            }
        };

        match &mut self.kind {
            DrawingKind::HorizontalLine { price, start_ts_ms } => {
                *price = shift_price(*price);
                if let Some(ts) = start_ts_ms {
                    *ts += delta_ts_ms;
                }
            }
            DrawingKind::TrendLine { start, end, .. }
            | DrawingKind::Rectangle { start, end, .. } => {
                start.ts_ms += delta_ts_ms;
                start.price = shift_price(start.price);
                end.ts_ms += delta_ts_ms;
                end.price = shift_price(end.price);
            }
            DrawingKind::PositionBox {
                entry,
                stop_price,
                target_price,
                end_ts_ms,
                ..
            } => {
                entry.ts_ms += delta_ts_ms;
                entry.price = shift_price(entry.price);
                *end_ts_ms += delta_ts_ms;
                *stop_price = shift_price(*stop_price);
                *target_price = shift_price(*target_price);
            }
        }
    }
}

fn point_to_line_dist(p: Pos2, a: Pos2, b: Pos2, ray: bool) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-6 {
        return p.distance(a);
    }
    let raw_t = (p - a).dot(ab) / len_sq;
    let t = if ray {
        raw_t.max(0.0)
    } else {
        raw_t.clamp(0.0, 1.0)
    };
    p.distance(a + ab * t)
}

pub fn point_to_segment_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    point_to_line_dist(p, a, b, false)
}

pub fn point_to_ray_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    point_to_line_dist(p, a, b, true)
}

pub fn snap_to_ohlc(
    cursor: Pos2,
    candles: &[Candle],
    transform: &ChartTransform,
    interval_ms: i64,
    max_px_dist: f32,
) -> Option<(Anchor, Pos2)> {
    if candles.is_empty() {
        return None;
    }
    let ts = transform.x_to_time(cursor.x) as i64;
    let center_idx = candles
        .partition_point(|c| c.open_time < ts)
        .min(candles.len() - 1);
    let t_left = transform.x_to_time(cursor.x - max_px_dist).floor() as i64 - interval_ms;
    let t_right = transform.x_to_time(cursor.x + max_px_dist).ceil() as i64 + interval_ms;
    let start_idx = candles
        .partition_point(|c| c.open_time < t_left)
        .max(center_idx.saturating_sub(12));
    let end_idx = (center_idx + 12).min(candles.len() - 1);

    let mut best: Option<(i64, f64, Pos2, f32)> = None;
    for c in &candles[start_idx..=end_idx] {
        if c.open_time > t_right {
            break;
        }
        let x = transform.time_to_x(c.open_time as f64);
        if (x - cursor.x).abs() > max_px_dist {
            continue;
        }
        for p in [c.high, c.low, c.open, c.close] {
            let pos = Pos2::new(x, transform.price_to_y(p));
            let dist = cursor.distance(pos);
            if dist <= max_px_dist && best.is_none_or(|b| dist < b.3) {
                best = Some((c.open_time, p, pos, dist));
            }
        }
    }
    best.map(|(ts_ms, price, pos, _)| (Anchor { ts_ms, price }, pos))
}

#[derive(Debug, Default)]
pub struct DrawingStore {
    pub items: Vec<Drawing>,
    next_id: u64,
    undo_stack: VecDeque<Vec<Drawing>>,
    redo_stack: Vec<Vec<Drawing>>,
}

impl DrawingStore {
    pub fn new_empty() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Self {
        let items: Vec<Drawing> = load_json(path).unwrap_or_default();
        let next_id = items.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        Self {
            items,
            next_id,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn save(&self, path: &Path) {
        let _ = save_json(path, &self.items);
    }

    pub fn push_undo_snapshot(&mut self) {
        self.undo_stack.push_back(self.items.clone());
        if self.undo_stack.len() > MAX_UNDO {
            self.undo_stack.pop_front();
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop_back() {
            self.redo_stack.push(self.items.clone());
            self.items = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push_back(self.items.clone());
            self.items = next;
            true
        } else {
            false
        }
    }

    pub fn add(&mut self, symbol: &str, kind: DrawingKind, style: DrawingStyle) -> u64 {
        self.push_undo_snapshot();
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Drawing {
            id,
            symbol: symbol.to_uppercase(),
            kind,
            style,
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        });
        id
    }

    pub fn remove(&mut self, id: u64) -> bool {
        if let Some(pos) = self.items.iter().position(|d| d.id == id) {
            self.push_undo_snapshot();
            self.items.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn clear_symbol(&mut self, symbol: &str) -> bool {
        let before = self.items.len();
        if self
            .items
            .iter()
            .any(|d| d.symbol.eq_ignore_ascii_case(symbol))
        {
            self.push_undo_snapshot();
            self.items
                .retain(|d| !d.symbol.eq_ignore_ascii_case(symbol));
            return self.items.len() != before;
        }
        false
    }

    pub fn duplicate(&mut self, id: u64, offset_ts_ms: i64, offset_price: f64) -> Option<u64> {
        let mut cloned = self.get(id)?.clone();
        self.push_undo_snapshot();
        let new_id = self.next_id;
        self.next_id += 1;
        cloned.id = new_id;
        cloned.locked = false;
        match &mut cloned.kind {
            DrawingKind::HorizontalLine { price, start_ts_ms } => {
                *price = (*price + offset_price).max(1e-9);
                if let Some(ts) = start_ts_ms {
                    *ts += offset_ts_ms;
                }
            }
            DrawingKind::TrendLine { start, end, .. }
            | DrawingKind::Rectangle { start, end, .. } => {
                start.ts_ms += offset_ts_ms;
                end.ts_ms += offset_ts_ms;
            }
            DrawingKind::PositionBox {
                entry, end_ts_ms, ..
            } => {
                entry.ts_ms += offset_ts_ms;
                *end_ts_ms += offset_ts_ms;
            }
        }
        self.items.push(cloned);
        Some(new_id)
    }

    pub fn get(&self, id: u64) -> Option<&Drawing> {
        self.items.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Drawing> {
        self.items.iter_mut().find(|d| d.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::Viewport;
    use egui::Rect;

    fn test_transform() -> ChartTransform {
        ChartTransform::new(
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1000.0, 500.0)),
            Viewport {
                t_min: 1_000_000.0,
                t_max: 2_000_000.0,
                p_min: 100.0,
                p_max: 200.0,
                auto_fit_y: false,
                log_scale: false,
            },
        )
    }

    #[test]
    fn test_position_metrics() {
        let m = calc_position_metrics(true, 100.0, 95.0, 115.0, 100.0);
        assert!((m.rr_ratio - 3.0).abs() < 1e-6);
        assert!((m.stop_pct - 5.0).abs() < 1e-6);
        assert!((m.target_pct - 15.0).abs() < 1e-6);
        assert!((m.position_usdt - 2000.0).abs() < 1e-6);
        assert!((m.qty - 20.0).abs() < 1e-6);

        let short_m = calc_position_metrics(false, 100.0, 105.0, 85.0, 100.0);
        assert!((short_m.rr_ratio - 3.0).abs() < 1e-6);
        // 反向价格不应算出正盈亏比
        let inverted = calc_position_metrics(true, 100.0, 105.0, 90.0, 100.0);
        assert_eq!(inverted.rr_ratio, 0.0);
        assert_eq!(inverted.position_usdt, 0.0);
    }

    #[test]
    fn test_position_box_handle_clamping_and_trendline_extend_right() {
        let mut pos = Drawing {
            id: 1,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::PositionBox {
                is_long: true,
                entry: Anchor {
                    ts_ms: 1_500_000,
                    price: 100.0,
                },
                stop_price: 95.0,
                target_price: 110.0,
                end_ts_ms: 1_600_000,
                risk_usdt: 100.0,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        // 尝试把多单 TP 拖到入场下方、SL 拖到入场上方，均应被钳制
        pos.move_handle(
            1,
            Anchor {
                ts_ms: 1_550_000,
                price: 80.0,
            },
            false,
            false,
        );
        pos.move_handle(
            2,
            Anchor {
                ts_ms: 1_550_000,
                price: 120.0,
            },
            false,
            false,
        );
        if let DrawingKind::PositionBox {
            stop_price,
            target_price,
            ..
        } = pos.kind
        {
            assert!(target_price > 100.0);
            assert!(stop_price < 100.0);
        }

        // 从右往左画的趋势线开启 extend_right 时应向右延长而不是向左产生幽灵命中区
        let tf = test_transform();
        let tl = Drawing {
            id: 2,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::TrendLine {
                start: Anchor {
                    ts_ms: 1_600_000,
                    price: 150.0,
                },
                end: Anchor {
                    ts_ms: 1_400_000,
                    price: 150.0,
                },
                extend_right: true,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        let y = tf.price_to_y(150.0);
        assert_eq!(
            tl.hit_test(Pos2::new(tf.time_to_x(1_800_000.0), y), &tf),
            Some(HitPart::Body)
        );
        assert_eq!(
            tl.hit_test(Pos2::new(tf.time_to_x(1_200_000.0), y), &tf),
            None
        );
    }

    #[test]
    fn test_hit_testing_and_magnet() {
        let tf = test_transform();
        let hline = Drawing {
            id: 1,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::HorizontalLine {
                price: 150.0,
                start_ts_ms: None,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        let y = tf.price_to_y(150.0);
        assert_eq!(
            hline.hit_test(Pos2::new(200.0, y + 2.0), &tf),
            Some(HitPart::Body)
        );
        assert_eq!(hline.hit_test(Pos2::new(200.0, y + 30.0), &tf), None);

        let candles = vec![Candle {
            open_time: 1_500_000,
            open: 140.0,
            high: 160.0,
            low: 130.0,
            close: 150.0,
            volume: 10.0,
            close_time: 1_559_999,
        }];
        let near_high = Pos2::new(tf.time_to_x(1_500_000.0) + 2.0, tf.price_to_y(160.0) + 3.0);
        let snapped = snap_to_ohlc(near_high, &candles, &tf, 60_000, 24.0).expect("should snap");
        assert!((snapped.0.price - 160.0).abs() < 1e-9);
    }

    #[test]
    fn test_undo_redo_and_json_roundtrip() {
        let mut store = DrawingStore::default();
        let id = store.add(
            "BTCUSDT",
            DrawingKind::HorizontalLine {
                price: 95000.0,
                start_ts_ms: None,
            },
            DrawingStyle::default(),
        );
        assert_eq!(store.items.len(), 1);
        assert!(store.undo());
        assert_eq!(store.items.len(), 0);
        assert!(store.redo());
        assert_eq!(store.items.len(), 1);
        assert_eq!(store.items[0].id, id);

        let path = std::env::temp_dir().join("my_rust_tv_test_drawings.json");
        store.save(&path);
        let loaded = DrawingStore::load(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].symbol, "BTCUSDT");
    }

    #[test]
    fn test_rectangle_four_corner_handles_and_position_width_clamp() {
        let tf = test_transform();
        let mut rect = Drawing {
            id: 1,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::Rectangle {
                start: Anchor {
                    ts_ms: 1_200_000,
                    price: 160.0,
                },
                end: Anchor {
                    ts_ms: 1_600_000,
                    price: 130.0,
                },
                show_midline: true,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        assert_eq!(rect.handles(&tf).as_slice().len(), 4);
        // 拖拽右上角(1)应仅修改 end.ts_ms 和 start.price
        rect.move_handle(
            1,
            Anchor {
                ts_ms: 1_700_000,
                price: 175.0,
            },
            false,
            false,
        );
        // 拖拽左下角(3)应仅修改 start.ts_ms 和 end.price
        rect.move_handle(
            3,
            Anchor {
                ts_ms: 1_150_000,
                price: 120.0,
            },
            false,
            false,
        );
        if let DrawingKind::Rectangle { start, end, .. } = rect.kind {
            assert_eq!(start.ts_ms, 1_150_000);
            assert!((start.price - 175.0).abs() < 1e-9);
            assert_eq!(end.ts_ms, 1_700_000);
            assert!((end.price - 120.0).abs() < 1e-9);
        }

        // 仓位盒右侧宽度手柄拖到入场时间左侧时应钳制不反转
        let mut pos = Drawing {
            id: 2,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::PositionBox {
                is_long: true,
                entry: Anchor {
                    ts_ms: 1_500_000,
                    price: 150.0,
                },
                stop_price: 145.0,
                target_price: 160.0,
                end_ts_ms: 1_600_000,
                risk_usdt: 100.0,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        pos.move_handle(
            3,
            Anchor {
                ts_ms: 1_300_000,
                price: 150.0,
            },
            false,
            false,
        );
        if let DrawingKind::PositionBox {
            entry, end_ts_ms, ..
        } = pos.kind
        {
            assert!(end_ts_ms > entry.ts_ms);
        }
    }

    #[test]
    fn test_hit_priority_multi_candle_magnet_and_duplicate() {
        let tf = test_transform();
        let rect = Drawing {
            id: 1,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::Rectangle {
                start: Anchor {
                    ts_ms: 1_200_000,
                    price: 180.0,
                },
                end: Anchor {
                    ts_ms: 1_800_000,
                    price: 120.0,
                },
                show_midline: false,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        let line = Drawing {
            id: 2,
            symbol: "BTCUSDT".into(),
            kind: DrawingKind::HorizontalLine {
                price: 150.0,
                start_ts_ms: None,
            },
            style: DrawingStyle::default(),
            visible_tfs: u16::MAX,
            locked: false,
            note: String::new(),
        };
        let center_pos = tf.data_to_screen(1_500_000, 150.0);
        assert!(
            line.hit_priority(HitPart::Body, center_pos, &tf)
                > rect.hit_priority(HitPart::Body, center_pos, &tf)
        );

        // 相邻 K 线高点磁吸：光标 x 更靠近 c0，但 y 紧贴相邻 c1 的高点
        let candles = vec![
            Candle {
                open_time: 1_500_000,
                open: 120.0,
                high: 125.0,
                low: 115.0,
                close: 122.0,
                volume: 10.0,
                close_time: 1_509_999,
            },
            Candle {
                open_time: 1_510_000,
                open: 122.0,
                high: 165.0,
                low: 120.0,
                close: 160.0,
                volume: 10.0,
                close_time: 1_519_999,
            },
        ];
        let cursor = Pos2::new(tf.time_to_x(1_502_000.0), tf.price_to_y(165.0) + 1.0);
        let snapped =
            snap_to_ohlc(cursor, &candles, &tf, 10_000, 24.0).expect("should snap neighbor");
        assert_eq!(snapped.0.ts_ms, 1_510_000);
        assert!((snapped.0.price - 165.0).abs() < 1e-9);

        let mut store = DrawingStore::default();
        let orig = store.add("BTCUSDT", line.kind, DrawingStyle::default());
        let dup = store.duplicate(orig, 60_000, 2.0).expect("duplicate id");
        assert_eq!(store.items.len(), 2);
        assert_ne!(orig, dup);
        assert!(store.undo());
        assert_eq!(store.items.len(), 1);
    }
}
