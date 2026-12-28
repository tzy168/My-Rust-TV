use crate::chart::EmaConfig;
use crate::drawing::DrawingStore;
use crate::model::Candle;
use crate::theme::{
    contrast_fg, draw_pause_icon, draw_play_icon, draw_scissors_icon, draw_shuffle_icon,
    draw_step_back_icon, draw_step_forward_icon, ThemePalette,
};
use crate::transform::{ChartTransform, Viewport};
use chrono::{Local, TimeZone};
use egui::{Color32, FontId, Frame, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplaySpeed {
    X05,
    #[default]
    X1,
    X2,
    X4,
    X8,
}

impl ReplaySpeed {
    pub fn label(self) -> &'static str {
        match self {
            Self::X05 => "0.5x",
            Self::X1 => "1x",
            Self::X2 => "2x",
            Self::X4 => "4x",
            Self::X8 => "8x",
        }
    }

    pub fn interval(self) -> Duration {
        match self {
            Self::X05 => Duration::from_millis(2000),
            Self::X1 => Duration::from_millis(1000),
            Self::X2 => Duration::from_millis(500),
            Self::X4 => Duration::from_millis(250),
            Self::X8 => Duration::from_millis(125),
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::X05 => Self::X1,
            Self::X1 => Self::X2,
            Self::X2 => Self::X4,
            Self::X4 => Self::X8,
            Self::X8 => Self::X05,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplayMode {
    #[default]
    Off,
    SelectingStart,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayChartOverlay {
    SelectingStart,
    Active {
        #[allow(dead_code)]
        cursor_idx: usize,
        #[allow(dead_code)]
        total: usize,
    },
}

pub enum ReplayControlAction {
    PickStart,
    StepBy(isize),
    TogglePlay,
    CycleSpeed,
    JumpTo(usize),
    RandomStart,
    ToggleEma,
    TogglePa,
    LoadOlderHistory,
    CancelSelecting,
    Exit,
}

pub struct ReplaySession {
    pub mode: ReplayMode,
    pub cursor_idx: usize,
    cursor_ts_ms: i64,
    pub playing: bool,
    pub speed: ReplaySpeed,
    last_step_at: Instant,
    pub drawings: DrawingStore,
    saved_ema_config: Option<EmaConfig>,
    saved_show_trade_panels: Option<bool>,
    pub auto_follow: bool,
}

impl Default for ReplaySession {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplaySession {
    pub fn new() -> Self {
        Self {
            mode: ReplayMode::Off,
            cursor_idx: 0,
            cursor_ts_ms: 0,
            playing: false,
            speed: ReplaySpeed::X1,
            last_step_at: Instant::now(),
            drawings: DrawingStore::new_empty(),
            saved_ema_config: None,
            saved_show_trade_panels: None,
            auto_follow: true,
        }
    }

    pub fn is_off(&self) -> bool {
        self.mode == ReplayMode::Off
    }

    pub fn is_selecting(&self) -> bool {
        self.mode == ReplayMode::SelectingStart
    }

    pub fn is_active(&self) -> bool {
        self.mode == ReplayMode::Active
    }

    pub fn chart_overlay(&self, total: usize) -> Option<ReplayChartOverlay> {
        match self.mode {
            ReplayMode::Off => None,
            ReplayMode::SelectingStart => Some(ReplayChartOverlay::SelectingStart),
            ReplayMode::Active => Some(ReplayChartOverlay::Active {
                cursor_idx: self.cursor_idx,
                total,
            }),
        }
    }

    /// 返回当前回放视角下允许展示的 K 线长度（无未来函数泄漏）。
    pub fn visible_len(&self, total: usize) -> usize {
        if self.mode == ReplayMode::Active && total > 0 {
            (self.cursor_idx + 1).min(total)
        } else {
            total
        }
    }

    #[cfg(test)]
    pub fn visible_candles<'a>(&self, candles: &'a [Candle]) -> &'a [Candle] {
        &candles[..self.visible_len(candles.len())]
    }

    pub fn begin_selecting(&mut self, candles: &[Candle]) -> bool {
        if candles.len() < 2 {
            return false;
        }
        self.mode = ReplayMode::SelectingStart;
        self.playing = false;
        true
    }

    pub fn cancel_selecting(&mut self) {
        if self.mode == ReplayMode::SelectingStart {
            if self.saved_ema_config.is_some() {
                self.mode = ReplayMode::Active;
            } else {
                self.mode = ReplayMode::Off;
            }
        }
    }

    /// 从指定索引开始或重设回放。若前序不足 20 根 K 线（EMA20 热身不足）返回 `true`。
    pub fn start_at_index(
        &mut self,
        candles: &[Candle],
        idx: usize,
        ema_cfg: &mut EmaConfig,
        show_trade_panels: &mut bool,
    ) -> bool {
        if candles.is_empty() {
            return false;
        }
        let clamped = idx.min(candles.len() - 1);
        if self.saved_ema_config.is_none() {
            self.saved_ema_config = Some(ema_cfg.clone());
            ema_cfg.ensure_ema20_enabled();
            self.saved_show_trade_panels = Some(*show_trade_panels);
            *show_trade_panels = false;
            self.drawings = DrawingStore::new_empty();
        }
        self.mode = ReplayMode::Active;
        self.cursor_idx = clamped;
        self.cursor_ts_ms = candles[clamped].open_time;
        self.playing = false;
        self.last_step_at = Instant::now();
        clamped < 19
    }

    pub fn pick_random_start(
        &mut self,
        candles: &[Candle],
        ema_cfg: &mut EmaConfig,
        show_trade_panels: &mut bool,
    ) -> Option<usize> {
        let len = candles.len();
        if len < 3 {
            return None;
        }
        let (lo, hi) = if len >= 140 {
            (60, len - 60)
        } else {
            let lo = (len / 3).max(1);
            let hi = (len * 2 / 3).max(lo).min(len - 1);
            (lo, hi)
        };
        let span = hi - lo + 1;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        // 简单 SplitMix 混合避免连续相近时间戳取到同一索引
        let mut z =
            nanos ^ ((self.cursor_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ len as u64;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let mut chosen = lo + (z as usize % span);
        if span > 1 && self.mode == ReplayMode::Active && chosen == self.cursor_idx {
            chosen = lo + ((chosen - lo + 1) % span);
        }
        self.start_at_index(candles, chosen, ema_cfg, show_trade_panels);
        Some(chosen)
    }

    /// 历史 K 线 `prepend` 或重拉后，基于时间戳二分查找重新对齐游标，防止截断点漂移。
    pub fn sync_after_candles_changed(&mut self, candles: &[Candle]) {
        if self.saved_ema_config.is_none() || candles.is_empty() {
            return;
        }
        let idx = match candles.binary_search_by_key(&self.cursor_ts_ms, |c| c.open_time) {
            Ok(i) => i,
            Err(i) => i.min(candles.len() - 1),
        };
        self.cursor_idx = idx;
        self.cursor_ts_ms = candles[idx].open_time;
    }

    pub fn align_viewport_to_cursor(
        &self,
        candles: &[Candle],
        viewport: &mut Viewport,
        interval_ms: i64,
    ) {
        let len = self.visible_len(candles.len());
        if len == 0 {
            return;
        }
        let slice = &candles[..len];
        let mut tf = ChartTransform::new(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0)),
            *viewport,
        );
        tf.reset_view(slice, interval_ms);
        *viewport = tf.viewport;
    }

    /// 按 `delta` 步进/回退，返回 `(是否发生移动, 是否到达最后一根)`。
    pub fn step_by(
        &mut self,
        delta: isize,
        candles: &[Candle],
        viewport: &mut Viewport,
        interval_ms: i64,
    ) -> (bool, bool) {
        if candles.is_empty() {
            self.playing = false;
            return (false, false);
        }
        let last_idx = candles.len() - 1;
        let target = (self.cursor_idx as isize + delta).clamp(0, last_idx as isize) as usize;
        let moved = target != self.cursor_idx;
        self.cursor_idx = target;
        self.cursor_ts_ms = candles[target].open_time;
        self.last_step_at = Instant::now();
        let reached_end = target >= last_idx;
        if reached_end {
            self.playing = false;
        }
        if moved && self.auto_follow {
            self.follow_viewport(candles, viewport, interval_ms);
        }
        (moved, reached_end)
    }

    pub fn jump_to(
        &mut self,
        idx: usize,
        candles: &[Candle],
        viewport: &mut Viewport,
        interval_ms: i64,
    ) -> bool {
        if candles.is_empty() {
            return false;
        }
        let last_idx = candles.len() - 1;
        let target = idx.min(last_idx);
        let moved = target != self.cursor_idx;
        self.cursor_idx = target;
        self.cursor_ts_ms = candles[target].open_time;
        self.last_step_at = Instant::now();
        let reached_end = target >= last_idx;
        if reached_end {
            self.playing = false;
        }
        if moved && self.auto_follow {
            self.follow_viewport(candles, viewport, interval_ms);
        }
        reached_end
    }

    fn follow_viewport(&self, candles: &[Candle], viewport: &mut Viewport, interval_ms: i64) {
        let len = self.visible_len(candles.len());
        if len == 0 {
            return;
        }
        let cur_ts = candles[len - 1].open_time as f64;
        let step = interval_ms.max(1) as f64;
        if cur_ts > viewport.t_max - 4.0 * step || cur_ts < viewport.t_min + 2.0 * step {
            let span = (viewport.t_max - viewport.t_min).max(10.0 * step);
            let pad = (span * 0.15).max(8.0 * step);
            viewport.t_max = cur_ts + pad;
            viewport.t_min = viewport.t_max - span;
        }
        if viewport.auto_fit_y {
            let mut tf = ChartTransform::new(
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0)),
                *viewport,
            );
            tf.fit_y_to_candles(&candles[..len]);
            *viewport = tf.viewport;
        }
    }

    pub fn toggle_play(&mut self, candles: &[Candle]) -> bool {
        if self.mode != ReplayMode::Active || candles.is_empty() {
            return false;
        }
        if !self.playing && self.cursor_idx >= candles.len() - 1 {
            return false;
        }
        self.playing = !self.playing;
        self.last_step_at = Instant::now();
        self.playing
    }

    pub fn tick_autoplay(
        &mut self,
        ctx: &egui::Context,
        candles: &[Candle],
        viewport: &mut Viewport,
        interval_ms: i64,
    ) -> bool {
        if self.mode != ReplayMode::Active || !self.playing {
            return false;
        }
        let dur = self.speed.interval();
        let elapsed = self.last_step_at.elapsed();
        if elapsed >= dur {
            let (_, reached_end) = self.step_by(1, candles, viewport, interval_ms);
            if self.playing {
                ctx.request_repaint_after(dur);
            }
            reached_end
        } else {
            ctx.request_repaint_after(dur - elapsed);
            false
        }
    }

    pub fn exit(&mut self, ema_cfg: &mut EmaConfig, show_trade_panels: &mut bool) {
        if let Some(prev_ema) = self.saved_ema_config.take() {
            *ema_cfg = prev_ema;
        }
        if let Some(prev_trade) = self.saved_show_trade_panels.take() {
            *show_trade_panels = prev_trade;
        }
        self.mode = ReplayMode::Off;
        self.playing = false;
        self.drawings = DrawingStore::new_empty();
    }
}

fn format_replay_time(ts_ms: i64) -> String {
    Local
        .timestamp_millis_opt(ts_ms)
        .single()
        .map(|dt| dt.format("%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn replay_icon_btn(
    ui: &mut egui::Ui,
    active: bool,
    enabled: bool,
    tooltip: &str,
    palette: &ThemePalette,
    paint_icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::splat(26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let bg = if active {
            palette.accent
        } else if enabled && resp.hovered() {
            palette.hover_bg
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, Rounding::same(6.0), bg);
        }
        let fg = if active {
            contrast_fg(palette.accent)
        } else if !enabled {
            palette.text_muted.linear_multiply(0.55)
        } else if resp.hovered() {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        paint_icon(ui.painter(), rect.shrink(6.0), fg);
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

fn replay_pill_btn(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    enabled: bool,
    tooltip: &str,
    palette: &ThemePalette,
) -> egui::Response {
    let fg = if active {
        palette.active_text
    } else if !enabled {
        palette.text_muted
    } else {
        palette.text_primary
    };
    let fill = if active {
        palette.active_fill
    } else {
        palette.surface_bg
    };
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).size(11.0).color(fg))
            .fill(fill)
            .stroke(Stroke::new(
                1.0_f32,
                if active {
                    palette.accent.linear_multiply(0.45)
                } else {
                    palette.border
                },
            ))
            .rounding(Rounding::same(6.0))
            .min_size(Vec2::new(34.0, 24.0)),
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

pub fn render_selecting_banner(
    ctx: &egui::Context,
    plot_rect: Rect,
    loading_older: bool,
    no_more_older: bool,
    palette: &ThemePalette,
) -> Option<ReplayControlAction> {
    let mut action = None;
    let compact = plot_rect.width() < 560.0;
    let center_x = plot_rect.center().x;
    let top_y =
        (plot_rect.top() + if compact { 44.0 } else { 38.0 }).min(plot_rect.bottom() - 48.0);
    let max_w = (plot_rect.width() - 16.0).max(260.0);

    egui::Area::new(egui::Id::new("replay_selecting_banner"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(Pos2::new(center_x, top_y))
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            Frame::none()
                .fill(palette.panel_bg.linear_multiply(0.96))
                .stroke(Stroke::new(1.0_f32, palette.accent.linear_multiply(0.65)))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(10.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let hint = if compact {
                            "点击 K 线设起点"
                        } else {
                            "点击图表任意 K 线设为回放起点"
                        };
                        ui.label(
                            RichText::new(hint)
                                .size(11.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if replay_pill_btn(
                            ui,
                            "随机起点",
                            false,
                            true,
                            "在历史 K 线中随机选择回放起点进行盲测",
                            palette,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::RandomStart);
                        }
                        let older_lbl = if loading_older {
                            "加载中..."
                        } else if no_more_older {
                            "已最早"
                        } else {
                            "更早历史"
                        };
                        if replay_pill_btn(
                            ui,
                            older_lbl,
                            false,
                            !loading_older && !no_more_older,
                            "向前加载更多历史 K 线",
                            palette,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::LoadOlderHistory);
                        }
                        if replay_pill_btn(ui, "取消", false, true, "取消选择起点 (Esc)", palette)
                            .clicked()
                        {
                            action = Some(ReplayControlAction::CancelSelecting);
                        }
                    });
                });
        });

    action
}

#[allow(clippy::too_many_arguments)]
pub fn render_replay_controls(
    ctx: &egui::Context,
    plot_rect: Rect,
    session: &ReplaySession,
    candles: &[Candle],
    ema_enabled: bool,
    pa_enabled: bool,
    touch_bottom_occupied: bool,
    palette: &ThemePalette,
) -> Option<ReplayControlAction> {
    if candles.is_empty() {
        return None;
    }
    let mut action = None;
    let total = candles.len();
    let cur_idx = session.cursor_idx.min(total - 1);
    let compact = plot_rect.width() < 660.0;
    let bottom_pad = if touch_bottom_occupied { 58.0 } else { 12.0 };
    let anchor_pos = Pos2::new(plot_rect.center().x, plot_rect.bottom() - bottom_pad);
    let max_w = (plot_rect.width() - 16.0).max(260.0);

    egui::Area::new(egui::Id::new("replay_control_bar"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(anchor_pos)
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            Frame::none()
                .fill(palette.panel_bg.linear_multiply(0.96))
                .stroke(Stroke::new(1.0_f32, palette.border_strong))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        if replay_icon_btn(
                            ui,
                            false,
                            true,
                            "重选回放起点",
                            palette,
                            draw_scissors_icon,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::PickStart);
                        }
                        if replay_icon_btn(
                            ui,
                            false,
                            cur_idx > 0,
                            "上一根 (←，Shift+← 回退 5 根)",
                            palette,
                            draw_step_back_icon,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::StepBy(-1));
                        }
                        if replay_icon_btn(
                            ui,
                            session.playing,
                            cur_idx + 1 < total || session.playing,
                            if session.playing {
                                "暂停回放 (Space)"
                            } else {
                                "自动播放 (Space)"
                            },
                            palette,
                            if session.playing {
                                draw_pause_icon
                            } else {
                                draw_play_icon
                            },
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::TogglePlay);
                        }
                        if replay_icon_btn(
                            ui,
                            false,
                            cur_idx + 1 < total,
                            "下一根 (→，Shift+→ 前进 5 根)",
                            palette,
                            draw_step_forward_icon,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::StepBy(1));
                        }

                        if replay_pill_btn(
                            ui,
                            session.speed.label(),
                            false,
                            true,
                            "切换自动播放倍速",
                            palette,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::CycleSpeed);
                        }

                        // Progress label & slim interactive scrub bar (wide screens)
                        ui.label(
                            RichText::new(format!("{}/{}", cur_idx + 1, total))
                                .font(FontId::monospace(11.0))
                                .color(palette.text_secondary),
                        );

                        if !compact {
                            let ts_str = format_replay_time(candles[cur_idx].open_time);
                            if !ts_str.is_empty() {
                                ui.label(
                                    RichText::new(ts_str)
                                        .font(FontId::monospace(10.5))
                                        .color(palette.text_muted),
                                );
                            }
                            let bar_w = 78.0_f32;
                            let (bar_rect, bar_resp) = ui.allocate_exact_size(
                                Vec2::new(bar_w, 20.0),
                                Sense::click_and_drag(),
                            );
                            if ui.is_rect_visible(bar_rect) {
                                let track = Rect::from_center_size(
                                    bar_rect.center(),
                                    Vec2::new(bar_w, 4.0),
                                );
                                ui.painter().rect_filled(
                                    track,
                                    Rounding::same(2.0),
                                    palette.border_strong,
                                );
                                let frac = if total > 1 {
                                    cur_idx as f32 / (total - 1) as f32
                                } else {
                                    1.0
                                };
                                let fill_w = (track.width() * frac).max(4.0);
                                let fill = Rect::from_min_size(
                                    track.min,
                                    Vec2::new(fill_w, track.height()),
                                );
                                ui.painter()
                                    .rect_filled(fill, Rounding::same(2.0), palette.accent);
                                let knob_x = track.left() + track.width() * frac;
                                ui.painter().circle_filled(
                                    Pos2::new(knob_x, track.center().y),
                                    4.5,
                                    palette.accent,
                                );
                            }
                            if bar_resp.hovered() || bar_resp.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if (bar_resp.clicked() || bar_resp.dragged()) && total > 1 {
                                if let Some(pos) = bar_resp.interact_pointer_pos() {
                                    let t = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0))
                                        .clamp(0.0, 1.0);
                                    let idx = (t * (total - 1) as f32).round() as usize;
                                    action = Some(ReplayControlAction::JumpTo(idx));
                                }
                            }
                        }

                        // Thin divider
                        let (div_r, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(div_r, 0.0, palette.border);

                        if replay_pill_btn(
                            ui,
                            "EMA",
                            ema_enabled,
                            true,
                            "快捷开关 EMA20 均线（退出回放自动恢复原设置）",
                            palette,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::ToggleEma);
                        }
                        if replay_pill_btn(
                            ui,
                            "PA",
                            pa_enabled,
                            true,
                            "一键开关 Price Action 信号核对答案（H1/H2/BO/BP/20GB）",
                            palette,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::TogglePa);
                        }
                        if replay_icon_btn(
                            ui,
                            false,
                            total >= 3,
                            "随机历史起点盲测",
                            palette,
                            draw_shuffle_icon,
                        )
                        .clicked()
                        {
                            action = Some(ReplayControlAction::RandomStart);
                        }

                        let exit_resp = ui.add(
                            egui::Button::new(
                                RichText::new("退出")
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            )
                            .fill(palette.surface_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(38.0, 24.0)),
                        );
                        if exit_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if exit_resp
                            .on_hover_text("退出回放并恢复实盘行情、画线与交易面板")
                            .clicked()
                        {
                            action = Some(ReplayControlAction::Exit);
                        }
                    });
                });
        });

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{Anchor, DrawingKind, DrawingStyle};

    fn make_candles(n: usize) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let ts = 1_700_000_000_000 + i as i64 * 900_000;
                let close = 100.0 + i as f64;
                Candle {
                    open_time: ts,
                    open: close - 0.5,
                    high: close + 1.0,
                    low: close - 1.0,
                    close,
                    volume: 10.0,
                    close_time: ts + 899_999,
                }
            })
            .collect()
    }

    #[test]
    fn test_replay_start_slice_and_restore_ema_and_trade_panel() {
        let candles = make_candles(100);
        let mut session = ReplaySession::new();
        let mut ema = EmaConfig::default();
        assert!(!ema.enabled);
        let mut show_trade = true;

        let warmup_warn = session.start_at_index(&candles, 30, &mut ema, &mut show_trade);
        assert!(!warmup_warn);
        assert!(session.is_active());
        assert!(ema.enabled);
        assert!(ema.lines.iter().any(|l| l.period == 20 && l.enabled));
        assert!(!show_trade);
        assert_eq!(session.visible_candles(&candles).len(), 31);
        assert_eq!(
            session.visible_candles(&candles).last().unwrap().open_time,
            candles[30].open_time
        );

        session.exit(&mut ema, &mut show_trade);
        assert!(session.is_off());
        assert!(!ema.enabled);
        assert!(show_trade);
        assert_eq!(session.visible_candles(&candles).len(), 100);
    }

    #[test]
    fn test_replay_step_bounds_and_auto_pause_at_end() {
        let candles = make_candles(10);
        let mut session = ReplaySession::new();
        let mut ema = EmaConfig::default();
        let mut show_trade = false;
        let mut vp = Viewport::default();

        let warmup_warn = session.start_at_index(&candles, 2, &mut ema, &mut show_trade);
        assert!(warmup_warn);
        assert!(session.toggle_play(&candles));

        let (moved, end) = session.step_by(-5, &candles, &mut vp, 900_000);
        assert!(moved);
        assert!(!end);
        assert_eq!(session.cursor_idx, 0);

        let (moved, end) = session.step_by(20, &candles, &mut vp, 900_000);
        assert!(moved);
        assert!(end);
        assert_eq!(session.cursor_idx, 9);
        assert!(!session.playing);
    }

    #[test]
    fn test_replay_sync_after_prepend_preserves_cursor_timestamp() {
        let full = make_candles(100);
        let initial = full[40..].to_vec();
        let target_ts = initial[15].open_time;

        let mut session = ReplaySession::new();
        let mut ema = EmaConfig::default();
        let mut show_trade = false;
        session.start_at_index(&initial, 15, &mut ema, &mut show_trade);
        assert_eq!(session.cursor_idx, 15);
        assert_eq!(
            session.visible_candles(&initial).last().unwrap().open_time,
            target_ts
        );

        // 在头部 prepend 40 根历史 K 线
        session.sync_after_candles_changed(&full);
        assert_eq!(session.cursor_idx, 55);
        assert_eq!(
            session.visible_candles(&full).last().unwrap().open_time,
            target_ts
        );
    }

    #[test]
    fn test_replay_random_start_small_and_normal_datasets() {
        let mut session = ReplaySession::new();
        let mut ema = EmaConfig::default();
        let mut show_trade = false;

        let tiny = make_candles(2);
        assert!(session
            .pick_random_start(&tiny, &mut ema, &mut show_trade)
            .is_none());

        let small = make_candles(10);
        let idx_s = session
            .pick_random_start(&small, &mut ema, &mut show_trade)
            .expect("should pick valid index for small dataset");
        assert!(idx_s < small.len());

        let normal = make_candles(500);
        let idx_n = session
            .pick_random_start(&normal, &mut ema, &mut show_trade)
            .expect("should pick valid index for 500 bars");
        assert!((60..=440).contains(&idx_n));
    }

    #[test]
    fn test_replay_isolated_drawings_do_not_touch_live_store() {
        let candles = make_candles(50);
        let mut live = DrawingStore::new_empty();
        live.add(
            "BTCUSDT",
            DrawingKind::HorizontalLine {
                price: 100.0,
                start_ts_ms: None,
            },
            DrawingStyle::default(),
        );

        let mut session = ReplaySession::new();
        let mut ema = EmaConfig::default();
        let mut show_trade = false;
        session.start_at_index(&candles, 25, &mut ema, &mut show_trade);
        let replay_id = session.drawings.add(
            "BTCUSDT",
            DrawingKind::TrendLine {
                start: Anchor {
                    ts_ms: candles[5].open_time,
                    price: 105.0,
                },
                end: Anchor {
                    ts_ms: candles[15].open_time,
                    price: 115.0,
                },
                extend_right: false,
            },
            DrawingStyle::default(),
        );
        assert_eq!(replay_id, 1);
        assert_eq!(session.drawings.items.len(), 1);
        assert_eq!(live.items.len(), 1);
        assert!(session.drawings.undo());
        assert!(session.drawings.items.is_empty());
        assert!(session.drawings.redo());
        assert_eq!(session.drawings.items.len(), 1);

        session.exit(&mut ema, &mut show_trade);
        assert!(session.drawings.items.is_empty());
        assert_eq!(live.items.len(), 1);
    }
}
