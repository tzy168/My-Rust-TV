use crate::binance::{spawn_exit_ip_check, BinanceFeed, ExitIpState};
use crate::chart::{
    render_chart, ChartInteractionState, ChartTradeAction, EmaLine, FvgMitigationMode,
    FvgThresholdMode, PaSensitivity, SmcSensitivity, MAX_EMA_LINES,
};
use crate::clipboard::copy_text;
use crate::drawing::{DrawingStore, ToolKind};
use crate::glossary::{render_glossary_panel, GlossaryState};
use crate::model::{
    app_data_dir, load_json, merge_older_candles, merge_recent_candles, save_json, upsert_candle,
    AppConfig, Candle, ConnectionStatus, MarketEvent, Timeframe,
};
use crate::replay::{
    render_replay_controls, render_selecting_banner, ReplayControlAction, ReplaySession,
};
use crate::theme::{
    accent_button, apply_egui_theme, draw_candles_icon, draw_chevron_down, draw_close_icon,
    draw_glossary_icon, draw_magnet_icon, draw_moon_icon, draw_redo_icon, draw_replay_icon,
    draw_reset_icon, draw_search_icon, draw_settings_icon, draw_stay_drawing_icon, draw_sun_icon,
    draw_tool_icon, draw_trash_icon, draw_undo_icon, ghost_button, pill_button, rail_icon_button,
    toolbar_divider, top_icon_button, tv_input_field, tv_pasteable_input_field, CandleColorScheme,
    CandleStyle, ThemeMode, ThemePalette,
};
use crate::trade_panel::{
    render_api_settings_content, render_confirm_modal, render_order_ticket,
    render_portrait_trade_sheet, render_positions_orders_drawer, render_tp_sl_modal,
    ApiModalAction, ApiModalState, DrawerAction, OrderTicketState, PendingTradeConfirm,
    PortraitSheetEvent, PositionTpSlModalState, TicketAction,
};
use crate::trading::{
    delete_credentials, load_credentials, save_credentials, AccountBalance, OpenOrder,
    PositionInfo, TradeConnectionStatus, TradeEvent, TradingService,
};
use crate::transform::{ChartTransform, Viewport};
use crate::updater::{current_version_label, spawn_update_check, ReleaseInfo, UpdateState};
use egui::{Color32, Frame, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const TOAST_TTL: Duration = Duration::from_secs(4);
const DRAWINGS_SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

fn is_portrait_viewport(ctx: &egui::Context) -> bool {
    let s = ctx.screen_rect();
    s.height() > s.width() && s.width() < 680.0
}

fn symbol_desc(sym: &str) -> &'static str {
    match sym {
        "BTCUSDT" => "比特币 · 永续合约",
        "ETHUSDT" => "以太坊 · 永续合约",
        _ => "永续合约",
    }
}

fn normalize_symbol_input(raw: &str) -> Option<String> {
    let mut sym = raw.trim().to_uppercase();
    if sym.is_empty() {
        return None;
    }
    if !sym.ends_with("USDT") && !sym.ends_with("USDC") {
        sym.push_str("USDT");
    }
    Some(sym)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    #[default]
    Chart,
    Network,
    Api,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IndicatorSection {
    Fvg,
    Ema,
    Pa,
    Smc,
}

fn indicator_section_header(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    enabled: &mut bool,
    title: &str,
    expanded: bool,
    palette: &ThemePalette,
) -> (bool, bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let toggled = ui.checkbox(enabled, "").changed();
        let avail_w = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, 26.0), Sense::click());
        if ui.is_rect_visible(rect) {
            if expanded {
                ui.painter()
                    .rect_filled(rect, Rounding::same(6.0), palette.active_fill);
            } else if resp.hovered() {
                ui.painter()
                    .rect_filled(rect, Rounding::same(6.0), palette.hover_bg);
            }
            let fg = if expanded {
                palette.active_text
            } else if *enabled || resp.hovered() {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            ui.painter().text(
                Pos2::new(rect.left() + 6.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::proportional(12.0),
                fg,
            );
            let chev_r = Rect::from_center_size(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Vec2::splat(11.0),
            );
            if expanded {
                draw_chevron_down(ui.painter(), chev_r, fg);
            } else {
                let s = Stroke::new(1.3_f32, fg);
                let cx = chev_r.center().x + 0.5;
                let cy = chev_r.center().y;
                ui.painter()
                    .line_segment([Pos2::new(cx - 2.0, cy - 3.5), Pos2::new(cx + 1.8, cy)], s);
                ui.painter()
                    .line_segment([Pos2::new(cx + 1.8, cy), Pos2::new(cx - 2.0, cy + 3.5)], s);
            }
        }
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        (toggled, resp.clicked())
    })
    .inner
}

pub struct MyRustTvApp {
    config: AppConfig,
    config_path: PathBuf,
    drawings_path: PathBuf,
    symbol_input: String,
    show_symbol_modal: bool,
    focus_symbol_input: bool,
    proxy_input: String,
    show_settings_modal: bool,
    settings_tab: SettingsTab,
    expanded_indicator: Option<IndicatorSection>,
    show_portrait_tool_rail: bool,
    applied_theme: Option<ThemeMode>,
    candles: Vec<Candle>,
    viewport: Viewport,
    active_tool: ToolKind,
    stay_in_drawing_mode: bool,
    drawings: DrawingStore,
    chart_state: ChartInteractionState,
    feed: BinanceFeed,
    status: ConnectionStatus,
    trading: TradingService,
    trade_status: TradeConnectionStatus,
    balances: Vec<AccountBalance>,
    positions: Vec<PositionInfo>,
    open_orders: Vec<OpenOrder>,
    hedge_mode: bool,
    show_trade_panels: bool,
    ticket: OrderTicketState,
    api_modal: ApiModalState,
    tp_sl_modal: Option<PositionTpSlModalState>,
    pending_confirm: Option<PendingTradeConfirm>,
    toast: Option<(bool, String, Instant)>,
    drawings_save_deadline: Option<Instant>,
    update_state: UpdateState,
    update_rx: Option<Receiver<Result<ReleaseInfo, String>>>,
    update_silent: bool,
    exit_ip_state: ExitIpState,
    exit_ip_rx: Option<Receiver<Result<String, String>>>,
    initialized: bool,
    need_reset_view: bool,
    replay: ReplaySession,
    glossary: GlossaryState,
}

impl Drop for MyRustTvApp {
    fn drop(&mut self) {
        if self.drawings_save_deadline.take().is_some() {
            self.drawings.save(&self.drawings_path);
        }
    }
}

impl MyRustTvApp {
    pub fn new() -> Self {
        let data_dir = app_data_dir();
        let config_path = data_dir.join("config.json");
        let drawings_path = data_dir.join("drawings.json");
        let mut config: AppConfig = load_json(&config_path).unwrap_or_default();
        if config.watchlist.is_empty() {
            config.watchlist = vec!["BTCUSDT".to_string(), "ETHUSDT".to_string()];
        }
        if config.ema.lines.is_empty() {
            config.ema.lines.push(EmaLine::default());
        }
        let drawings = DrawingStore::load(&drawings_path);
        let symbol_input = config.symbol.clone();
        let proxy_input = config.proxy_url.clone();
        let viewport = Viewport {
            log_scale: config.log_scale,
            ..Default::default()
        };
        let feed = BinanceFeed::new();
        let trading = TradingService::new(feed.rt_handle());

        Self {
            config,
            config_path,
            drawings_path,
            symbol_input,
            show_symbol_modal: false,
            focus_symbol_input: false,
            proxy_input,
            show_settings_modal: false,
            settings_tab: SettingsTab::Chart,
            expanded_indicator: None,
            show_portrait_tool_rail: false,
            applied_theme: None,
            candles: Vec::new(),
            viewport,
            active_tool: ToolKind::Cursor,
            stay_in_drawing_mode: false,
            drawings,
            chart_state: ChartInteractionState::default(),
            feed,
            status: ConnectionStatus::Disconnected,
            trading,
            trade_status: TradeConnectionStatus::Disconnected,
            balances: Vec::new(),
            positions: Vec::new(),
            open_orders: Vec::new(),
            hedge_mode: false,
            show_trade_panels: false,
            ticket: OrderTicketState::default(),
            api_modal: ApiModalState::default(),
            tp_sl_modal: None,
            pending_confirm: None,
            toast: None,
            drawings_save_deadline: None,
            update_state: UpdateState::Idle,
            update_rx: None,
            update_silent: false,
            exit_ip_state: ExitIpState::Idle,
            exit_ip_rx: None,
            initialized: false,
            need_reset_view: true,
            replay: ReplaySession::new(),
            glossary: GlossaryState::default(),
        }
    }

    fn active_drawings(&self) -> &DrawingStore {
        if self.replay.is_active() {
            &self.replay.drawings
        } else {
            &self.drawings
        }
    }

    fn active_drawings_mut(&mut self) -> &mut DrawingStore {
        if self.replay.is_active() {
            &mut self.replay.drawings
        } else {
            &mut self.drawings
        }
    }

    fn exit_replay(&mut self, toast_msg: Option<&str>) {
        self.replay
            .exit(&mut self.config.ema, &mut self.show_trade_panels);
        self.chart_state.reset_transient();
        self.need_reset_view = true;
        if let Some(msg) = toast_msg {
            self.set_toast(true, msg.to_string());
        }
    }

    fn trigger_update_check(&mut self, ctx: &egui::Context, silent: bool) {
        self.update_silent = silent;
        if !silent {
            self.update_state = UpdateState::Checking;
        }
        self.update_rx = Some(spawn_update_check(
            &self.feed.rt_handle(),
            self.config.proxy_url.clone(),
            ctx.clone(),
        ));
    }

    fn poll_update_events(&mut self) {
        let Some(rx) = &self.update_rx else {
            return;
        };
        if let Ok(res) = rx.try_recv() {
            self.update_rx = None;
            match res {
                Ok(info) => {
                    if !self.update_silent && info.has_update {
                        self.set_toast(true, format!("发现新版本：{}", info.title));
                    }
                    self.update_state = UpdateState::Result(info);
                }
                Err(err) => {
                    if !self.update_silent {
                        self.update_state = UpdateState::Error(err);
                    }
                }
            }
        }
    }

    fn trigger_exit_ip_check(&mut self, ctx: &egui::Context) {
        self.exit_ip_state = ExitIpState::Checking;
        self.exit_ip_rx = Some(spawn_exit_ip_check(
            &self.feed.rt_handle(),
            self.config.proxy_url.clone(),
            ctx.clone(),
        ));
    }

    fn poll_exit_ip_events(&mut self) {
        let Some(rx) = &self.exit_ip_rx else {
            return;
        };
        if let Ok(res) = rx.try_recv() {
            self.exit_ip_rx = None;
            self.exit_ip_state = match res {
                Ok(ip) => ExitIpState::Found(ip),
                Err(err) => ExitIpState::Error(err),
            };
        }
    }

