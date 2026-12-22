use crate::binance::BinanceFeed;
use crate::chart_widget::{render_chart, ChartInteractionState};
use crate::drawing::{DrawingStore, ToolKind};
use crate::model::{
    app_data_dir, load_json, merge_older_candles, save_json, upsert_candle, AppConfig, Candle,
    ConnectionStatus, MarketEvent, Timeframe,
};
use crate::transform::Viewport;
use egui::{Color32, RichText};
use std::path::PathBuf;

const PRESET_SYMBOLS: [&str; 6] = [
    "BTCUSDT", "ETHUSDT", "SOLUSDT", "BNBUSDT", "DOGEUSDT", "XRPUSDT",
];

pub struct MyRustTvApp {
    config: AppConfig,
    config_path: PathBuf,
    drawings_path: PathBuf,
    symbol_input: String,
    proxy_input: String,
    show_proxy_panel: bool,
    candles: Vec<Candle>,
    viewport: Viewport,
    active_tool: ToolKind,
    drawings: DrawingStore,
    chart_state: ChartInteractionState,
    feed: BinanceFeed,
    status: ConnectionStatus,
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
        let mut viewport = Viewport::default();
        viewport.log_scale = config.log_scale;

        Self {
            config,
            config_path,
            drawings_path,
            symbol_input,
            proxy_input,
            show_proxy_panel: false,
            candles: Vec::new(),
            viewport,
            active_tool: ToolKind::Cursor,
            drawings,
            chart_state: ChartInteractionState::default(),
            feed: BinanceFeed::new(),
            status: ConnectionStatus::Disconnected,
            initialized: false,
            need_reset_view: true,
        }
    }

    fn save_config(&self) {
        let _ = save_json(&self.config_path, &self.config);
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

    fn poll_market_events(&mut self) {
        let active_id = self.feed.current_request_id();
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
                    if self.viewport.auto_fit_y && !self.candles.is_empty() {
                        let mut tf = crate::transform::ChartTransform::new(
                            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 600.0)),
                            self.viewport,
                        );
                        tf.fit_y_to_candles(&self.candles);
                        self.viewport = tf.viewport;
                    }
                }
                MarketEvent::Status { request_id, status } if request_id == active_id => {
                    self.status = status;
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for MyRustTvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.initialized {
            self.initialized = true;
            self.switch_feed(ctx);
        }
        self.poll_market_events();

        // Top toolbar
        egui::TopBottomPanel::top("top_bar")
            .exact_height(38.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.symbol_input)
                            .desired_width(88.0)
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
                        if ui.selectable_label(selected, sym.trim_end_matches("USDT")).clicked()
                            && !selected
                        {
                            self.config.symbol = sym.to_string();
                            self.symbol_input = sym.to_string();
                            self.switch_feed(ctx);
                        }
                    }

                    ui.separator();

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
                        if ui.selectable_label(selected, tf.as_str()).clicked() && !selected {
                            self.config.timeframe = tf;
                            self.switch_feed(ctx);
                        }
                    }

                    ui.separator();

                    if ui
                        .selectable_label(self.viewport.auto_fit_y, "Auto")
                        .clicked()
                    {
                        self.viewport.auto_fit_y = !self.viewport.auto_fit_y;
                        if self.viewport.auto_fit_y {
                            self.need_reset_view = true;
                        }
                    }
                    if ui.selectable_label(self.viewport.log_scale, "Log").clicked() {
                        self.viewport.log_scale = !self.viewport.log_scale;
                        self.config.log_scale = self.viewport.log_scale;
                        self.save_config();
                    }
                    if ui
                        .selectable_label(self.config.magnet_enabled, "磁吸")
                        .on_hover_text("OHLC 磁吸 (快捷键 M，按住 Ctrl 临时反转)")
                        .clicked()
                    {
                        self.config.magnet_enabled = !self.config.magnet_enabled;
                        self.save_config();
                    }
                    if ui.button("重置").on_hover_text("重置视图 (R)").clicked() {
                        self.need_reset_view = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (dot, color, tip) = match &self.status {
                            ConnectionStatus::Live => (
                                "● 实时",
                                Color32::from_rgb(38, 166, 154),
                                "Binance 合约 WebSocket 已连接".to_string(),
                            ),
                            ConnectionStatus::Connecting => (
                                "◌ 连接中",
                                Color32::from_rgb(255, 193, 7),
                                "正在连接 Binance 合约行情...".to_string(),
                            ),
                            ConnectionStatus::Error(err) => (
                                "✕ 连接失败",
                                Color32::from_rgb(239, 83, 80),
                                err.clone(),
                            ),
                            ConnectionStatus::Disconnected => (
                                "○ 未连接",
                                Color32::GRAY,
                                "未连接".to_string(),
                            ),
                        };
                        ui.label(RichText::new(dot).color(color))
                            .on_hover_text(tip);

                        if ui.button("重连").clicked() {
                            self.switch_feed(ctx);
                        }
                        if ui
                            .selectable_label(self.show_proxy_panel, "代理")
                            .clicked()
                        {
                            self.show_proxy_panel = !self.show_proxy_panel;
                        }
                    });
                });
            });

        if self.show_proxy_panel {
            egui::TopBottomPanel::top("proxy_bar").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("HTTP 代理 (留空直连):");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.proxy_input)
                            .desired_width(240.0)
                            .hint_text("http://127.0.0.1:7897"),
                    );
                    if ui.button("应用并重连").clicked() {
                        self.config.proxy_url = self.proxy_input.trim().to_string();
                        self.show_proxy_panel = false;
                        self.switch_feed(ctx);
                    }
                    if ui.button("清空").clicked() {
                        self.proxy_input.clear();
                        self.config.proxy_url.clear();
                        self.switch_feed(ctx);
                    }
                });
            });
        }

        // Left drawing toolbar
        egui::SidePanel::left("tool_bar")
            .resizable(false)
            .exact_width(72.0)
            .show(ctx, |ui| {
                ui.vertical_centered_justified(|ui| {
                    ui.add_space(6.0);
                    let tools = [
                        (ToolKind::Cursor, "指针 (1)"),
                        (ToolKind::HorizontalLine, "水平线 (2)"),
                        (ToolKind::TrendLine, "趋势线 (3)"),
                        (ToolKind::Rectangle, "矩形 (4)"),
                        (ToolKind::LongPosition, "做多 (5)"),
                        (ToolKind::ShortPosition, "做空 (6)"),
                        (ToolKind::Measure, "测距"),
                    ];
                    for (tool, label) in tools {
                        if ui.selectable_label(self.active_tool == tool, label).clicked() {
                            self.active_tool = tool;
                        }
                    }

                    ui.separator();
                    ui.label(RichText::new("风险(U)").size(11.0));
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.config.default_risk_usdt)
                                .speed(5.0)
                                .range(1.0..=1_000_000.0),
                        )
                        .changed()
                    {
                        self.save_config();
                    }

                    ui.separator();
                    if ui
                        .add_enabled(self.drawings.can_undo(), egui::Button::new("撤销"))
                        .on_hover_text("Ctrl+Z")
                        .clicked()
                        && self.drawings.undo()
                    {
                        self.drawings.save(&self.drawings_path);
                    }
                    if ui
                        .add_enabled(self.drawings.can_redo(), egui::Button::new("重做"))
                        .on_hover_text("Ctrl+Y")
                        .clicked()
                        && self.drawings.redo()
                    {
                        self.drawings.save(&self.drawings_path);
                    }
                    if ui.button("清空画线").clicked()
                        && self.drawings.clear_symbol(&self.config.symbol)
                    {
                        self.chart_state.selected_id = None;
                        self.chart_state.edit_popup_id = None;
                        self.drawings.save(&self.drawings_path);
                    }
                });
            });

        // Main chart area
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                if self.need_reset_view && !self.candles.is_empty() {
                    let mut tf = crate::transform::ChartTransform::new(
                        ui.available_rect_before_wrap(),
                        self.viewport,
                    );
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
            });
    }
}
