use crate::model::{visible_candle_slice, Candle};
use egui::{Pos2, Rect};

const MIN_PRICE: f64 = 1e-9;

#[derive(Debug, Clone, Copy)]
pub struct Viewport {
    pub t_min: f64,
    pub t_max: f64,
    pub p_min: f64,
    pub p_max: f64,
    pub auto_fit_y: bool,
    pub log_scale: bool,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            t_min: 0.0,
            t_max: 1000.0,
            p_min: 1.0,
            p_max: 100.0,
            auto_fit_y: true,
            log_scale: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ChartTransform {
    pub rect: Rect,
    pub viewport: Viewport,
    inv_t_span: f64,
    p_lo_mapped: f64,
    p_span_mapped: f64,
    inv_p_span: f64,
}

impl ChartTransform {
    pub fn new(rect: Rect, viewport: Viewport) -> Self {
        let mut tf = Self {
            rect,
            viewport,
            inv_t_span: 1.0,
            p_lo_mapped: 0.0,
            p_span_mapped: 1.0,
            inv_p_span: 1.0,
        };
        tf.refresh_cache();
        tf
    }

    #[inline]
    fn refresh_cache(&mut self) {
        self.inv_t_span = 1.0 / (self.viewport.t_max - self.viewport.t_min).max(1.0);
        let lo = self.map_p(self.viewport.p_min);
        let hi = self.map_p(self.viewport.p_max);
        let span = (hi - lo).max(1e-12);
        self.p_lo_mapped = lo;
        self.p_span_mapped = span;
        self.inv_p_span = 1.0 / span;
    }

    #[inline]
    pub fn set_log_scale(&mut self, log_scale: bool) {
        self.viewport.log_scale = log_scale;
        self.refresh_cache();
    }

    #[inline]
    pub fn time_to_x(&self, ts_ms: f64) -> f32 {
        let norm = (ts_ms - self.viewport.t_min) * self.inv_t_span;
        self.rect.left() + (norm as f32) * self.rect.width()
    }

    #[inline]
    pub fn x_to_time(&self, x: f32) -> f64 {
        let w = self.rect.width().max(1.0) as f64;
        let norm = (x - self.rect.left()) as f64 / w;
        self.viewport.t_min + norm * (self.viewport.t_max - self.viewport.t_min)
    }

    #[inline]
    fn map_p(&self, price: f64) -> f64 {
        if self.viewport.log_scale {
            price.max(MIN_PRICE).ln()
        } else {
            price
        }
    }

    #[inline]
    fn unmap_p(&self, mapped: f64) -> f64 {
        if self.viewport.log_scale {
            mapped.exp()
        } else {
            mapped
        }
    }

    #[inline]
    pub fn price_to_y(&self, price: f64) -> f32 {
        let norm = (self.map_p(price) - self.p_lo_mapped) * self.inv_p_span;
        self.rect.bottom() - (norm as f32) * self.rect.height()
    }

    #[inline]
    pub fn y_to_price(&self, y: f32) -> f64 {
        let h = self.rect.height().max(1.0) as f64;
        let norm = (self.rect.bottom() - y) as f64 / h;
        self.unmap_p(self.p_lo_mapped + norm * self.p_span_mapped)
    }

    #[inline]
    pub fn data_to_screen(&self, ts_ms: i64, price: f64) -> Pos2 {
        Pos2::new(self.time_to_x(ts_ms as f64), self.price_to_y(price))
    }

    pub fn zoom_x(&mut self, anchor_x: f32, factor: f64, interval_ms: i64) {
        let anchor_t = self.x_to_time(anchor_x);
        let old_span = (self.viewport.t_max - self.viewport.t_min).max(1.0);
        let min_span = (interval_ms as f64) * 10.0;
        let max_span = (interval_ms as f64) * 5000.0;
        let new_span = (old_span * factor).clamp(min_span, max_span);
        let ratio = ((anchor_x - self.rect.left()) / self.rect.width().max(1.0)) as f64;
        self.viewport.t_min = anchor_t - ratio * new_span;
        self.viewport.t_max = self.viewport.t_min + new_span;
        self.refresh_cache();
    }

    pub fn zoom_y(&mut self, anchor_y: f32, factor: f64) {
        self.viewport.auto_fit_y = false;
        let anchor_p = self.map_p(self.y_to_price(anchor_y));
        let span = self.p_span_mapped.max(1e-9);
        let new_span = (span * factor).max(1e-9);
        let ratio = ((self.rect.bottom() - anchor_y) / self.rect.height().max(1.0)) as f64;
        let new_lo = anchor_p - ratio * new_span;
        let new_hi = new_lo + new_span;
        self.viewport.p_min = self.unmap_p(new_lo).max(MIN_PRICE);
        self.viewport.p_max = self.unmap_p(new_hi).max(self.viewport.p_min + MIN_PRICE);
        self.refresh_cache();
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        let w = self.rect.width().max(1.0) as f64;
        let dt = -(dx as f64 / w) * (self.viewport.t_max - self.viewport.t_min);
        self.viewport.t_min += dt;
        self.viewport.t_max += dt;

        if !self.viewport.auto_fit_y {
            let h = self.rect.height().max(1.0) as f64;
            let dp = (dy as f64 / h) * self.p_span_mapped;
            let new_lo = self.p_lo_mapped + dp;
            let new_hi = self.p_lo_mapped + self.p_span_mapped + dp;
            let p_min = self.unmap_p(new_lo);
            let p_max = self.unmap_p(new_hi);
            if p_min > MIN_PRICE && p_max > p_min {
                self.viewport.p_min = p_min;
                self.viewport.p_max = p_max;
            }
        }
        self.refresh_cache();
    }