    fn render_exit_ip_box(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ThemePalette,
    ) {
        let checking =
            matches!(self.exit_ip_state, ExitIpState::Checking) || self.exit_ip_rx.is_some();
        Frame::none()
            .fill(palette.surface_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(Rounding::same(6.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("当前出口 IP")
                            .size(12.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.label(
                        RichText::new("币安白名单用")
                            .size(11.0)
                            .color(palette.text_muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let btn_label = if checking {
                            "检测中..."
                        } else if matches!(self.exit_ip_state, ExitIpState::Found(_)) {
                            "重新检测"
                        } else {
                            "检测出口 IP"
                        };
                        if ghost_button(ui, btn_label, 86.0, 24.0, palette).clicked() && !checking {
                            self.trigger_exit_ip_check(ctx);
                        }
                        if let ExitIpState::Found(ip) = self.exit_ip_state.clone() {
                            if accent_button(ui, "复制 IP", 66.0, 24.0, palette).clicked() {
                                if copy_text(ctx, &ip) {
                                    self.set_toast(true, format!("已复制出口 IP：{ip}"));
                                } else {
                                    self.set_toast(false, "写入系统剪贴板失败".into());
                                }
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                match &self.exit_ip_state {
                    ExitIpState::Idle => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "点击检测本客户端当前公网出口 IP（自动复用代理 / VPN 通道）。",
                                )
                                .size(11.5)
                                .color(palette.text_secondary),
                            )
                            .wrap(),
                        );
                    }
                    ExitIpState::Checking => {
                        ui.label(
                            RichText::new("正在检测当前出口 IP...")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    }
                    ExitIpState::Found(ip) => {
                        let via = if self.config.proxy_url.trim().is_empty() {
                            "经系统网络 / VPN"
                        } else {
                            "经已配置 HTTP 代理"
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(ip)
                                    .monospace()
                                    .size(13.0)
                                    .strong()
                                    .color(palette.bull),
                            );
                            ui.label(RichText::new(via).size(11.0).color(palette.text_muted));
                        });
                    }
                    ExitIpState::Error(err) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("检测失败：{err}"))
                                    .size(11.5)
                                    .color(palette.bear),
                            )
                            .wrap(),
                        );
                    }
                }
            });
    }

    fn save_config(&self) {
        let _ = save_json(&self.config_path, &self.config);
    }

    fn schedule_drawings_save(&mut self) {
        self.drawings_save_deadline = Some(Instant::now() + DRAWINGS_SAVE_DEBOUNCE);
    }

    fn flush_drawings_save_if_due(&mut self, ctx: &egui::Context) {
        if let Some(deadline) = self.drawings_save_deadline {
            let now = Instant::now();
            if now >= deadline {
                self.drawings_save_deadline = None;
                self.drawings.save(&self.drawings_path);
            } else {
                ctx.request_repaint_after(deadline - now);
            }
        }
    }

    fn set_toast(&mut self, ok: bool, msg: String) {
        self.toast = Some((ok, msg, Instant::now()));
    }

    fn switch_feed(&mut self, ctx: &egui::Context, symbol_changed: bool) {
        if !self.replay.is_off() {
            self.replay
                .exit(&mut self.config.ema, &mut self.show_trade_panels);
            self.set_toast(true, "已切换品种/周期，自动退出回放模式".to_string());
        }
        self.candles.clear();
        self.need_reset_view = true;
        self.chart_state.reset_transient();
        if symbol_changed {
            self.ticket.clear_for_symbol_switch();
        }
        self.feed.subscribe(
            self.config.symbol.clone(),
            self.config.timeframe,
            self.config.proxy_url.clone(),
            ctx.clone(),
        );
        self.save_config();
    }

    fn update_live_position_pnl(&mut self, last_price: f64) {
        if !last_price.is_finite() || last_price <= 0.0 {
            return;
        }
        let mut total_delta = 0.0;
        for pos in &mut self.positions {
            if pos.symbol.eq_ignore_ascii_case(&self.config.symbol) {
                let old_pnl = pos.unrealized_pnl;
                let new_pnl = (last_price - pos.entry_price) * pos.position_amt;
                pos.mark_price = last_price;
                pos.unrealized_pnl = new_pnl;
                total_delta += new_pnl - old_pnl;
            }
        }
        if total_delta != 0.0 {
            if let Some(usdt) = self.balances.iter_mut().find(|b| b.asset == "USDT") {
                usdt.unrealized_pnl += total_delta;
            }
        }
    }

    fn execute_confirmed(&mut self, item: PendingTradeConfirm, ctx: &egui::Context) {
        match item {
            PendingTradeConfirm::Place { req, ref_price } => {
                self.trading.place_order(
                    req,
                    ref_price,
                    self.config.max_order_notional_usdt,
                    ctx.clone(),
                );
            }
            PendingTradeConfirm::Cancel(o) => {
                self.trading.cancel_order(o.symbol, o.order_id, ctx.clone());
            }
            PendingTradeConfirm::Modify { order, new_price } => {
                self.trading
                    .modify_order_price(order, new_price, ctx.clone());
            }
            PendingTradeConfirm::Close(pos) => {
                self.trading.close_position(pos, ctx.clone());
            }
            PendingTradeConfirm::SetPositionTpSl {
                pos,
                new_tp,
                new_sl,
                existing_tp,
                existing_sl,
            } => {
                self.trading.set_position_tp_sl(
                    pos,
                    new_tp,
                    new_sl,
                    existing_tp.map(|o| *o),
                    existing_sl.map(|o| *o),
                    ctx.clone(),
                );
            }
        }
    }

    fn dispatch_or_confirm(&mut self, item: PendingTradeConfirm, ctx: &egui::Context) {
        if self.config.confirm_orders {
            self.pending_confirm = Some(item);
        } else {
            self.execute_confirmed(item, ctx);
        }
    }

    fn poll_market_events(&mut self) {
        let active_id = self.feed.current_request_id();
        let mut candle_updated = false;
        while let Some(ev) = self.feed.try_recv() {
            match ev {
                MarketEvent::HistoryLoaded {
                    request_id,
                    candles,
                    prepend,
                    is_backfill,
                    reached_end,
                } if request_id == active_id => {
                    if prepend {
                        self.feed.loading_older = false;
                        if reached_end {
                            self.feed.no_more_older = true;
                        }
                        merge_older_candles(&mut self.candles, candles);
                        self.replay.sync_after_candles_changed(&self.candles);
                    } else if is_backfill {
                        merge_recent_candles(&mut self.candles, candles);
                        self.replay.sync_after_candles_changed(&self.candles);
                        candle_updated = true;
                    } else {
                        self.candles = candles;
                        self.replay.sync_after_candles_changed(&self.candles);
                        self.need_reset_view = true;
                    }
                }
                MarketEvent::CandleUpdate { request_id, candle } if request_id == active_id => {
                    let prev_last_ts = self.candles.last().map(|c| c.open_time);
                    let close_price = candle.close;
                    let new_open_ts = candle.open_time;
                    upsert_candle(&mut self.candles, candle);
                    if !self.replay.is_active() {
                        if let Some(prev_ts) = prev_last_ts {
                            if new_open_ts > prev_ts
                                && (prev_ts as f64) >= self.viewport.t_min
                                && (prev_ts as f64) <= self.viewport.t_max
                            {
                                let dt = (new_open_ts - prev_ts) as f64;
                                self.viewport.t_min += dt;
                                self.viewport.t_max += dt;
                            }
                        }
                    }
                    self.update_live_position_pnl(close_price);
                    candle_updated = true;
                }
                MarketEvent::Status { request_id, status } if request_id == active_id => {
                    self.status = status;
                }
                _ => {}
            }
        }
        if candle_updated
            && !self.replay.is_active()
            && self.viewport.auto_fit_y
            && !self.candles.is_empty()
        {
            let mut tf = ChartTransform::new(
                egui::Rect::from_min_size(Pos2::ZERO, egui::Vec2::new(1000.0, 600.0)),
                self.viewport,
            );
            tf.fit_y_to_candles(&self.candles);
            self.viewport = tf.viewport;
        }
    }

    fn poll_trade_events(&mut self) {
        while let Some(ev) = self.trading.try_recv() {
            match ev {
                TradeEvent::Status(s) => self.trade_status = s,
                TradeEvent::Snapshot {
                    balances,
                    positions,
                    orders,
                    hedge_mode,
                } => {
                    self.balances = balances;
                    self.positions = positions;
                    self.open_orders = orders;
                    self.hedge_mode = hedge_mode;
                }
                TradeEvent::OrderUpdated { order, is_open } => {
                    self.open_orders.retain(|o| o.order_id != order.order_id);
                    if is_open {
                        self.open_orders.push(order);
                    }
                }
                TradeEvent::ActionResult { ok, message } => self.set_toast(ok, message),
            }
        }
    }

    fn render_symbol_trigger_btn(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        compact_bar: bool,
        palette: &ThemePalette,
    ) {
        let sym_label = self.config.symbol.as_str();
        let sym_g = ui.painter().layout_no_wrap(
            sym_label.to_string(),
            egui::FontId::proportional(13.0),
            palette.text_primary,
        );
        let tag_g = (!compact_bar).then(|| {
            ui.painter().layout_no_wrap(
                "永续".to_string(),
                egui::FontId::proportional(10.5),
                palette.text_muted,
            )
        });
        let tag_extra = tag_g.as_ref().map_or(0.0, |g| 6.0 + g.size().x);
        let btn_w = 16.0 + 6.0 + sym_g.size().x + tag_extra + 14.0;
        let (srect, sresp) = ui.allocate_exact_size(Vec2::new(btn_w, 28.0), Sense::click());
        if ui.is_rect_visible(srect) {
            if sresp.hovered() || self.show_symbol_modal {
                ui.painter()
                    .rect_filled(srect, Rounding::same(7.0), palette.hover_bg);
            }
            let icon_r = Rect::from_center_size(
                Pos2::new(srect.left() + 13.0, srect.center().y),
                Vec2::splat(13.5),
            );
            draw_search_icon(ui.painter(), icon_r, palette.text_secondary);
            let tx = srect.left() + 26.0;
            let tw = sym_g.size().x;
            ui.painter().galley(
                Pos2::new(tx, srect.center().y - sym_g.size().y * 0.5),
                sym_g,
                palette.text_primary,
            );
            if let Some(tag_g) = tag_g {
                ui.painter().galley(
                    Pos2::new(tx + tw + 6.0, srect.center().y - tag_g.size().y * 0.5),
                    tag_g,
                    palette.text_muted,
                );
            }
        }
        if sresp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if sresp
            .on_hover_text(if cfg!(target_os = "macos") {
                "搜索并切换合约 (Cmd+K)"
            } else {
                "搜索并切换合约 (Ctrl+K)"
            })
            .clicked()
        {
            self.symbol_input.clear();
            self.show_symbol_modal = true;
            self.focus_symbol_input = true;
        }
    }

    fn render_timeframe_controls(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ThemePalette,
    ) {
        const MAIN_TFS: [Timeframe; 3] = [Timeframe::M5, Timeframe::M15, Timeframe::H1];
        let extra_active = !MAIN_TFS.contains(&self.config.timeframe);
        for tf in MAIN_TFS {
            let selected = self.config.timeframe == tf;
            if pill_button(ui, tf.as_str(), selected, palette).clicked() && !selected {
                self.config.timeframe = tf;
                self.switch_feed(ctx, false);
            }
        }
        let (mrect, mresp) = ui.allocate_exact_size(
            Vec2::new(if extra_active { 44.0 } else { 24.0 }, 26.0),
            Sense::click(),
        );
        if ui.is_rect_visible(mrect) {
            if extra_active {
                ui.painter()
                    .rect_filled(mrect, Rounding::same(6.0), palette.active_fill);
            } else if mresp.hovered() {
                ui.painter()
                    .rect_filled(mrect, Rounding::same(6.0), palette.hover_bg);
            }
            if extra_active {
                ui.painter().text(
                    mrect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{} ▾", self.config.timeframe.as_str()),
                    egui::FontId::proportional(11.5),
                    palette.active_text,
                );
            } else {
                draw_chevron_down(
                    ui.painter(),
                    Rect::from_center_size(mrect.center(), Vec2::splat(12.0)),
                    if mresp.hovered() {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    },
                );
            }
        }
        if mresp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let menu_id = ui.make_persistent_id("more_tf_menu");
        let mresp = mresp.on_hover_text("更多周期");
        if mresp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(menu_id));
        }
        egui::popup_below_widget(
            ui,
            menu_id,
            &mresp,
            egui::PopupCloseBehavior::CloseOnClick,
            |ui| {
                ui.set_min_width(76.0);
                for tf in Timeframe::ALL {
                    if MAIN_TFS.contains(&tf) {
                        continue;
                    }
                    let selected = self.config.timeframe == tf;
                    if ui.selectable_label(selected, tf.as_str()).clicked() && !selected {
                        self.config.timeframe = tf;
                        self.switch_feed(ctx, false);
                    }
                }
            },
        );
    }

    fn render_candle_and_indicators(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ThemePalette,
    ) {
        // Candle style icon toggle
        let is_hollow = self.config.candle_style == CandleStyle::Hollow;
        if top_icon_button(
            ui,
            is_hollow,
            if is_hollow {
                "当前：空心 K 线（点击切换实心）"
            } else {
                "当前：实心 K 线（点击切换空心）"
            },
            palette,
            |painter, r, fg| draw_candles_icon(painter, r, fg, is_hollow),
        )
        .clicked()
        {
            self.config.candle_style = self.config.candle_style.toggle();
            self.save_config();
        }

        toolbar_divider(ui, palette);

        // Unified Indicators (FVG / EMA / PA / ICT) + Chart Overlays dropdown menu
        let active_indicators = usize::from(self.config.fvg.enabled)
            + usize::from(self.config.ema.enabled)
            + usize::from(self.config.pa.enabled)
            + usize::from(self.config.smc.enabled);
        let ind_menu_id = ui.make_persistent_id("indicators_menu");
        let ind_open = ui.memory(|m| m.is_popup_open(ind_menu_id));
        let ind_label = match active_indicators {
            0 => "指标",
            1 => "指标 · 1",
            2 => "指标 · 2",
            3 => "指标 · 3",
            _ => "指标 · 4",
        };
        let ind_galley = ui.painter().layout_no_wrap(
            ind_label.to_string(),
            egui::FontId::proportional(12.0),
            Color32::PLACEHOLDER,
        );
        let ind_text_size = ind_galley.size();
        let (irect, iresp) =
            ui.allocate_exact_size(Vec2::new(ind_text_size.x + 28.0, 26.0), Sense::click());
        if ui.is_rect_visible(irect) {
            if active_indicators > 0 {
                ui.painter()
                    .rect_filled(irect, Rounding::same(6.0), palette.active_fill);
            } else if iresp.hovered() || ind_open {
                ui.painter()
                    .rect_filled(irect, Rounding::same(6.0), palette.hover_bg);
            }
            let fg = if active_indicators > 0 {
                palette.active_text
            } else if iresp.hovered() || ind_open {
                palette.text_primary
            } else {
                palette.text_secondary
            };
            ui.painter().galley(
                Pos2::new(irect.left() + 8.0, irect.center().y - ind_text_size.y * 0.5),
                ind_galley,
                fg,
            );
            draw_chevron_down(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(irect.right() - 10.0, irect.center().y),
                    Vec2::splat(12.0),
                ),
                fg,
            );
        }
        if iresp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let iresp = iresp.on_hover_ui(|ui| {
            let mut active = Vec::with_capacity(4);
            if self.config.fvg.enabled {
                active.push("FVG");
            }
            if self.config.ema.enabled {
                active.push("EMA");
            }
            if self.config.pa.enabled {
                active.push("PA");
            }
            if self.config.smc.enabled {
                active.push("ICT");
            }
            if active.is_empty() {
                ui.label("图表指标与显示（FVG / EMA / PA / ICT / 持仓挂单）");
            } else {
                ui.label(format!("图表指标（已启用：{}）", active.join(" · ")));
            }
        });
        if iresp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(ind_menu_id));
        }
        egui::popup_below_widget(
            ui,
            ind_menu_id,
            &iresp,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                let popup_w = (ctx.screen_rect().width() - 24.0).clamp(208.0, 246.0);
                let max_popup_h = (ctx.screen_rect().height() - 80.0).max(180.0);
                ui.set_width(popup_w);
                let mut changed = false;
                let detail_frame = Frame::none()
                    .fill(palette.surface_bg)
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(8.0, 6.0));
                egui::ScrollArea::vertical()
                    .max_height(max_popup_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        // FVG / IFVG
                        let fvg_expanded = self.expanded_indicator == Some(IndicatorSection::Fvg);
                        let (toggled, clicked) = indicator_section_header(
                            ui,
                            ctx,
                            &mut self.config.fvg.enabled,
                            "FVG / IFVG 缺口",
                            fvg_expanded,
                            palette,
                        );
                        changed |= toggled;
                        if clicked {
                            self.expanded_indicator = if fvg_expanded {
                                None
                            } else {
                                Some(IndicatorSection::Fvg)
                            };
                        }
                        if self.expanded_indicator == Some(IndicatorSection::Fvg) {
                            detail_frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                changed |= ui
                                    .checkbox(&mut self.config.fvg.show_ifvg, "显示 IFVG (反转缺口)")
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.fvg.show_filled,
                                        "保留已回补缺口 (淡化)",
                                    )
                                    .changed();
                                ui.separator();
                                ui.label(
                                    RichText::new("完全回补判定")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    for (mode, label) in [
                                        (FvgMitigationMode::Wick, "影线回补"),
                                        (FvgMitigationMode::Close, "收盘回补"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.config.fvg.mitigation_mode == mode,
                                                label,
                                            )
                                            .clicked()
                                            && self.config.fvg.mitigation_mode != mode
                                        {
                                            self.config.fvg.mitigation_mode = mode;
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("最小缺口过滤 (ATR)")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    for (mode, label) in [
                                        (FvgThresholdMode::Off, "关闭"),
                                        (FvgThresholdMode::Low, "低"),
                                        (FvgThresholdMode::Medium, "中"),
                                        (FvgThresholdMode::High, "高"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.config.fvg.threshold == mode,
                                                label,
                                            )
                                            .clicked()
                                            && self.config.fvg.threshold != mode
                                        {
                                            self.config.fvg.threshold = mode;
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("最大显示数量")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("FVG")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.fvg.max_fvg)
                                                .range(1..=30)
                                                .speed(0.2),
                                        )
                                        .changed();
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("IFVG")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.fvg.max_ifvg)
                                                .range(1..=30)
                                                .speed(0.2),
                                        )
                                        .changed();
                                });
                            });
                        }

                        // EMA
                        let ema_expanded = self.expanded_indicator == Some(IndicatorSection::Ema);
                        let (toggled, clicked) = indicator_section_header(
                            ui,
                            ctx,
                            &mut self.config.ema.enabled,
                            "EMA 均线",
                            ema_expanded,
                            palette,
                        );
                        changed |= toggled;
                        if clicked {
                            self.expanded_indicator = if ema_expanded {
                                None
                            } else {
                                Some(IndicatorSection::Ema)
                            };
                        }
                        if self.expanded_indicator == Some(IndicatorSection::Ema) {
                            detail_frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let can_remove = self.config.ema.lines.len() > 1;
                                let mut remove_idx = None;
                                for (idx, line) in self.config.ema.lines.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        changed |= ui.checkbox(&mut line.enabled, "").changed();
                                        let (crect, cresp) = ui.allocate_exact_size(
                                            Vec2::splat(14.0),
                                            Sense::click(),
                                        );
                                        ui.painter().rect_filled(
                                            crect,
                                            Rounding::same(3.0),
                                            line.color32(),
                                        );
                                        if cresp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if cresp.on_hover_text("点击切换颜色").clicked() {
                                            line.cycle_color();
                                            changed = true;
                                        }
                                        ui.label(
                                            RichText::new("EMA")
                                                .size(11.5)
                                                .color(palette.text_secondary),
                                        );
                                        if ui
                                            .add_sized(
                                                Vec2::new(56.0, 22.0),
                                                egui::DragValue::new(&mut line.period)
                                                    .range(1..=1000)
                                                    .speed(1.0),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if can_remove {
                                            let (drect, dresp) = ui.allocate_exact_size(
                                                Vec2::splat(18.0),
                                                Sense::click(),
                                            );
                                            if dresp.hovered() {
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            draw_close_icon(
                                                ui.painter(),
                                                drect.shrink(4.0),
                                                if dresp.hovered() {
                                                    palette.bear
                                                } else {
                                                    palette.text_muted
                                                },
                                            );
                                            if dresp.on_hover_text("删除").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        }
                                    });
                                }
                                if let Some(idx) = remove_idx {
                                    self.config.ema.lines.remove(idx);
                                    changed = true;
                                }
                                if self.config.ema.lines.len() < MAX_EMA_LINES {
                                    ui.separator();
                                    if ui.button("+ 添加 EMA").clicked() {
                                        self.config.ema.add_line();
                                        self.config.ema.enabled = true;
                                        changed = true;
                                    }
                                }
                            });
                        }

                        // PA (Al Brooks Price Action)
                        let pa_expanded = self.expanded_indicator == Some(IndicatorSection::Pa);
                        let (toggled, clicked) = indicator_section_header(
                            ui,
                            ctx,
                            &mut self.config.pa.enabled,
                            "PA 价格行为",
                            pa_expanded,
                            palette,
                        );
                        changed |= toggled;
                        if clicked {
                            self.expanded_indicator = if pa_expanded {
                                None
                            } else {
                                Some(IndicatorSection::Pa)
                            };
                        }
                        if self.expanded_indicator == Some(IndicatorSection::Pa) {
                            detail_frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.ema_filter,
                                        "结合 EMA20 趋势过滤",
                                    )
                                    .changed();
                                let ema20_visible = self.config.ema.enabled
                                    && self
                                        .config
                                        .ema
                                        .lines
                                        .iter()
                                        .any(|l| l.enabled && l.period == 20);
                                if (self.config.pa.ema_filter || self.config.pa.show_gap_bar)
                                    && !ema20_visible
                                {
                                    ui.horizontal(|ui| {
                                        ui.add_space(18.0);
                                        if ui
                                            .small_button("同时显示 EMA20 均线")
                                            .on_hover_text("开启 EMA20 曲线，方便对照回调位置")
                                            .clicked()
                                        {
                                            self.config.ema.enabled = true;
                                            if let Some(l) = self
                                                .config
                                                .ema
                                                .lines
                                                .iter_mut()
                                                .find(|l| l.period == 20)
                                            {
                                                l.enabled = true;
                                            } else if self.config.ema.lines.len() < MAX_EMA_LINES {
                                                self.config
                                                    .ema
                                                    .lines
                                                    .insert(0, EmaLine::default());
                                            }
                                            changed = true;
                                        }
                                    });
                                }
                                ui.separator();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_gap_bar,
                                        "显示 20 根均线缺口 (20GB)",
                                    )
                                    .on_hover_text(
                                        "价格在 EMA20 单侧连续运行 ≥20 根后首次回踩 EMA20 的高胜率顺势信号",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_h2_l2,
                                        "显示 H2 / L2 与 H3 / L3 (回调/楔旗)",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_h1_l1,
                                        "显示 H1 / L1 (首次回调)",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_bo_bp,
                                        "显示 突破回调 (BO / BP)",
                                    )
                                    .changed();
                                if self.config.pa.show_bo_bp {
                                    ui.horizontal(|ui| {
                                        ui.add_space(14.0);
                                        changed |= ui
                                            .checkbox(
                                                &mut self.config.pa.show_active_bo,
                                                "显示待回踩突破位",
                                            )
                                            .changed();
                                    });
                                }
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_reversals,
                                        "显示反转形态 (MTR / 双顶底 / 楔形 / 假突破)",
                                    )
                                    .on_hover_text(
                                        "按阿布价格行为学识别主要趋势反转、双顶底、三推楔形与 80% 假突破，按交易者方程要求盈亏比 ≥ 1.8R",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.pa.show_trade_plan,
                                        "显示参考入场 / 止损 / 目标",
                                    )
                                    .on_hover_text(
                                        "基于信号质量与结构位自动计算入场、止损与动态盈亏比目标",
                                    )
                                    .changed();
                                if self.config.pa.show_trade_plan {
                                    ui.horizontal(|ui| {
                                        ui.add_space(18.0);
                                        ui.label(
                                            RichText::new("点击框体展开详情，点击右上角「!」或信号标签查看原因")
                                                .size(10.5)
                                                .color(palette.text_muted),
                                        );
                                    });
                                }
                                ui.separator();
                                ui.label(
                                    RichText::new("过滤强度 (ATR · 适用 5m/15m/1h)")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    for (mode, label) in [
                                        (PaSensitivity::Relaxed, "宽松"),
                                        (PaSensitivity::Standard, "标准"),
                                        (PaSensitivity::Strict, "严格"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.config.pa.sensitivity == mode,
                                                label,
                                            )
                                            .clicked()
                                            && self.config.pa.sensitivity != mode
                                        {
                                            self.config.pa.sensitivity = mode;
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("最大显示数量")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("H/L")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.pa.max_hl_signals)
                                                .range(2..=40)
                                                .speed(0.3),
                                        )
                                        .changed();
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("BO/BP")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.pa.max_bo_bp)
                                                .range(1..=20)
                                                .speed(0.2),
                                        )
                                        .changed();
                                });
                            });
                        }

                        // ICT / SMC 买卖点信号
                        let smc_expanded = self.expanded_indicator == Some(IndicatorSection::Smc);
                        let (toggled, clicked) = indicator_section_header(
                            ui,
                            ctx,
                            &mut self.config.smc.enabled,
                            "ICT / SMC 信号",
                            smc_expanded,
                            palette,
                        );
                        changed |= toggled;
                        if clicked {
                            self.expanded_indicator = if smc_expanded {
                                None
                            } else {
                                Some(IndicatorSection::Smc)
                            };
                        }
                        if self.expanded_indicator == Some(IndicatorSection::Smc) {
                            detail_frame.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let fvg_ready =
                                    self.config.fvg.enabled && self.config.fvg.show_ifvg;
                                if !fvg_ready {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .small_button("同时显示 FVG / IFVG 缺口")
                                            .on_hover_text(
                                                "开启 FVG 与 IFVG 区域绘制，便于直观对照 2022 与 IFVG 信号",
                                            )
                                            .clicked()
                                        {
                                            self.config.fvg.enabled = true;
                                            self.config.fvg.show_ifvg = true;
                                            changed = true;
                                        }
                                    });
                                    ui.add_space(2.0);
                                }
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.show_ict_2022,
                                        "ICT 2022 (Sweep+MSS+FVG)",
                                    )
                                    .on_hover_text(
                                        "流动性扫荡后结构转变并产生位移 FVG，回踩 FVG 企稳确认",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.show_ifvg_reversal,
                                        "IFVG 反转 (Sweep+IFVG)",
                                    )
                                    .on_hover_text(
                                        "流动性扫荡后反向收盘穿透对侧 FVG 翻转成 IFVG 触发反转信号",
                                    )
                                    .changed();
                                ui.separator();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.show_structure,
                                        "显示结构突破 (BOS / MSS)",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.show_sweep,
                                        "显示流动性扫荡 (Sweep)",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.premium_discount_filter,
                                        "折价 / 溢价区过滤 (50%)",
                                    )
                                    .on_hover_text(
                                        "仅在位移腿折价区做多、溢价区做空，减少追高杀跌",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.killzone_filter,
                                        "Killzone 时段过滤 (伦/纽盘)",
                                    )
                                    .on_hover_text(
                                        "仅在伦敦盘 (07-10 UTC) 与纽约盘 (12-15:30 / 18-20:30 UTC) 触发信号",
                                    )
                                    .changed();
                                changed |= ui
                                    .checkbox(
                                        &mut self.config.smc.show_trade_plan,
                                        "显示参考入场 / 止损 / DOL 目标",
                                    )
                                    .on_hover_text(
                                        "自动锁定对侧外部流动性或 FVG 目标位，点击框体查看详情",
                                    )
                                    .changed();
                                if self.config.smc.show_trade_plan {
                                    ui.horizontal(|ui| {
                                        ui.add_space(18.0);
                                        ui.label(
                                            RichText::new("点击框体展开详情，点击右上角「!」或信号标签查看原因")
                                                .size(10.5)
                                                .color(palette.text_muted),
                                        );
                                    });
                                }
                                ui.separator();
                                ui.label(
                                    RichText::new("过滤强度 (ATR · 适用 5m/15m/1h)")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    for (mode, label) in [
                                        (SmcSensitivity::Relaxed, "宽松"),
                                        (SmcSensitivity::Standard, "标准"),
                                        (SmcSensitivity::Strict, "严格"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                self.config.smc.sensitivity == mode,
                                                label,
                                            )
                                            .clicked()
                                            && self.config.smc.sensitivity != mode
                                        {
                                            self.config.smc.sensitivity = mode;
                                            changed = true;
                                        }
                                    }
                                });
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new("最大显示数量")
                                        .size(11.0)
                                        .color(palette.text_secondary),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("结构")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.smc.max_structures)
                                                .range(2..=24)
                                                .speed(0.2),
                                        )
                                        .changed();
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("信号")
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    );
                                    changed |= ui
                                        .add_sized(
                                            Vec2::new(42.0, 22.0),
                                            egui::DragValue::new(&mut self.config.smc.max_signals)
                                                .range(2..=30)
                                                .speed(0.2),
                                        )
                                        .changed();
                                });
                            });
                        }

                        // Chart display quick toggles
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("图表显示")
                                .size(11.0)
                                .color(palette.text_muted),
                        );
                        let mut mono =
                            self.config.candle_color_scheme == CandleColorScheme::Monochrome;
                        if ui.checkbox(&mut mono, "黑白 K 线配色").changed() {
                            self.config.candle_color_scheme = if mono {
                                CandleColorScheme::Monochrome
                            } else {
                                CandleColorScheme::Color
                            };
                            changed = true;
                        }
                        changed |= ui
                            .checkbox(&mut self.config.show_grid, "显示背景网格")
                            .changed();
                        changed |= ui
                            .checkbox(&mut self.config.show_chart_positions, "显示持仓与强平线")
                            .changed();
                        changed |= ui
                            .checkbox(&mut self.config.show_chart_orders, "显示挂单与止盈止损线")
                            .changed();
                    });
                if changed {
                    self.save_config();
                }
            },
        );

        // Bar Replay toggle button
        let compact_replay = is_portrait_viewport(ctx) || ctx.screen_rect().width() < 780.0;
        let replay_active = !self.replay.is_off();
        let replay_resp = if compact_replay {
            top_icon_button(
                ui,
                replay_active,
                if replay_active {
                    "退出 K 线回放"
                } else {
                    "K 线回放（复盘练习，支持全部画线与 EMA20）"
                },
                palette,
                draw_replay_icon,
            )
        } else {
            let lbl_g = ui.painter().layout_no_wrap(
                "回放".to_string(),
                egui::FontId::proportional(12.0),
                Color32::PLACEHOLDER,
            );
            let (rrect, rresp) =
                ui.allocate_exact_size(Vec2::new(lbl_g.size().x + 30.0, 26.0), Sense::click());
            if ui.is_rect_visible(rrect) {
                if replay_active {
                    ui.painter()
                        .rect_filled(rrect, Rounding::same(6.0), palette.active_fill);
                } else if rresp.hovered() {
                    ui.painter()
                        .rect_filled(rrect, Rounding::same(6.0), palette.hover_bg);
                }
                let fg = if replay_active {
                    palette.active_text
                } else if rresp.hovered() {
                    palette.text_primary
                } else {
                    palette.text_secondary
                };
                draw_replay_icon(
                    ui.painter(),
                    Rect::from_center_size(
                        Pos2::new(rrect.left() + 12.0, rrect.center().y),
                        Vec2::splat(13.0),
                    ),
                    fg,
                );
                ui.painter().galley(
                    Pos2::new(rrect.left() + 22.0, rrect.center().y - lbl_g.size().y * 0.5),
                    lbl_g,
                    fg,
                );
            }
            if rresp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            rresp.on_hover_text(if replay_active {
                "退出 K 线回放并恢复实时行情"
            } else {
                "K 线回放（复盘练习，自动开启 EMA20 并隔离画线）"
            })
        };
        if replay_resp.clicked() {
            if self.replay.is_off() {
                if !self.replay.begin_selecting(&self.candles) {
                    self.set_toast(false, "历史 K 线加载中，请稍后再开启回放".to_string());
                } else {
                    self.show_trade_panels = false;
                    self.chart_state.reset_transient();
                }
            } else if self.replay.is_selecting() {
                self.replay.cancel_selecting();
            } else {
                self.exit_replay(Some("已退出回放模式，恢复实时行情"));
            }
        }
    }

    fn render_top_bar_utilities(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        portrait: bool,
        palette: &ThemePalette,
    ) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            // Trade drawer toggle
            let trade_label = if !portrait {
                if let Some(u) = self.balances.iter().find(|b| b.asset == "USDT") {
                    format!("交易 · {:.0}U", u.available_balance)
                } else {
                    "交易".to_string()
                }
            } else if !self.positions.is_empty() {
                format!("交易 · {}", self.positions.len())
            } else {
                "交易".to_string()
            };
            let trade_resp = ui.add(
                egui::Button::new(RichText::new(trade_label).size(12.0).color(
                    if self.show_trade_panels {
                        Color32::WHITE
                    } else {
                        palette.text_primary
                    },
                ))
                .fill(if self.show_trade_panels {
                    palette.accent
                } else {
                    palette.surface_bg
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if self.show_trade_panels {
                        palette.accent
                    } else {
                        palette.border
                    },
                ))
                .rounding(Rounding::same(7.0))
                .min_size(Vec2::new(54.0, 26.0)),
            );
            if trade_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if trade_resp
                .on_hover_text("展开 / 收起下单面板与持仓挂单列表")
                .clicked()
            {
                if self.replay.is_active() {
                    self.set_toast(
                        false,
                        "回放模式下已暂停实盘交易，退出回放后可下单".to_string(),
                    );
                } else {
                    self.show_trade_panels = !self.show_trade_panels;
                    if self.show_trade_panels {
                        self.glossary.open = false;
                    }
                }
            }

            // Price Action glossary toggle button
            let glossary_resp = if portrait {
                top_icon_button(
                    ui,
                    self.glossary.open,
                    "Price Action 术语速查",
                    palette,
                    draw_glossary_icon,
                )
            } else {
                let lbl_g = ui.painter().layout_no_wrap(
                    "术语".to_string(),
                    egui::FontId::proportional(12.0),
                    Color32::PLACEHOLDER,
                );
                let (grect, gresp) =
                    ui.allocate_exact_size(Vec2::new(lbl_g.size().x + 30.0, 26.0), Sense::click());
                if ui.is_rect_visible(grect) {
                    if self.glossary.open {
                        ui.painter()
                            .rect_filled(grect, Rounding::same(6.0), palette.active_fill);
                    } else if gresp.hovered() {
                        ui.painter()
                            .rect_filled(grect, Rounding::same(6.0), palette.hover_bg);
                    }
                    let fg = if self.glossary.open {
                        palette.active_text
                    } else if gresp.hovered() {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    };
                    draw_glossary_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(grect.left() + 12.0, grect.center().y),
                            Vec2::splat(13.0),
                        ),
                        fg,
                    );
                    ui.painter().galley(
                        Pos2::new(grect.left() + 22.0, grect.center().y - lbl_g.size().y * 0.5),
                        lbl_g,
                        fg,
                    );
                }
                if gresp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                gresp.on_hover_text(if cfg!(target_os = "macos") {
                    "Price Action 术语速查 (Cmd+G)"
                } else {
                    "Price Action 术语速查 (Ctrl+G)"
                })
            };
            if glossary_resp.clicked() {
                self.glossary.open = !self.glossary.open;
                if self.glossary.open {
                    self.glossary.focus_search = true;
                    self.show_trade_panels = false;
                }
            }

            // Settings gear button (consolidates Chart, Proxy, API & Updates)
            let has_update = matches!(
                &self.update_state,
                UpdateState::Result(info) if info.has_update
            );
            let settings_resp = top_icon_button(
                ui,
                self.show_settings_modal,
                if has_update {
                    "发现新版本！点击打开「设置 → 关于与更新」"
                } else if cfg!(target_os = "macos") {
                    "设置 (Cmd+,)"
                } else {
                    "设置 (Ctrl+,)"
                },
                palette,
                draw_settings_icon,
            );
            if has_update {
                ui.painter().circle_filled(
                    Pos2::new(
                        settings_resp.rect.right() - 4.0,
                        settings_resp.rect.top() + 5.0,
                    ),
                    3.5,
                    palette.bull,
                );
            }
            if settings_resp.clicked() {
                if has_update {
                    self.settings_tab = SettingsTab::About;
                }
                self.show_settings_modal = !self.show_settings_modal;
            }

            // Theme icon toggle
            let is_dark = self.config.theme == ThemeMode::Dark;
            if top_icon_button(
                ui,
                false,
                if is_dark {
                    "切换到白天主题"
                } else {
                    "切换到夜晚主题"
                },
                palette,
                if is_dark {
                    draw_sun_icon
                } else {
                    draw_moon_icon
                },
            )
            .clicked()
            {
                self.config.theme = self.config.theme.toggle();
                self.save_config();
            }

            // Mobile manual Portrait / Landscape toggle
            #[cfg(target_os = "android")]
            {
                let next_ori = if portrait {
                    crate::model::ScreenOrientation::Landscape
                } else {
                    crate::model::ScreenOrientation::Portrait
                };
                let tip = if portrait {
                    "手动切换为横屏"
                } else {
                    "手动切换为竖屏"
                };
                if top_icon_button(
                    ui,
                    self.config.screen_orientation != crate::model::ScreenOrientation::Auto,
                    tip,
                    palette,
                    crate::theme::draw_rotate_screen_icon,
                )
                .clicked()
                {
                    self.config.screen_orientation = next_ori;
                    crate::clipboard::set_screen_orientation(next_ori.as_android_mode());
                    self.save_config();
                    self.set_toast(
                        true,
                        if portrait {
                            "已切换为横屏（可在设置中恢复自动旋转）".into()
                        } else {
                            "已切换为竖屏（可在设置中恢复自动旋转）".into()
                        },
                    );
                }
            }

            // Minimal connection status pill
            let (status_txt, dot_color, tip) = match &self.status {
                ConnectionStatus::Live => (
                    "实时",
                    palette.bull,
                    "Binance 合约行情已连接（点击重连）".to_string(),
                ),
                ConnectionStatus::Connecting => (
                    "连接中",
                    palette.warning,
                    "正在连接 Binance 合约行情...".to_string(),
                ),
                ConnectionStatus::Error(err) => (
                    "失败",
                    palette.bear,
                    format!("{err}\n（点击重连或前往「设置 → 网络与代理」）"),
                ),
                ConnectionStatus::Disconnected => {
                    ("离线", palette.text_muted, "未连接（点击重连）".to_string())
                }
            };
            if portrait {
                let (st_rect, st_resp) =
                    ui.allocate_exact_size(Vec2::new(22.0, 26.0), Sense::click());
                if ui.is_rect_visible(st_rect) {
                    if st_resp.hovered() {
                        ui.painter()
                            .rect_filled(st_rect, Rounding::same(6.0), palette.hover_bg);
                    }
                    ui.painter().circle_filled(st_rect.center(), 4.0, dot_color);
                }
                if st_resp.on_hover_text(tip).clicked() {
                    self.switch_feed(ctx, false);
                }
            } else {
                let st_g = ui.painter().layout_no_wrap(
                    status_txt.to_string(),
                    egui::FontId::proportional(11.5),
                    palette.text_secondary,
                );
                let (st_rect, st_resp) =
                    ui.allocate_exact_size(Vec2::new(st_g.size().x + 22.0, 26.0), Sense::click());
                if ui.is_rect_visible(st_rect) {
                    if st_resp.hovered() {
                        ui.painter()
                            .rect_filled(st_rect, Rounding::same(6.0), palette.hover_bg);
                    }
                    ui.painter().circle_filled(
                        Pos2::new(st_rect.left() + 8.0, st_rect.center().y),
                        3.3,
                        dot_color,
                    );
                    ui.painter().galley(
                        Pos2::new(
                            st_rect.left() + 16.0,
                            st_rect.center().y - st_g.size().y * 0.5,
                        ),
                        st_g,
                        if st_resp.hovered() {
                            palette.text_primary
                        } else {
                            palette.text_secondary
                        },
                    );
                }
                if st_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if st_resp.on_hover_text(tip).clicked() {
                    self.switch_feed(ctx, false);
                }
            }

            // Subtle indicator badge when API is synced (landscape/PC)
            if !portrait && self.trade_status == TradeConnectionStatus::Synced {
                self.render_api_synced_badge(ui, palette);
            }
        });
    }

    fn render_api_synced_badge(&mut self, ui: &mut egui::Ui, palette: &ThemePalette) {
        let api_g = ui.painter().layout_no_wrap(
            "API".to_string(),
            egui::FontId::proportional(11.0),
            palette.bull,
        );
        let (ar, aresp) =
            ui.allocate_exact_size(Vec2::new(api_g.size().x + 12.0, 22.0), Sense::click());
        if ui.is_rect_visible(ar) {
            ui.painter().rect_filled(
                ar,
                Rounding::same(6.0),
                Color32::from_rgba_unmultiplied(
                    palette.bull.r(),
                    palette.bull.g(),
                    palette.bull.b(),
                    26,
                ),
            );
            ui.painter()
                .galley(ar.center() - api_g.size() * 0.5, api_g, palette.bull);
        }
        if aresp
            .on_hover_text("实盘 API 已同步（点击打开设置）")
            .clicked()
        {
            self.settings_tab = SettingsTab::Api;
            self.show_settings_modal = true;
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        let portrait = is_portrait_viewport(ctx);
        let compact_bar = ctx.screen_rect().width() < 780.0;
        let top_frame = Frame::none()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(10.0, if portrait { 4.0 } else { 0.0 }));
        egui::TopBottomPanel::top("top_bar")
            .frame(top_frame)
            .exact_height(if portrait { 74.0 } else { 42.0 })
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let bottom_y = rect.bottom() + if portrait { 4.0 } else { 0.0 };
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() - 10.0, bottom_y),
                        Pos2::new(rect.right() + 10.0, bottom_y),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                if portrait {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // Row 1: Symbol + Trade / Settings / Theme / Status
                    ui.horizontal(|ui| {
                        ui.set_height(31.0);
                        ui.spacing_mut().item_spacing.x = 4.0;
                        self.render_symbol_trigger_btn(ui, ctx, true, palette);
                        self.render_top_bar_utilities(ui, ctx, true, palette);
                    });
                    // Row 2: Timeframes + Candle style + Indicators + Tool rail toggle
                    ui.horizontal(|ui| {
                        ui.set_height(31.0);
                        ui.spacing_mut().item_spacing.x = 3.0;
                        self.render_timeframe_controls(ui, ctx, palette);
                        toolbar_divider(ui, palette);
                        self.render_candle_and_indicators(ui, ctx, palette);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if top_icon_button(
                                ui,
                                self.show_portrait_tool_rail,
                                "展开 / 收起左侧画线工具栏",
                                palette,
                                |painter, r, fg| {
                                    draw_tool_icon(painter, r, fg, ToolKind::TrendLine, palette)
                                },
                            )
                            .clicked()
                            {
                                self.show_portrait_tool_rail = !self.show_portrait_tool_rail;
                            }
                            if self.trade_status == TradeConnectionStatus::Synced {
                                self.render_api_synced_badge(ui, palette);
                            }
                        });
                    });
                } else {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        self.render_symbol_trigger_btn(ui, ctx, compact_bar, palette);
                        toolbar_divider(ui, palette);
                        self.render_timeframe_controls(ui, ctx, palette);
                        toolbar_divider(ui, palette);
                        self.render_candle_and_indicators(ui, ctx, palette);
                        self.render_top_bar_utilities(ui, ctx, false, palette);
                    });
                }
            });
    }

    fn render_symbol_modal(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if !self.show_symbol_modal {
            return;
        }
        let mut close = false;
        let mut chosen: Option<String> = None;
        let mut add_to_watchlist: Option<String> = None;
        let mut remove_from_watchlist: Option<String> = None;

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }

        // Translucent backdrop
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("symbol_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
                if resp.clicked() {
                    close = true;
                }
            });

        let sym_w = 440.0_f32.min((screen.width() - 24.0).max(260.0));
        let sym_h = 380.0_f32.min((screen.height() - 28.0).max(220.0));
        let top_offset = if screen.height() < 500.0 { 14.0 } else { 96.0 };
        egui::Window::new("品种搜索")
            .id(egui::Id::new("symbol_search_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, top_offset))
            .fixed_size(Vec2::new(sym_w, sym_h))
            .frame(
                Frame::none()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border_strong))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(0.0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_min_size(Vec2::new(sym_w, sym_h));
                ui.set_max_size(Vec2::new(sym_w, sym_h));

                // Header
                Frame::none()
                    .inner_margin(Margin::symmetric(16.0, 12.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(sym_w - 32.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("品种搜索")
                                        .size(14.5)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if top_icon_button(
                                            ui,
                                            false,
                                            "关闭 (Esc)",
                                            palette,
                                            draw_close_icon,
                                        )
                                        .clicked()
                                        {
                                            close = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(8.0);
                            let resp = tv_input_field(
                                ui,
                                "symbol_modal_input",
                                &mut self.symbol_input,
                                "输入合约代码，如 BTCUSDT、PEPEUSDT，按回车跳转…",
                                false,
                                true,
                                palette,
                            );
                            if self.focus_symbol_input && !ui.is_sizing_pass() {
                                resp.request_focus();
                                self.focus_symbol_input = false;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                if let Some(sym) = normalize_symbol_input(&self.symbol_input) {
                                    chosen = Some(sym);
                                }
                            }
                        });
                    });

                let (hdiv, _) = ui.allocate_exact_size(Vec2::new(sym_w, 1.0), Sense::hover());
                ui.painter().rect_filled(hdiv, 0.0, palette.border);

                // Filtered watchlist + quick add
                let query = self.symbol_input.trim().to_uppercase();
                let preview = normalize_symbol_input(&self.symbol_input);
                let can_add = preview.as_ref().is_some_and(|p| {
                    !self
                        .config
                        .watchlist
                        .iter()
                        .any(|w| w.eq_ignore_ascii_case(p))
                });
                let can_remove = self.config.watchlist.len() > 1;
                Frame::none()
                    .inner_margin(Margin::symmetric(8.0, 8.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(sym_w - 16.0);
                            egui::ScrollArea::vertical()
                                .id_salt("symbol_list_scroll")
                                .max_height(sym_h - 108.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;

                                    if can_add {
                                        if let Some(ref sym) = preview {
                                            Frame::none()
                                                .fill(palette.surface_bg)
                                                .stroke(Stroke::new(1.0_f32, palette.border))
                                                .rounding(Rounding::same(5.0))
                                                .inner_margin(Margin::symmetric(10.0, 7.0))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(sym)
                                                                .monospace()
                                                                .strong()
                                                                .size(12.5)
                                                                .color(palette.text_primary),
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                ui.spacing_mut().item_spacing.x =
                                                                    6.0;
                                                                if accent_button(
                                                                    ui,
                                                                    "+ 加入自选",
                                                                    82.0,
                                                                    24.0,
                                                                    palette,
                                                                )
                                                                .clicked()
                                                                {
                                                                    add_to_watchlist =
                                                                        Some(sym.clone());
                                                                    chosen = Some(sym.clone());
                                                                }
                                                                if ghost_button(
                                                                    ui, "打开", 52.0, 24.0, palette,
                                                                )
                                                                .clicked()
                                                                {
                                                                    chosen = Some(sym.clone());
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(4.0);
                                        }
                                    }

                                    for sym in &self.config.watchlist {
                                        let desc = symbol_desc(sym);
                                        if !query.is_empty()
                                            && !sym.contains(&query)
                                            && !desc.to_uppercase().contains(&query)
                                        {
                                            continue;
                                        }
                                        let is_cur = self.config.symbol.eq_ignore_ascii_case(sym);
                                        let row_w = ui.available_width();
                                        let (rr, rresp) = ui.allocate_exact_size(
                                            Vec2::new(row_w, 38.0),
                                            Sense::click(),
                                        );
                                        let del_rect = Rect::from_center_size(
                                            Pos2::new(rr.right() - 18.0, rr.center().y),
                                            Vec2::splat(20.0),
                                        );
                                        let hover_del = can_remove
                                            && rresp
                                                .hover_pos()
                                                .is_some_and(|p| del_rect.contains(p));
                                        if ui.is_rect_visible(rr) {
                                            let bg = if is_cur {
                                                palette.active_fill
                                            } else if rresp.hovered() {
                                                palette.hover_bg
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            if bg != Color32::TRANSPARENT {
                                                ui.painter().rect_filled(
                                                    rr,
                                                    Rounding::same(4.0),
                                                    bg,
                                                );
                                            }
                                            ui.painter().text(
                                                Pos2::new(rr.left() + 12.0, rr.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                sym,
                                                egui::FontId::monospace(13.0),
                                                if is_cur {
                                                    palette.active_text
                                                } else {
                                                    palette.text_primary
                                                },
                                            );
                                            ui.painter().text(
                                                Pos2::new(rr.left() + 112.0, rr.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                desc,
                                                egui::FontId::proportional(11.5),
                                                palette.text_secondary,
                                            );
                                            let tag_x = if can_remove {
                                                rr.right() - 34.0
                                            } else {
                                                rr.right() - 12.0
                                            };
                                            ui.painter().text(
                                                Pos2::new(tag_x, rr.center().y),
                                                egui::Align2::RIGHT_CENTER,
                                                "BINANCE",
                                                egui::FontId::proportional(10.0),
                                                palette.text_muted,
                                            );
                                            if can_remove {
                                                draw_close_icon(
                                                    ui.painter(),
                                                    del_rect.shrink(4.0),
                                                    if hover_del {
                                                        palette.bear
                                                    } else {
                                                        palette.text_muted
                                                    },
                                                );
                                            }
                                        }
                                        if rresp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if rresp.clicked() {
                                            if can_remove
                                                && rresp
                                                    .interact_pointer_pos()
                                                    .is_some_and(|p| del_rect.contains(p))
                                            {
                                                remove_from_watchlist = Some(sym.clone());
                                            } else {
                                                chosen = Some(sym.clone());
                                            }
                                        }
                                    }
                                });
                        });
                    });
            });

        if let Some(sym) = add_to_watchlist {
            if !self
                .config
                .watchlist
                .iter()
                .any(|w| w.eq_ignore_ascii_case(&sym))
            {
                self.config.watchlist.push(sym);
                self.save_config();
            }
        }
        if let Some(sym) = remove_from_watchlist {
            self.config
                .watchlist
                .retain(|w| !w.eq_ignore_ascii_case(&sym));
            self.save_config();
        }
        if let Some(sym) = chosen {
            if sym != self.config.symbol {
                self.config.symbol = sym.clone();
                self.switch_feed(ctx, true);
            }
            self.symbol_input = sym;
            close = true;
        }
        if close {
            self.show_symbol_modal = false;
        }
    }

    fn render_settings_modal(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if !self.show_settings_modal {
            return;
        }
        let mut close = false;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("settings_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
                if resp.clicked() {
                    close = true;
                }
            });

        let mut api_action = None;
        let mut cfg_dirty = false;
        let modal_w = 620.0_f32.min((screen.width() - 24.0).max(300.0));
        let modal_h = 460.0_f32.min((screen.height() - 28.0).max(260.0));
        let narrow_settings = modal_w < 480.0;
        let header_h = 46.0_f32;
        let sidebar_w = if modal_w < 540.0 { 126.0 } else { 152.0 };
        let body_h = modal_h - header_h - 1.0;
        let content_w = if narrow_settings {
            modal_w
        } else {
            modal_w - sidebar_w - 1.0
        };

        egui::Window::new("设置")
            .id(egui::Id::new("unified_settings_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(modal_w, modal_h))
            .frame(
                Frame::none()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border_strong))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(0.0)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_min_size(Vec2::new(modal_w, modal_h));
                ui.set_max_size(Vec2::new(modal_w, modal_h));

                // Header bar
                ui.allocate_ui_with_layout(
                    Vec2::new(modal_w, header_h),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new("设置")
                                .size(15.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(12.0);
                            if top_icon_button(ui, false, "关闭 (Esc)", palette, draw_close_icon)
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    },
                );

                // Horizontal divider
                let (hdiv, _) = ui.allocate_exact_size(Vec2::new(modal_w, 1.0), Sense::hover());
                ui.painter().rect_filled(hdiv, 0.0, palette.border);

                if narrow_settings {
                    // Compact horizontal tabs for mobile portrait
                    let tab_bar_h = 38.0_f32;
                    Frame::none()
                        .inner_margin(Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.set_width(modal_w - 20.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for (tab, label) in [
                                    (SettingsTab::Chart, "图表"),
                                    (SettingsTab::Network, "网络"),
                                    (SettingsTab::Api, "实盘"),
                                    (SettingsTab::About, "更新"),
                                ] {
                                    if pill_button(ui, label, self.settings_tab == tab, palette)
                                        .clicked()
                                    {
                                        self.settings_tab = tab;
                                    }
                                }
                            });
                        });
                    let (tdiv, _) = ui.allocate_exact_size(Vec2::new(modal_w, 1.0), Sense::hover());
                    ui.painter().rect_filled(tdiv, 0.0, palette.border);

                    let scroll_h = (body_h - tab_bar_h - 1.0).max(120.0);
                    Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            let inner_w = modal_w - 32.0;
                            ui.vertical(|ui| {
                                ui.set_width(inner_w);
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("settings_content_scroll_narrow")
                                    .max_height((scroll_h - 24.0).max(100.0))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width(inner_w);
                                        let (act, dirty) =
                                            self.render_settings_tab_body(ui, ctx, palette);
                                        if act.is_some() {
                                            api_action = act;
                                        }
                                        cfg_dirty |= dirty;
                                    });
                            });
                        });
                } else {
                    // Two-column body for landscape / desktop
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Left sidebar
                        ui.allocate_ui_with_layout(
                            Vec2::new(sidebar_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                Frame::none()
                                    .inner_margin(Margin::symmetric(8.0, 10.0))
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            let item_w = sidebar_w - 16.0;
                                            for (tab, label) in [
                                                (SettingsTab::Chart, "图表与外观"),
                                                (SettingsTab::Network, "网络与代理"),
                                                (SettingsTab::Api, "实盘 API 与风控"),
                                                (SettingsTab::About, "关于与更新"),
                                            ] {
                                                let selected = self.settings_tab == tab;
                                                let (rr, rresp) = ui.allocate_exact_size(
                                                    Vec2::new(item_w, 34.0),
                                                    Sense::click(),
                                                );
                                                if ui.is_rect_visible(rr) {
                                                    let bg = if selected {
                                                        palette.active_fill
                                                    } else if rresp.hovered() {
                                                        palette.hover_bg
                                                    } else {
                                                        Color32::TRANSPARENT
                                                    };
                                                    if bg != Color32::TRANSPARENT {
                                                        ui.painter().rect_filled(
                                                            rr,
                                                            Rounding::same(7.0),
                                                            bg,
                                                        );
                                                    }
                                                    if selected {
                                                        let bar = Rect::from_min_max(
                                                            Pos2::new(rr.left(), rr.top() + 7.0),
                                                            Pos2::new(
                                                                rr.left() + 3.0,
                                                                rr.bottom() - 7.0,
                                                            ),
                                                        );
                                                        ui.painter().rect_filled(
                                                            bar,
                                                            Rounding::same(1.5),
                                                            palette.accent,
                                                        );
                                                    }
                                                    ui.painter().text(
                                                        Pos2::new(rr.left() + 12.0, rr.center().y),
                                                        egui::Align2::LEFT_CENTER,
                                                        label,
                                                        egui::FontId::proportional(12.5),
                                                        if selected {
                                                            palette.active_text
                                                        } else if rresp.hovered() {
                                                            palette.text_primary
                                                        } else {
                                                            palette.text_secondary
                                                        },
                                                    );
                                                }
                                                if rresp.hovered() {
                                                    ctx.set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if rresp.clicked() {
                                                    self.settings_tab = tab;
                                                }
                                            }
                                        });
                                    });
                            },
                        );

                        // Vertical divider
                        let (vdiv, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, body_h), Sense::hover());
                        ui.painter().rect_filled(vdiv, 0.0, palette.border);

                        // Right content area
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_w, body_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                Frame::none()
                                    .inner_margin(Margin::symmetric(20.0, 16.0))
                                    .show(ui, |ui| {
                                        let inner_w = content_w - 40.0;
                                        ui.vertical(|ui| {
                                            ui.set_width(inner_w);
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                            egui::ScrollArea::vertical()
                                                .id_salt("settings_content_scroll")
                                                .max_height(body_h - 32.0)
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    ui.set_width(inner_w);
                                                    let (act, dirty) = self
                                                        .render_settings_tab_body(ui, ctx, palette);
                                                    if act.is_some() {
                                                        api_action = act;
                                                    }
                                                    cfg_dirty |= dirty;
                                                });
                                        });
                                    });
                            },
                        );
                    });
                }
            });

        if cfg_dirty {
            self.save_config();
        }
        if let Some(act) = api_action {
            self.execute_api_action(act, ctx);
        }
        if close {
            self.show_settings_modal = false;
        }
    }

    fn render_settings_tab_body(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ThemePalette,
    ) -> (Option<ApiModalAction>, bool) {
        let mut api_action = None;
        let mut cfg_dirty = false;
        match self.settings_tab {
            SettingsTab::Chart => {
                ui.label(
                    RichText::new("外观与主题")
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("界面主题")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(ui, "白天", self.config.theme == ThemeMode::Light, palette)
                            .clicked()
                        {
                            self.config.theme = ThemeMode::Light;
                            cfg_dirty = true;
                        }
                        if pill_button(ui, "夜晚", self.config.theme == ThemeMode::Dark, palette)
                            .clicked()
                        {
                            self.config.theme = ThemeMode::Dark;
                            cfg_dirty = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("K 线样式")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(
                            ui,
                            "空心",
                            self.config.candle_style == CandleStyle::Hollow,
                            palette,
                        )
                        .clicked()
                        {
                            self.config.candle_style = CandleStyle::Hollow;
                            cfg_dirty = true;
                        }
                        if pill_button(
                            ui,
                            "实心",
                            self.config.candle_style == CandleStyle::Solid,
                            palette,
                        )
                        .clicked()
                        {
                            self.config.candle_style = CandleStyle::Solid;
                            cfg_dirty = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("K 线配色")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pill_button(
                            ui,
                            "黑白",
                            self.config.candle_color_scheme == CandleColorScheme::Monochrome,
                            palette,
                        )
                        .clicked()
                        {
                            self.config.candle_color_scheme = CandleColorScheme::Monochrome;
                            cfg_dirty = true;
                        }
                        if pill_button(
                            ui,
                            "彩色",
                            self.config.candle_color_scheme == CandleColorScheme::Color,
                            palette,
                        )
                        .clicked()
                        {
                            self.config.candle_color_scheme = CandleColorScheme::Color;
                            cfg_dirty = true;
                        }
                    });
                });
                if ui
                    .checkbox(
                        &mut self.config.show_grid,
                        RichText::new("显示背景网格")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                {
                    cfg_dirty = true;
                }

                #[cfg(target_os = "android")]
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("屏幕方向")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (ori, label) in [
                            (crate::model::ScreenOrientation::Landscape, "横屏"),
                            (crate::model::ScreenOrientation::Portrait, "竖屏"),
                            (crate::model::ScreenOrientation::Auto, "跟随"),
                        ] {
                            if pill_button(
                                ui,
                                label,
                                self.config.screen_orientation == ori,
                                palette,
                            )
                            .clicked()
                                && self.config.screen_orientation != ori
                            {
                                self.config.screen_orientation = ori;
                                crate::clipboard::set_screen_orientation(ori.as_android_mode());
                                cfg_dirty = true;
                            }
                        }
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("图表交易叠加")
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut self.config.show_chart_positions,
                        RichText::new("图表显示持仓与强平线")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                {
                    cfg_dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.config.show_chart_orders,
                        RichText::new("图表显示挂单与止盈止损线")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                {
                    cfg_dirty = true;
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(
                    RichText::new("坐标与画线")
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut self.viewport.auto_fit_y,
                        RichText::new("价格轴自动缩放 (Auto)")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                    && self.viewport.auto_fit_y
                    && !self.candles.is_empty()
                {
                    let mut tf = ChartTransform::new(
                        Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0)),
                        self.viewport,
                    );
                    tf.fit_y_to_candles(&self.candles);
                    self.viewport = tf.viewport;
                }
                if ui
                    .checkbox(
                        &mut self.viewport.log_scale,
                        RichText::new("对数坐标 (Log / 快捷键 L)")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                {
                    self.config.log_scale = self.viewport.log_scale;
                    cfg_dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.config.magnet_enabled,
                        RichText::new("OHLC 磁吸 (快捷键 M)")
                            .size(12.0)
                            .color(palette.text_primary),
                    )
                    .changed()
                {
                    cfg_dirty = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("仓位盒默认单笔风险 (USDT)")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_sized(
                                Vec2::new(110.0, 24.0),
                                egui::DragValue::new(&mut self.config.default_risk_usdt)
                                    .speed(5.0)
                                    .range(1.0..=1_000_000.0),
                            )
                            .changed()
                        {
                            cfg_dirty = true;
                        }
                    });
                });
            }
            SettingsTab::Network => {
                ui.label(
                    RichText::new("HTTP 代理设置")
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                Frame::none()
                    .fill(palette.surface_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new("同时作用于 REST 与 WebSocket 行情及交易连接。留空则直连（或自动读取系统 HTTPS_PROXY / HTTP_PROXY）。")
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("代理地址")
                        .size(11.5)
                        .color(palette.text_secondary),
                );
                ui.add_space(2.0);
                match tv_pasteable_input_field(
                    ui,
                    "settings_proxy_input",
                    &mut self.proxy_input,
                    "http://127.0.0.1:7897",
                    false,
                    true,
                    palette,
                ) {
                    Some(true) => self.set_toast(true, "已粘贴代理地址".into()),
                    Some(false) => self.set_toast(false, "剪贴板为空，请先复制后再粘贴".into()),
                    None => {}
                }
                ui.add_space(14.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    if accent_button(ui, "应用并重连", 98.0, 32.0, palette).clicked() {
                        self.config.proxy_url = self.proxy_input.trim().to_string();
                        self.exit_ip_state = ExitIpState::Idle;
                        self.exit_ip_rx = None;
                        self.switch_feed(ctx, false);
                        if let Some((k, s)) = load_credentials() {
                            self.trading
                                .connect(k, s, self.config.proxy_url.clone(), ctx.clone());
                        }
                        self.set_toast(true, "代理设置已应用并重新连接".into());
                    }
                    if ghost_button(ui, "清空直连", 86.0, 32.0, palette).clicked() {
                        self.proxy_input.clear();
                        self.config.proxy_url.clear();
                        self.exit_ip_state = ExitIpState::Idle;
                        self.exit_ip_rx = None;
                        self.switch_feed(ctx, false);
                        if let Some((k, s)) = load_credentials() {
                            self.trading
                                .connect(k, s, self.config.proxy_url.clone(), ctx.clone());
                        }
                        self.set_toast(true, "已清空代理并尝试直连".into());
                    }
                });
                ui.add_space(14.0);
                self.render_exit_ip_box(ui, ctx, palette);
            }
            SettingsTab::Api => {
                self.render_exit_ip_box(ui, ctx, palette);
                ui.add_space(10.0);
                let (act, dirty) = render_api_settings_content(
                    ui,
                    &mut self.api_modal,
                    &mut self.config,
                    &self.trade_status,
                    palette,
                );
                api_action = act;
                cfg_dirty |= dirty;
            }
            SettingsTab::About => {
                self.render_about_settings(ui, ctx, palette);
            }
        }
        (api_action, cfg_dirty)
    }

    fn render_about_settings(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ThemePalette,
    ) {
        ui.label(
            RichText::new("版本与更新")
                .size(12.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(4.0);
        Frame::none()
            .fill(palette.surface_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(Rounding::same(6.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("当前版本")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(current_version_label())
                                .size(12.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                    });
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(if cfg!(target_os = "android") {
                            "Android 端追踪 GitHub Releases 的 android-latest 滚动构建（可配合 Obtainium 自动提醒更新），检查更新自动复用代理设置。"
                        } else {
                            "桌面端追踪 GitHub Releases 最新正式版本，检查更新自动复用代理设置。"
                        })
                        .size(11.5)
                        .color(palette.text_secondary),
                    )
                    .wrap(),
                );
            });

        ui.add_space(12.0);
        let checking =
            matches!(self.update_state, UpdateState::Checking) || self.update_rx.is_some();
        if accent_button(
            ui,
            if checking {
                "正在检查更新..."
            } else {
                "检查更新"
            },
            116.0,
            30.0,
            palette,
        )
        .clicked()
            && !checking
        {
            self.trigger_update_check(ctx, false);
        }

        ui.add_space(12.0);
        match self.update_state.clone() {
            UpdateState::Idle => {}
            UpdateState::Checking => {
                ui.label(
                    RichText::new("正在连接 GitHub Releases 获取最新版本信息...")
                        .size(11.5)
                        .color(palette.text_secondary),
                );
            }
            UpdateState::Error(err) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "检查失败：{err}（若网络受限请在「网络与代理」配置 HTTP 代理后重试）"
                        ))
                        .size(11.5)
                        .color(palette.bear),
                    )
                    .wrap(),
                );
            }
            UpdateState::Result(info) => {
                Frame::none()
                    .fill(palette.surface_bg)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if info.has_update {
                            palette.bull
                        } else {
                            palette.border
                        },
                    ))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(if info.has_update {
                                format!("发现新版本：{}", info.title)
                            } else {
                                format!("已是最新：{}", info.title)
                            })
                            .size(12.5)
                            .strong()
                            .color(if info.has_update {
                                palette.bull
                            } else {
                                palette.text_primary
                            }),
                        );
                        if !info.published_at.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "发布时间 (UTC)：{} · {}",
                                    info.published_at, info.tag_name
                                ))
                                .size(11.0)
                                .color(palette.text_muted),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let dl_label = if cfg!(target_os = "android") {
                                "下载新版 APK"
                            } else {
                                "打开发布页"
                            };
                            if accent_button(ui, dl_label, 112.0, 28.0, palette).clicked() {
                                ctx.open_url(egui::OpenUrl::new_tab(info.download_url.clone()));
                            }
                            if ghost_button(ui, "复制链接", 84.0, 28.0, palette).clicked() {
                                if copy_text(ctx, &info.download_url) {
                                    self.set_toast(true, "已复制下载链接".into());
                                } else {
                                    self.set_toast(false, "写入系统剪贴板失败".into());
                                }
                            }
                            if cfg!(target_os = "android")
                                && ghost_button(ui, "发布页", 70.0, 28.0, palette).clicked()
                            {
                                ctx.open_url(egui::OpenUrl::new_tab(info.page_url.clone()));
                            }
                        });
                    });
            }
        }
    }

    fn render_tool_rail(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if is_portrait_viewport(ctx) && !self.show_portrait_tool_rail {
            return;
        }
        let rail_frame = Frame::none()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(6.0, 8.0));
        egui::SidePanel::left("tool_bar")
            .frame(rail_frame)
            .resizable(false)
            .exact_width(46.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.right() + 6.0, rect.top() - 8.0),
                        Pos2::new(rect.right() + 6.0, rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                egui::ScrollArea::vertical()
                    .id_salt("tool_bar_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            const TOOLS: [(ToolKind, &str); 7] = [
                                (ToolKind::Cursor, "指针 (1)"),
                                (ToolKind::HorizontalLine, "水平线 (2)"),
                                (ToolKind::TrendLine, "趋势线 (3)"),
                                (ToolKind::Rectangle, "矩形区域 (4)"),
                                (ToolKind::LongPosition, "做多盈亏比 (5)"),
                                (ToolKind::ShortPosition, "做空盈亏比 (6)"),
                                (ToolKind::Measure, "测距尺 (Shift+拖拽)"),
                            ];
                            for (tool, tip) in TOOLS {
                                if rail_icon_button(
                                    ui,
                                    self.active_tool == tool,
                                    true,
                                    tip,
                                    palette,
                                    |painter, r, fg| draw_tool_icon(painter, r, fg, tool, palette),
                                )
                                .clicked()
                                {
                                    self.active_tool = tool;
                                    self.chart_state.cancel_placing();
                                }
                            }

                            ui.add_space(4.0);
                            let (div_rect, _) = ui.allocate_exact_size(
                                egui::Vec2::new(24.0, 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().line_segment(
                                [
                                    Pos2::new(div_rect.left(), div_rect.center().y),
                                    Pos2::new(div_rect.right(), div_rect.center().y),
                                ],
                                Stroke::new(1.0_f32, palette.border),
                            );
                            ui.add_space(4.0);

                            if rail_icon_button(
                                ui,
                                self.config.magnet_enabled,
                                true,
                                if cfg!(target_os = "macos") {
                                    "OHLC 磁吸 (M，按住 Cmd 临时反转)"
                                } else {
                                    "OHLC 磁吸 (M，按住 Ctrl 临时反转)"
                                },
                                palette,
                                draw_magnet_icon,
                            )
                            .clicked()
                            {
                                self.config.magnet_enabled = !self.config.magnet_enabled;
                                self.save_config();
                            }
                            if rail_icon_button(
                                ui,
                                self.stay_in_drawing_mode,
                                true,
                                "保持绘图模式（连续画线，右键 / Esc 退出）",
                                palette,
                                draw_stay_drawing_icon,
                            )
                            .clicked()
                            {
                                self.stay_in_drawing_mode = !self.stay_in_drawing_mode;
                            }
                            if rail_icon_button(
                                ui,
                                false,
                                true,
                                "重置视图 (R)",
                                palette,
                                draw_reset_icon,
                            )
                            .clicked()
                            {
                                self.need_reset_view = true;
                            }

                            ui.add_space(4.0);
                            let (div_rect2, _) = ui.allocate_exact_size(
                                egui::Vec2::new(24.0, 1.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().line_segment(
                                [
                                    Pos2::new(div_rect2.left(), div_rect2.center().y),
                                    Pos2::new(div_rect2.right(), div_rect2.center().y),
                                ],
                                Stroke::new(1.0_f32, palette.border),
                            );
                            ui.add_space(4.0);

                            if rail_icon_button(
                                ui,
                                false,
                                self.active_drawings().can_undo(),
                                if cfg!(target_os = "macos") {
                                    "撤销 (Cmd+Z)"
                                } else {
                                    "撤销 (Ctrl+Z)"
                                },
                                palette,
                                draw_undo_icon,
                            )
                            .clicked()
                                && self.active_drawings_mut().undo()
                                && !self.replay.is_active()
                            {
                                self.drawings.save(&self.drawings_path);
                            }
                            if rail_icon_button(
                                ui,
                                false,
                                self.active_drawings().can_redo(),
                                if cfg!(target_os = "macos") {
                                    "重做 (Cmd+Shift+Z)"
                                } else {
                                    "重做 (Ctrl+Y)"
                                },
                                palette,
                                draw_redo_icon,
                            )
                            .clicked()
                                && self.active_drawings_mut().redo()
                                && !self.replay.is_active()
                            {
                                self.drawings.save(&self.drawings_path);
                            }
                            if rail_icon_button(
                                ui,
                                false,
                                true,
                                "清空当前币种画线",
                                palette,
                                draw_trash_icon,
                            )
                            .clicked()
                            {
                                let symbol = self.config.symbol.clone();
                                if self.active_drawings_mut().clear_symbol(&symbol) {
                                    self.chart_state.selected_id = None;
                                    self.chart_state.edit_popup_id = None;
                                    if !self.replay.is_active() {
                                        self.drawings.save(&self.drawings_path);
                                    }
                                }
                            }
                        });
                    });
            });
    }

    fn handle_ticket_action(&mut self, act: TicketAction, ctx: &egui::Context) {
        match act {
            TicketAction::Submit(req, ref_price) => {
                self.dispatch_or_confirm(PendingTradeConfirm::Place { req, ref_price }, ctx);
            }
            TicketAction::SetLeverage(lev) => {
                self.trading
                    .set_leverage(self.config.symbol.clone(), lev, ctx.clone());
            }
            TicketAction::OpenApiModal => {
                self.settings_tab = SettingsTab::Api;
                self.show_settings_modal = true;
            }
        }
    }

    fn handle_drawer_action(&mut self, act: DrawerAction, ctx: &egui::Context) {
        match act {
            DrawerAction::JumpSymbol(sym) => {
                if sym != self.config.symbol {
                    self.config.symbol = sym.clone();
                    self.symbol_input = sym;
                    self.switch_feed(ctx, true);
                }
            }
            DrawerAction::ClosePosition(pos) => {
                self.dispatch_or_confirm(PendingTradeConfirm::Close(pos), ctx);
            }
            DrawerAction::EditTpSl(pos) => {
                self.tp_sl_modal = Some(PositionTpSlModalState::from_position(
                    pos,
                    &self.open_orders,
                ));
            }
            DrawerAction::CancelOrder(ord) => {
                self.dispatch_or_confirm(PendingTradeConfirm::Cancel(ord), ctx);
            }
        }
    }

    fn render_trade_panels(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if !self.show_trade_panels {
            return;
        }
        let last_price = self.candles.last().map(|c| c.close);
        if is_portrait_viewport(ctx) {
            if let Some(ev) = render_portrait_trade_sheet(
                ctx,
                &self.config.symbol,
                last_price,
                &self.balances,
                &self.positions,
                &self.open_orders,
                self.hedge_mode,
                &self.trade_status,
                &mut self.ticket,
                palette,
            ) {
                match ev {
                    PortraitSheetEvent::Ticket(act) => self.handle_ticket_action(act, ctx),
                    PortraitSheetEvent::Drawer(act) => self.handle_drawer_action(act, ctx),
                    PortraitSheetEvent::CloseSheet => self.show_trade_panels = false,
                }
            }
            return;
        }

        if let Some(act) = render_order_ticket(
            ctx,
            &self.config.symbol,
            last_price,
            &self.balances,
            &self.positions,
            self.hedge_mode,
            &self.trade_status,
            &mut self.ticket,
            palette,
        ) {
            self.handle_ticket_action(act, ctx);
        }

        if let Some(dact) = render_positions_orders_drawer(
            ctx,
            &self.positions,
            &self.open_orders,
            &mut self.ticket.drawer_tab,
            palette,
        ) {
            self.handle_drawer_action(dact, ctx);
        }
    }

    fn render_toast(&self, ui: &egui::Ui, palette: &ThemePalette) {
        let Some((ok, msg, _)) = &self.toast else {
            return;
        };
        let rect = ui.max_rect();
        let bg = if *ok { palette.bull } else { palette.bear };
        let max_w = (rect.width() - 48.0).max(160.0);
        let galley = ui.painter().layout(
            msg.clone(),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
            max_w,
        );
        let box_size = galley.size() + egui::Vec2::new(22.0, 14.0);
        let toast_rect = egui::Rect::from_min_size(
            Pos2::new(
                rect.left() + 14.0,
                (rect.bottom() - box_size.y - 26.0).max(rect.top() + 8.0),
            ),
            box_size,
        );
        ui.painter()
            .rect_filled(toast_rect, Rounding::same(10.0), bg);
        ui.painter().galley(
            toast_rect.min + egui::Vec2::new(11.0, 7.0),
            galley,
            Color32::WHITE,
        );
    }

    fn execute_api_action(&mut self, act: ApiModalAction, ctx: &egui::Context) {
        match act {
            ApiModalAction::SaveAndConnect {
                api_key,
                api_secret,
            } => {
                let effective_secret = if api_secret.trim().is_empty() {
                    load_credentials().map(|(_, s)| s).unwrap_or_default()
                } else {
                    api_secret
                };
                match save_credentials(&api_key, &effective_secret) {
                    Ok(()) => {
                        self.api_modal.has_saved_secret = true;
                        self.api_modal.api_secret_input.clear();
                        self.api_modal.status_msg.clear();
                        self.show_settings_modal = false;
                        self.trading.connect(
                            api_key,
                            effective_secret,
                            self.config.proxy_url.clone(),
                            ctx.clone(),
                        );
                        self.set_toast(
                            true,
                            if cfg!(target_os = "macos") {
                                "密钥已存入 macOS 钥匙串，正在同步账户...".into()
                            } else if cfg!(target_os = "android") {
                                "密钥已加密存入 Android 应用私有沙盒，正在同步账户...".into()
                            } else {
                                "密钥已存入 Windows 凭据管理器，正在同步账户...".into()
                            },
                        );
                    }
                    Err(e) => self.api_modal.status_msg = e,
                }
            }
            ApiModalAction::Disconnect | ApiModalAction::ClearSaved => {
                let clearing = matches!(act, ApiModalAction::ClearSaved);
                if clearing {
                    let _ = delete_credentials();
                    self.api_modal.api_key_input.clear();
                    self.api_modal.api_secret_input.clear();
                    self.api_modal.has_saved_secret = false;
                }
                self.trading.disconnect();
                self.balances.clear();
                self.positions.clear();
                self.open_orders.clear();
                self.set_toast(
                    true,
                    if clearing {
                        "已清除本地凭据管理器中的 API 密钥"
                    } else {
                        "已断开 Binance 账户连接"
                    }
                    .into(),
                );
            }
        }
    }
}

