use crate::binance::BinanceFeed;
use crate::chart::{render_chart, ChartInteractionState, ChartTradeAction};
use crate::drawing::{DrawingStore, ToolKind};
use crate::model::{
    app_data_dir, load_json, merge_older_candles, save_json, upsert_candle, AppConfig, Candle,
    ConnectionStatus, MarketEvent, Timeframe,
};
use crate::theme::{
    apply_egui_theme, draw_redo_icon, draw_tool_icon, draw_trash_icon, draw_undo_icon, pill_button,
    rail_icon_button, toolbar_divider, CandleStyle, ThemeMode, ThemePalette,
};
use crate::trade_panel::{
    render_api_modal, render_confirm_modal, render_order_ticket, render_positions_orders_drawer,
    ApiModalAction, ApiModalState, DrawerAction, OrderTicketState, PendingTradeConfirm,
    TicketAction,
};
use crate::trading::{
    delete_credentials, load_credentials, save_credentials, AccountBalance, OpenOrder,
    PositionInfo, TradeConnectionStatus, TradeEvent, TradingService,
};
use crate::transform::{ChartTransform, Viewport};
use egui::{Color32, Frame, Margin, Pos2, RichText, Rounding, Stroke};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PRESET_SYMBOLS: [&str; 6] = [
    "BTCUSDT", "ETHUSDT", "SOLUSDT", "BNBUSDT", "DOGEUSDT", "XRPUSDT",
];
const TOAST_TTL: Duration = Duration::from_secs(4);

pub struct MyRustTvApp {
    config: AppConfig,
    config_path: PathBuf,
    drawings_path: PathBuf,
    symbol_input: String,
    proxy_input: String,
    show_proxy_panel: bool,
    applied_theme: Option<ThemeMode>,
    candles: Vec<Candle>,
    viewport: Viewport,
    active_tool: ToolKind,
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
    pending_confirm: Option<PendingTradeConfirm>,
    toast: Option<(bool, String, Instant)>,
    initialized: bool,
    need_reset_view: bool,
}