    pub fn fit_y_to_candles(&mut self, candles: &[Candle]) {
        let visible = visible_candle_slice(candles, self.viewport.t_min, self.viewport.t_max);
        let (mut lo, mut hi) = if visible.is_empty() {
            match candles.last() {
                Some(last) => (last.low, last.high),
                None => return,
            }
        } else {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            for c in visible {
                lo = lo.min(c.low);
                hi = hi.max(c.high);
            }
            (lo, hi)
        };
        if (hi - lo).abs() < 1e-9 {
            let pad = (hi * 0.01).max(1e-4);
            lo -= pad;
            hi += pad;
        }
        if self.viewport.log_scale {
            let lo_ln = lo.max(MIN_PRICE).ln();
            let hi_ln = hi.max(MIN_PRICE).ln();
            let span = (hi_ln - lo_ln).max(1e-6);
            self.viewport.p_min = (lo_ln - span * 0.22).exp().max(MIN_PRICE);
            self.viewport.p_max = (hi_ln + span * 0.08).exp();
        } else {
            let span = hi - lo;
            self.viewport.p_min = (lo - span * 0.22).max(MIN_PRICE);
            self.viewport.p_max = hi + span * 0.08;
        }
        self.refresh_cache();
    }

    pub fn reset_view(&mut self, candles: &[Candle], interval_ms: i64) {
        let Some(last) = candles.last() else {
            return;
        };
        let last_ts = last.open_time as f64;
        let bars = candles.len().min(120) as f64;
        let step = interval_ms as f64;
        self.viewport.t_min = last_ts - bars * step;
        self.viewport.t_max = last_ts + 15.0 * step;
        self.viewport.auto_fit_y = true;
        self.fit_y_to_candles(candles);
    }
}

pub fn nice_step(range: f64, target_ticks: usize) -> f64 {
    if range <= 0.0 || target_ticks == 0 {
        return 1.0;
    }
    let rough = range / target_ticks as f64;
    let exp = rough.log10().floor();
    let pow10 = 10f64.powf(exp);
    let frac = rough / pow10;
    let nice_frac = if frac <= 1.5 {
        1.0
    } else if frac <= 3.0 {
        2.0
    } else if frac <= 7.0 {
        5.0
    } else {
        10.0
    };
    nice_frac * pow10
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_transform(log_scale: bool) -> ChartTransform {
        ChartTransform::new(
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1000.0, 500.0)),
            Viewport {
                t_min: 1_700_000_000_000.0,
                t_max: 1_700_003_600_000.0,
                p_min: 30_000.0,
                p_max: 40_000.0,
                auto_fit_y: false,
                log_scale,
            },
        )
    }

    #[test]
    fn test_linear_and_log_roundtrip() {
        for log in [false, true] {
            let tf = sample_transform(log);
            let ts = 1_700_001_800_000.0;
            let x = tf.time_to_x(ts);
            assert!((tf.x_to_time(x) - ts).abs() < 1.0);

            let p = 34_567.89;
            let y = tf.price_to_y(p);
            assert!((tf.y_to_price(y) - p).abs() < 1e-2);
        }
    }

    #[test]
    fn test_zoom_x_keeps_anchor_stationary() {
        let mut tf = sample_transform(false);
        let anchor_x = 350.0;
        let before_t = tf.x_to_time(anchor_x);
        tf.zoom_x(anchor_x, 0.5, 60_000);
        let after_t = tf.x_to_time(anchor_x);
        assert!((before_t - after_t).abs() < 1.0);
    }

    #[test]
    fn test_zoom_y_keeps_anchor_stationary() {
        for log in [false, true] {
            let mut tf = sample_transform(log);
            let anchor_y = 180.0;
            let before_p = tf.y_to_price(anchor_y);
            tf.zoom_y(anchor_y, 0.7);
            let after_p = tf.y_to_price(anchor_y);
            assert!((before_p - after_p).abs() < 1e-2);
            assert!(!tf.viewport.auto_fit_y);
        }
    }

    #[test]
    fn test_cross_timeframe_anchor_consistency() {
        let anchor_ts = 1_700_001_800_000i64;
        let anchor_price = 35_000.0;
        let tf_15m = sample_transform(false);
        let tf_4h = ChartTransform::new(
            tf_15m.rect,
            Viewport {
                t_min: 1_699_900_000_000.0,
                t_max: 1_700_100_000_000.0,
                ..tf_15m.viewport
            },
        );
        let p1 = tf_15m.data_to_screen(anchor_ts, anchor_price);
        let p2 = tf_4h.data_to_screen(anchor_ts, anchor_price);
        assert!((p1.y - p2.y).abs() < 1e-3);
        assert!((tf_4h.x_to_time(p2.x) - anchor_ts as f64).abs() < 100.0);
    }
}