impl eframe::App for MyRustTvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme != Some(self.config.theme) {
            apply_egui_theme(ctx, self.config.theme);
            self.applied_theme = Some(self.config.theme);
        }
        if !self.initialized {
            self.initialized = true;
            #[cfg(target_os = "android")]
            if self.config.screen_orientation != crate::model::ScreenOrientation::Auto {
                crate::clipboard::set_screen_orientation(
                    self.config.screen_orientation.as_android_mode(),
                );
            }
            self.switch_feed(ctx, false);
            self.trigger_update_check(ctx, true);
            if let Some((k, s)) = load_credentials() {
                self.api_modal.api_key_input = k.clone();
                self.api_modal.has_saved_secret = true;
                self.trading
                    .connect(k, s, self.config.proxy_url.clone(), ctx.clone());
            }
        }

        // Global shortcuts for Symbol Search (Ctrl+K), Settings (Ctrl+,) & Glossary (Ctrl+G)
        if !ctx.wants_keyboard_input() {
            let (open_search, open_settings, toggle_glossary) = ctx.input(|i| {
                let cmd = i.modifiers.ctrl || i.modifiers.command;
                (
                    cmd && i.key_pressed(egui::Key::K),
                    cmd && i.key_pressed(egui::Key::Comma),
                    cmd && i.key_pressed(egui::Key::G),
                )
            });
            if open_search {
                self.symbol_input.clear();
                self.show_symbol_modal = true;
                self.focus_symbol_input = true;
            }
            if open_settings {
                self.show_settings_modal = !self.show_settings_modal;
            }
            if toggle_glossary {
                self.glossary.open = !self.glossary.open;
                if self.glossary.open {
                    self.glossary.focus_search = true;
                    self.show_trade_panels = false;
                }
            }
        }

        self.poll_market_events();
        self.poll_trade_events();
        self.poll_update_events();
        self.poll_exit_ip_events();
        self.flush_drawings_save_if_due(ctx);

        let portrait = is_portrait_viewport(ctx);
        let glossary_modal_open =
            self.glossary.open && (portrait || ctx.screen_rect().width() < 760.0);
        let modal_open = self.show_symbol_modal
            || self.show_settings_modal
            || self.tp_sl_modal.is_some()
            || self.pending_confirm.is_some()
            || glossary_modal_open;

        // Replay keyboard shortcuts & autoplay tick
        if !ctx.wants_keyboard_input() && !modal_open {
            if self.replay.is_selecting() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.replay.cancel_selecting();
            } else if self.replay.is_active() {
                let (toggle_play, left, right, shift) = ctx.input(|i| {
                    (
                        i.key_pressed(egui::Key::Space),
                        i.key_pressed(egui::Key::ArrowLeft),
                        i.key_pressed(egui::Key::ArrowRight),
                        i.modifiers.shift,
                    )
                });
                let step_mag: isize = if shift { 5 } else { 1 };
                if toggle_play {
                    self.replay.toggle_play(&self.candles);
                }
                if right {
                    let (_, reached_end) = self.replay.step_by(
                        step_mag,
                        &self.candles,
                        &mut self.viewport,
                        self.config.timeframe.interval_ms(),
                    );
                    if reached_end {
                        self.set_toast(true, "已回放至最新 K 线".to_string());
                    }
                } else if left {
                    self.replay.step_by(
                        -step_mag,
                        &self.candles,
                        &mut self.viewport,
                        self.config.timeframe.interval_ms(),
                    );
                }
            }
        }
        if self.replay.tick_autoplay(
            ctx,
            &self.candles,
            &mut self.viewport,
            self.config.timeframe.interval_ms(),
        ) {
            self.set_toast(true, "已回放至最新 K 线".to_string());
        }

        if let Some((_, _, t)) = &self.toast {
            let elapsed = t.elapsed();
            if elapsed >= TOAST_TTL {
                self.toast = None;
            } else {
                ctx.request_repaint_after(TOAST_TTL - elapsed);
            }
        }

        let palette = ThemePalette::from_mode(self.config.theme);
        self.render_top_bar(ctx, &palette);
        self.render_tool_rail(ctx, &palette);
        if !self.replay.is_active() {
            self.render_trade_panels(ctx, &palette);
        }
        render_glossary_panel(ctx, &mut self.glossary, portrait, &palette);

        egui::CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let replay_active = self.replay.is_active();
                let replay_overlay = self.replay.chart_overlay(self.candles.len());
                let visible_len = self.replay.visible_len(self.candles.len());
                let chart_candles = &self.candles[..visible_len];

                if self.need_reset_view && !chart_candles.is_empty() {
                    let mut tf =
                        ChartTransform::new(ui.available_rect_before_wrap(), self.viewport);
                    tf.reset_view(chart_candles, self.config.timeframe.interval_ms());
                    self.viewport = tf.viewport;
                    self.need_reset_view = false;
                }

                let block_shortcuts = modal_open || self.replay.is_selecting();
                let chart_positions: &[PositionInfo] =
                    if self.config.show_chart_positions && !replay_active {
                        &self.positions
                    } else {
                        &[]
                    };
                let chart_orders: &[OpenOrder] = if self.config.show_chart_orders && !replay_active
                {
                    &self.open_orders
                } else {
                    &[]
                };
                let active_drawings: &mut DrawingStore = if replay_active {
                    &mut self.replay.drawings
                } else {
                    &mut self.drawings
                };
                let out = render_chart(
                    ui,
                    &self.config.symbol,
                    self.config.timeframe,
                    chart_candles,
                    &mut self.viewport,
                    &mut self.active_tool,
                    &mut self.config.magnet_enabled,
                    self.stay_in_drawing_mode,
                    self.config.default_risk_usdt,
                    self.config.candle_style,
                    self.config.candle_color_scheme,
                    self.config.show_grid,
                    &self.config.fvg,
                    &self.config.ema,
                    &self.config.pa,
                    &self.config.smc,
                    &palette,
                    &self.status,
                    self.feed.server_time_offset_ms(),
                    block_shortcuts,
                    replay_overlay,
                    chart_positions,
                    chart_orders,
                    active_drawings,
                    &mut self.chart_state,
                );

                if let Some(term_id) = out.open_glossary_term {
                    self.glossary.open_term(term_id);
                    self.show_trade_panels = false;
                }

                if out.drawings_dirty && !replay_active {
                    self.schedule_drawings_save();
                }
                if out.config_dirty {
                    self.config.log_scale = self.viewport.log_scale;
                    self.save_config();
                }
                if out.need_older_history {
                    if let Some(first) = self.candles.first() {
                        self.feed.fetch_older(
                            self.config.symbol.clone(),
                            self.config.timeframe,
                            self.config.proxy_url.clone(),
                            first.open_time - 1,
                            ctx.clone(),
                        );
                    }
                }
                if let Some(picked_idx) = out.replay_picked_index {
                    let warmup_short = self.replay.start_at_index(
                        &self.candles,
                        picked_idx,
                        &mut self.config.ema,
                        &mut self.show_trade_panels,
                    );
                    self.replay.align_viewport_to_cursor(
                        &self.candles,
                        &mut self.viewport,
                        self.config.timeframe.interval_ms(),
                    );
                    self.chart_state.reset_transient();
                    let msg = if warmup_short {
                        "已进入回放（前序不足 20 根，EMA20 将在第 20 根起显示）"
                    } else {
                        "已进入 K 线回放（已自动开启 EMA20，画线独立隔离）"
                    };
                    self.set_toast(true, msg.to_string());
                }
                if let Some(plot_rect) = out.plot_rect {
                    let replay_action = if self.replay.is_selecting() {
                        render_selecting_banner(
                            ctx,
                            plot_rect,
                            self.feed.loading_older,
                            self.feed.no_more_older,
                            &palette,
                        )
                    } else if self.replay.is_active() {
                        render_replay_controls(
                            ctx,
                            plot_rect,
                            &self.replay,
                            &self.candles,
                            self.config.ema.enabled,
                            self.config.pa.enabled,
                            out.touch_bottom_bar_visible,
                            &palette,
                        )
                    } else {
                        None
                    };
                    if let Some(act) = replay_action {
                        match act {
                            ReplayControlAction::PickStart => {
                                self.replay.begin_selecting(&self.candles);
                                self.chart_state.reset_transient();
                            }
                            ReplayControlAction::StepBy(delta) => {
                                let (_, reached_end) = self.replay.step_by(
                                    delta,
                                    &self.candles,
                                    &mut self.viewport,
                                    self.config.timeframe.interval_ms(),
                                );
                                if reached_end && delta > 0 {
                                    self.set_toast(true, "已回放至最新 K 线".to_string());
                                }
                            }
                            ReplayControlAction::TogglePlay => {
                                self.replay.toggle_play(&self.candles);
                            }
                            ReplayControlAction::CycleSpeed => {
                                self.replay.speed = self.replay.speed.next();
                            }
                            ReplayControlAction::JumpTo(idx) => {
                                let reached_end = self.replay.jump_to(
                                    idx,
                                    &self.candles,
                                    &mut self.viewport,
                                    self.config.timeframe.interval_ms(),
                                );
                                if reached_end {
                                    self.set_toast(true, "已回放至最新 K 线".to_string());
                                }
                            }
                            ReplayControlAction::RandomStart => {
                                if let Some(idx) = self.replay.pick_random_start(
                                    &self.candles,
                                    &mut self.config.ema,
                                    &mut self.show_trade_panels,
                                ) {
                                    self.replay.align_viewport_to_cursor(
                                        &self.candles,
                                        &mut self.viewport,
                                        self.config.timeframe.interval_ms(),
                                    );
                                    self.chart_state.reset_transient();
                                    self.set_toast(
                                        true,
                                        format!("已随机跳转至第 {} 根 K 线开始盲测", idx + 1),
                                    );
                                } else {
                                    self.set_toast(false, "历史 K 线数量不足".to_string());
                                }
                            }
                            ReplayControlAction::ToggleEma => {
                                if self.config.ema.enabled {
                                    self.config.ema.enabled = false;
                                } else {
                                    self.config.ema.ensure_ema20_enabled();
                                }
                            }
                            ReplayControlAction::TogglePa => {
                                self.config.pa.enabled = !self.config.pa.enabled;
                            }
                            ReplayControlAction::LoadOlderHistory => {
                                if let Some(first) = self.candles.first() {
                                    self.feed.fetch_older(
                                        self.config.symbol.clone(),
                                        self.config.timeframe,
                                        self.config.proxy_url.clone(),
                                        first.open_time - 1,
                                        ctx.clone(),
                                    );
                                }
                            }
                            ReplayControlAction::CancelSelecting => {
                                self.replay.cancel_selecting();
                            }
                            ReplayControlAction::Exit => {
                                self.exit_replay(Some("已退出回放模式，恢复实时行情"));
                            }
                        }
                    }
                }
                if let Some(tact) = out.trade_action {
                    match tact {
                        ChartTradeAction::ClosePosition(pos) => {
                            self.dispatch_or_confirm(PendingTradeConfirm::Close(pos), ctx);
                        }
                        ChartTradeAction::CancelOrder(ord) => {
                            self.dispatch_or_confirm(PendingTradeConfirm::Cancel(ord), ctx);
                        }
                        ChartTradeAction::ModifyOrder { order, new_price } => {
                            self.dispatch_or_confirm(
                                PendingTradeConfirm::Modify { order, new_price },
                                ctx,
                            );
                        }
                        ChartTradeAction::OrderFromPositionBox {
                            is_long,
                            entry_price,
                            stop_price,
                            target_price,
                            qty,
                        } => {
                            self.ticket.prefill_from_box(
                                is_long,
                                entry_price,
                                stop_price,
                                target_price,
                                qty,
                            );
                            self.show_trade_panels = true;
                        }
                    }
                }

                self.render_toast(ui, &palette);
            });

        self.render_symbol_modal(ctx, &palette);
        self.render_settings_modal(ctx, &palette);

        if let Some(tpsl_confirm) = render_tp_sl_modal(ctx, &mut self.tp_sl_modal, &palette) {
            self.dispatch_or_confirm(tpsl_confirm, ctx);
        }

        if let Some(confirmed) = render_confirm_modal(ctx, &mut self.pending_confirm, &palette) {
            self.execute_confirmed(confirmed, ctx);
        }
    }
}