impl MyRustTvApp {
    pub fn new() -> Self {
        let data_dir = app_data_dir();
        let config_path = data_dir.join("config.json");
        let drawings_path = data_dir.join("drawings.json");
        let config: AppConfig = load_json(&config_path).unwrap_or_default();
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
            proxy_input,
            show_proxy_panel: false,
            applied_theme: None,
            candles: Vec::new(),
            viewport,
            active_tool: ToolKind::Cursor,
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
            pending_confirm: None,
            toast: None,
            initialized: false,
            need_reset_view: true,
        }
    }

    fn save_config(&self) {
        let _ = save_json(&self.config_path, &self.config);
    }

    fn set_toast(&mut self, ok: bool, msg: String) {
        self.toast = Some((ok, msg, Instant::now()));
    }

    fn switch_feed(&mut self, ctx: &egui::Context) {
        self.candles.clear();
        self.need_reset_view = true;
        self.chart_state.selected_id = None;
        self.chart_state.edit_popup_id = None;
        self.feed.subscribe(
            self.config.symbol.clone(),
            self.config.timeframe,
            self.config.proxy_url.clone(),
            ctx.clone(),
        );
        self.save_config();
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
                } if request_id == active_id => {
                    if prepend {
                        self.feed.loading_older = false;
                        merge_older_candles(&mut self.candles, candles);
                    } else {
                        self.candles = candles;
                        self.need_reset_view = true;
                    }
                }
                MarketEvent::CandleUpdate { request_id, candle } if request_id == active_id => {
                    upsert_candle(&mut self.candles, candle);
                    candle_updated = true;
                }
                MarketEvent::Status { request_id, status } if request_id == active_id => {
                    self.status = status;
                }
                _ => {}
            }
        }
        if candle_updated && self.viewport.auto_fit_y && !self.candles.is_empty() {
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

    fn render_top_bar(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        let top_frame = Frame::none()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(10.0, 0.0));
        egui::TopBottomPanel::top("top_bar")
            .frame(top_frame)
            .exact_height(44.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() - 10.0, rect.bottom()),
                        Pos2::new(rect.right() + 10.0, rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.symbol_input)
                            .desired_width(82.0)
                            .font(egui::FontId::monospace(12.5))
                            .hint_text("BTCUSDT"),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let sym = self.symbol_input.trim().to_uppercase();
                        if !sym.is_empty() && sym != self.config.symbol {
                            self.config.symbol = sym.clone();
                            self.symbol_input = sym;
                            self.switch_feed(ctx);
                        }
                    }

                    for sym in PRESET_SYMBOLS {
                        let selected = self.config.symbol.eq_ignore_ascii_case(sym);
                        if pill_button(ui, sym.trim_end_matches("USDT"), selected, palette)
                            .clicked()
                            && !selected
                        {
                            self.config.symbol = sym.to_string();
                            self.symbol_input = sym.to_string();
                            self.switch_feed(ctx);
                        }
                    }

                    toolbar_divider(ui, palette);

                    for tf in [
                        Timeframe::M1,
                        Timeframe::M5,
                        Timeframe::M15,
                        Timeframe::H1,
                        Timeframe::H4,
                        Timeframe::D1,
                        Timeframe::W1,
                    ] {
                        let selected = self.config.timeframe == tf;
                        if pill_button(ui, tf.as_str(), selected, palette).clicked() && !selected {
                            self.config.timeframe = tf;
                            self.switch_feed(ctx);
                        }
                    }
                    ui.menu_button(
                        RichText::new("更多")
                            .size(12.0)
                            .color(palette.text_secondary),
                        |ui| {
                            for tf in [Timeframe::M3, Timeframe::M30, Timeframe::H2, Timeframe::H12]
                            {
                                let selected = self.config.timeframe == tf;
                                if ui.selectable_label(selected, tf.as_str()).clicked() {
                                    self.config.timeframe = tf;
                                    self.switch_feed(ctx);
                                    ui.close_menu();
                                }
                            }
                        },
                    );

                    toolbar_divider(ui, palette);

                    let is_hollow = self.config.candle_style == CandleStyle::Hollow;
                    if pill_button(ui, "空心K线", is_hollow, palette)
                        .on_hover_text("切换实心 / 空心 K 线（阳线空心、阴线实心）")
                        .clicked()
                    {
                        self.config.candle_style = self.config.candle_style.toggle();
                        self.save_config();
                    }
                    if pill_button(ui, "Auto", self.viewport.auto_fit_y, palette).clicked() {
                        self.viewport.auto_fit_y = !self.viewport.auto_fit_y;
                        if self.viewport.auto_fit_y {
                            self.need_reset_view = true;
                        }
                    }
                    if pill_button(ui, "Log", self.viewport.log_scale, palette)
                        .on_hover_text("对数坐标 (L)")
                        .clicked()
                    {
                        self.viewport.log_scale = !self.viewport.log_scale;
                        self.config.log_scale = self.viewport.log_scale;
                        self.save_config();
                    }
                    if pill_button(ui, "磁吸", self.config.magnet_enabled, palette)
                        .on_hover_text(if cfg!(target_os = "macos") {
                            "OHLC 磁吸 (M，按住 Cmd 临时反转)"
                        } else {
                            "OHLC 磁吸 (M，按住 Ctrl 临时反转)"
                        })
                        .clicked()
                    {
                        self.config.magnet_enabled = !self.config.magnet_enabled;
                        self.save_config();
                    }
                    if pill_button(ui, "重置", false, palette)
                        .on_hover_text("重置视图 (R)")
                        .clicked()
                    {
                        self.need_reset_view = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (dot, color, tip) = match &self.status {
                            ConnectionStatus::Live => (
                                "● 实时",
                                palette.bull,
                                "Binance 合约行情已连接（点击重连）".to_string(),
                            ),
                            ConnectionStatus::Connecting => (
                                "◌ 连接中",
                                Color32::from_rgb(245, 158, 11),
                                "正在连接 Binance 合约行情...".to_string(),
                            ),
                            ConnectionStatus::Error(err) => {
                                ("✕ 失败", palette.bear, format!("{err}\n（点击重连）"))
                            }
                            ConnectionStatus::Disconnected => (
                                "○ 离线",
                                palette.text_muted,
                                "未连接（点击重连）".to_string(),
                            ),
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(dot).size(12.0).color(color))
                                    .fill(palette.surface_bg)
                                    .stroke(Stroke::new(1.0_f32, palette.border))
                                    .rounding(Rounding::same(6.0)),
                            )
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.switch_feed(ctx);
                        }

                        if pill_button(ui, self.config.theme.next_label(), false, palette)
                            .on_hover_text("切换白天 / 夜晚主题")
                            .clicked()
                        {
                            self.config.theme = self.config.theme.toggle();
                            self.save_config();
                        }

                        let has_proxy = !self.config.proxy_url.trim().is_empty();
                        if pill_button(
                            ui,
                            if has_proxy { "代理●" } else { "代理" },
                            self.show_proxy_panel,
                            palette,
                        )
                        .on_hover_text("配置 HTTP 代理")
                        .clicked()
                        {
                            self.show_proxy_panel = !self.show_proxy_panel;
                        }

                        let api_label = match self.trade_status {
                            TradeConnectionStatus::Synced => "API●",
                            TradeConnectionStatus::Connecting => "API…",
                            _ => "API",
                        };
                        if pill_button(ui, api_label, self.api_modal.open, palette)
                            .on_hover_text("配置 Binance 合约实盘 API 密钥与风控")
                            .clicked()
                        {
                            self.api_modal.open = !self.api_modal.open;
                        }

                        let trade_label =
                            if let Some(u) = self.balances.iter().find(|b| b.asset == "USDT") {
                                format!("交易 ({:.0}U)", u.available_balance)
                            } else {
                                "交易".to_string()
                            };
                        if pill_button(ui, &trade_label, self.show_trade_panels, palette)
                            .on_hover_text("展开 / 收起下单面板与持仓挂单列表")
                            .clicked()
                        {
                            self.show_trade_panels = !self.show_trade_panels;
                        }
                    });
                });
            });
    }

    fn render_proxy_bar(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if !self.show_proxy_panel {
            return;
        }
        let proxy_frame = Frame::none()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(12.0, 6.0));
        egui::TopBottomPanel::top("proxy_bar")
            .frame(proxy_frame)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() - 12.0, rect.bottom() + 6.0),
                        Pos2::new(rect.right() + 12.0, rect.bottom() + 6.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("HTTP 代理 (留空直连):")
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.proxy_input)
                            .desired_width(240.0)
                            .hint_text("http://127.0.0.1:7897"),
                    );
                    if pill_button(ui, "应用并重连", true, palette).clicked() {
                        self.config.proxy_url = self.proxy_input.trim().to_string();
                        self.show_proxy_panel = false;
                        self.switch_feed(ctx);
                        if let Some((k, s)) = load_credentials() {
                            self.trading
                                .connect(k, s, self.config.proxy_url.clone(), ctx.clone());
                        }
                    }
                    if pill_button(ui, "清空", false, palette).clicked() {
                        self.proxy_input.clear();
                        self.config.proxy_url.clear();
                        self.switch_feed(ctx);
                    }
                });
            });
    }

    fn render_tool_rail(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        let rail_frame = Frame::none()
            .fill(palette.panel_bg)
            .inner_margin(Margin::symmetric(7.0, 8.0));
        egui::SidePanel::left("tool_bar")
            .frame(rail_frame)
            .resizable(false)
            .exact_width(50.0)
            .show_separator_line(false)
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.right() + 7.0, rect.top() - 8.0),
                        Pos2::new(rect.right() + 7.0, rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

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
                        }
                    }

                    ui.add_space(4.0);
                    let (div_rect, _) =
                        ui.allocate_exact_size(egui::Vec2::new(26.0, 1.0), egui::Sense::hover());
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
                        false,
                        self.drawings.can_undo(),
                        if cfg!(target_os = "macos") {
                            "撤销 (Cmd+Z)"
                        } else {
                            "撤销 (Ctrl+Z)"
                        },
                        palette,
                        draw_undo_icon,
                    )
                    .clicked()
                        && self.drawings.undo()
                    {
                        self.drawings.save(&self.drawings_path);
                    }
                    if rail_icon_button(
                        ui,
                        false,
                        self.drawings.can_redo(),
                        if cfg!(target_os = "macos") {
                            "重做 (Cmd+Shift+Z)"
                        } else {
                            "重做 (Ctrl+Y)"
                        },
                        palette,
                        draw_redo_icon,
                    )
                    .clicked()
                        && self.drawings.redo()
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
                        && self.drawings.clear_symbol(&self.config.symbol)
                    {
                        self.chart_state.selected_id = None;
                        self.chart_state.edit_popup_id = None;
                        self.drawings.save(&self.drawings_path);
                    }

                    ui.add_space(8.0);
                    ui.label(RichText::new("风险U").size(10.0).color(palette.text_muted));
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.default_risk_usdt)
                                .speed(5.0)
                                .range(1.0..=1_000_000.0),
                        )
                        .on_hover_text("新建多空盈亏比仓位盒时的默认单笔风险 (USDT)")
                        .changed()
                    {
                        self.save_config();
                    }
                });
            });
    }

    fn render_trade_panels(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        if !self.show_trade_panels {
            return;
        }
        let last_price = self.candles.last().map(|c| c.close);
        if let Some(act) = render_order_ticket(
            ctx,
            &self.config.symbol,
            last_price,
            &self.balances,
            self.hedge_mode,
            &self.trade_status,
            &mut self.ticket,
            palette,
        ) {
            match act {
                TicketAction::Submit(req, ref_price) => {
                    self.dispatch_or_confirm(PendingTradeConfirm::Place { req, ref_price }, ctx);
                }
                TicketAction::SetLeverage(lev) => {
                    self.trading
                        .set_leverage(self.config.symbol.clone(), lev, ctx.clone());
                }
                TicketAction::OpenApiModal => self.api_modal.open = true,
            }
        }

        if let Some(dact) = render_positions_orders_drawer(
            ctx,
            &self.positions,
            &self.open_orders,
            &mut self.ticket.drawer_tab,
            palette,
        ) {
            match dact {
                DrawerAction::JumpSymbol(sym) => {
                    if sym != self.config.symbol {
                        self.config.symbol = sym.clone();
                        self.symbol_input = sym;
                        self.switch_feed(ctx);
                    }
                }
                DrawerAction::ClosePosition(pos) => {
                    self.dispatch_or_confirm(PendingTradeConfirm::Close(pos), ctx);
                }
                DrawerAction::CancelOrder(ord) => {
                    self.dispatch_or_confirm(PendingTradeConfirm::Cancel(ord), ctx);
                }
            }
        }
    }

    fn render_toast(&self, ui: &egui::Ui, palette: &ThemePalette) {
        let Some((ok, msg, _)) = &self.toast else {
            return;
        };
        let rect = ui.max_rect();
        let bg = if *ok { palette.bull } else { palette.bear };
        let galley = ui.painter().layout_no_wrap(
            msg.clone(),
            egui::FontId::proportional(12.0),
            Color32::WHITE,
        );
        let toast_rect = egui::Rect::from_min_size(
            Pos2::new(rect.left() + 14.0, rect.bottom() - 62.0),
            galley.size() + egui::Vec2::new(20.0, 12.0),
        );
        ui.painter()
            .rect_filled(toast_rect, Rounding::same(6.0), bg);
        ui.painter().galley(
            toast_rect.min + egui::Vec2::new(10.0, 6.0),
            galley,
            Color32::WHITE,
        );
    }

    fn handle_api_modal(&mut self, ctx: &egui::Context, palette: &ThemePalette) {
        let (api_act, cfg_dirty) = render_api_modal(
            ctx,
            &mut self.api_modal,
            &mut self.config,
            &self.trade_status,
            palette,
        );
        if cfg_dirty {
            self.save_config();
        }
        if let Some(act) = api_act {
            match act {
                ApiModalAction::SaveAndConnect {
                    api_key,
                    api_secret,
                } => match save_credentials(&api_key, &api_secret) {
                    Ok(()) => {
                        self.api_modal.status_msg.clear();
                        self.api_modal.open = false;
                        self.trading.connect(
                            api_key,
                            api_secret,
                            self.config.proxy_url.clone(),
                            ctx.clone(),
                        );
                        self.set_toast(
                            true,
                            if cfg!(target_os = "macos") {
                                "密钥已存入 macOS 钥匙串，正在同步账户...".into()
                            } else {
                                "密钥已存入 Windows 凭据管理器，正在同步账户...".into()
                            },
                        );
                    }
                    Err(e) => self.api_modal.status_msg = e,
                },
                ApiModalAction::Disconnect | ApiModalAction::ClearSaved => {
                    let clearing = matches!(act, ApiModalAction::ClearSaved);
                    if clearing {
                        let _ = delete_credentials();
                        self.api_modal.api_key_input.clear();
                        self.api_modal.api_secret_input.clear();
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
}

impl eframe::App for MyRustTvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_theme != Some(self.config.theme) {
            apply_egui_theme(ctx, self.config.theme);
            self.applied_theme = Some(self.config.theme);
        }
        if !self.initialized {
            self.initialized = true;
            self.switch_feed(ctx);
            if let Some((k, s)) = load_credentials() {
                self.api_modal.api_key_input = k.clone();
                self.trading
                    .connect(k, s, self.config.proxy_url.clone(), ctx.clone());
            }
        }
        self.poll_market_events();
        self.poll_trade_events();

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
        self.render_proxy_bar(ctx, &palette);
        self.render_tool_rail(ctx, &palette);
        self.render_trade_panels(ctx, &palette);

        egui::CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                if self.need_reset_view && !self.candles.is_empty() {
                    let mut tf =
                        ChartTransform::new(ui.available_rect_before_wrap(), self.viewport);
                    tf.reset_view(&self.candles, self.config.timeframe.interval_ms());
                    self.viewport = tf.viewport;
                    self.need_reset_view = false;
                }

                let out = render_chart(
                    ui,
                    &self.config.symbol,
                    self.config.timeframe,
                    &self.candles,
                    &mut self.viewport,
                    &mut self.active_tool,
                    &mut self.config.magnet_enabled,
                    self.config.default_risk_usdt,
                    self.config.candle_style,
                    &palette,
                    &self.status,
                    &self.positions,
                    &self.open_orders,
                    &mut self.drawings,
                    &mut self.chart_state,
                );

                if out.drawings_dirty {
                    self.drawings.save(&self.drawings_path);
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
                            entry_price,
                            stop_price,
                            target_price,
                            qty,
                        } => {
                            self.ticket.prefill_from_box(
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

        self.handle_api_modal(ctx, &palette);

        if let Some(confirmed) = render_confirm_modal(ctx, &mut self.pending_confirm, &palette) {
            self.execute_confirmed(confirmed, ctx);
        }
    }
}
