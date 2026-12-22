use crate::model::{format_price, AppConfig};
use crate::theme::{pill_button, ThemePalette};
use crate::trading::{
    AccountBalance, OpenOrder, OrderSide, OrderType, PlaceOrderRequest, PositionInfo,
    TradeConnectionStatus,
};
use egui::{Color32, Frame, Margin, Pos2, RichText, Rounding, Stroke, Vec2};

#[derive(Debug, Clone)]
pub enum PendingTradeConfirm {
    Place {
        req: PlaceOrderRequest,
        ref_price: f64,
    },
    Cancel(OpenOrder),
    Modify {
        order: OpenOrder,
        new_price: f64,
    },
    Close(PositionInfo),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerTab {
    #[default]
    Positions,
    Orders,
}

pub struct OrderTicketState {
    pub order_type: OrderType,
    pub price_text: String,
    pub qty_text: String,
    pub sl_text: String,
    pub tp_text: String,
    pub reduce_only: bool,
    pub drawer_tab: DrawerTab,
}

impl Default for OrderTicketState {
    fn default() -> Self {
        Self {
            order_type: OrderType::Limit,
            price_text: String::new(),
            qty_text: "0.01".to_string(),
            sl_text: String::new(),
            tp_text: String::new(),
            reduce_only: false,
            drawer_tab: DrawerTab::Positions,
        }
    }
}

impl OrderTicketState {
    pub fn prefill_from_box(&mut self, entry: f64, stop: f64, target: f64, qty: f64) {
        self.order_type = OrderType::Limit;
        self.price_text = format_price(entry);
        self.qty_text = format!("{qty:.4}");
        self.sl_text = format_price(stop);
        self.tp_text = format_price(target);
        self.reduce_only = false;
    }
}

#[derive(Default)]
pub struct ApiModalState {
    pub open: bool,
    pub api_key_input: String,
    pub api_secret_input: String,
    pub status_msg: String,
}

pub enum ApiModalAction {
    SaveAndConnect { api_key: String, api_secret: String },
    Disconnect,
    ClearSaved,
}

pub enum TicketAction {
    Submit(PlaceOrderRequest, f64),
    SetLeverage(u32),
    OpenApiModal,
}

pub enum DrawerAction {
    JumpSymbol(String),
    ClosePosition(PositionInfo),
    CancelOrder(OpenOrder),
}

fn parse_pos_f64(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|&v| v > 0.0)
}

fn labeled_mono_input(
    ui: &mut egui::Ui,
    label: &str,
    text: &mut String,
    hint: &str,
    font_size: f32,
    palette: &ThemePalette,
) {
    ui.label(
        RichText::new(label)
            .size(11.5)
            .color(palette.text_secondary),
    );
    ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(ui.available_width())
            .font(egui::FontId::monospace(font_size))
            .hint_text(hint),
    );
}

fn balance_row(
    ui: &mut egui::Ui,
    label: &str,
    val: String,
    color: Color32,
    palette: &ThemePalette,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.0).color(palette.text_muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(val).monospace().size(11.5).color(color));
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub fn render_order_ticket(
    ctx: &egui::Context,
    symbol: &str,
    last_price: Option<f64>,
    balances: &[AccountBalance],
    hedge_mode: bool,
    trade_status: &TradeConnectionStatus,
    ticket: &mut OrderTicketState,
    palette: &ThemePalette,
) -> Option<TicketAction> {
    let mut action = None;
    let frame = Frame::none()
        .fill(palette.panel_bg)
        .inner_margin(Margin::symmetric(12.0, 10.0));

    egui::SidePanel::right("order_ticket")
        .frame(frame)
        .resizable(false)
        .exact_width(248.0)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left() - 12.0, rect.top() - 10.0),
                    Pos2::new(rect.left() - 12.0, rect.bottom() + 10.0),
                ],
                Stroke::new(1.0_f32, palette.border),
            );

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{symbol} 交易"))
                        .size(13.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mode_txt = if hedge_mode { "双向" } else { "单向" };
                    ui.label(RichText::new(mode_txt).size(11.0).color(palette.text_muted));
                });
            });

            if *trade_status != TradeConnectionStatus::Synced {
                ui.add_space(6.0);
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 28.0),
                        egui::Button::new("配置 Binance API 密钥")
                            .fill(palette.active_fill)
                            .stroke(Stroke::new(1.0_f32, palette.active_text))
                            .rounding(Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    action = Some(TicketAction::OpenApiModal);
                }
            }

            if let Some(usdt) = balances.iter().find(|b| b.asset == "USDT") {
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(palette.surface_bg)
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(8.0, 6.0))
                    .show(ui, |ui| {
                        balance_row(
                            ui,
                            "可用",
                            format!("{:.2} USDT", usdt.available_balance),
                            palette.text_primary,
                            palette,
                        );
                        let pnl_c = if usdt.unrealized_pnl >= 0.0 {
                            palette.bull
                        } else {
                            palette.bear
                        };
                        balance_row(
                            ui,
                            "浮盈",
                            format!("{:+.2} USDT", usdt.unrealized_pnl),
                            pnl_c,
                            palette,
                        );
                    });
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("杠杆")
                        .size(11.5)
                        .color(palette.text_secondary),
                );
                for (lev, label) in [(5u32, "5x"), (10, "10x"), (20, "20x"), (50, "50x")] {
                    if pill_button(ui, label, false, palette).clicked() {
                        action = Some(TicketAction::SetLeverage(lev));
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if pill_button(ui, "限价单", ticket.order_type == OrderType::Limit, palette)
                    .clicked()
                {
                    ticket.order_type = OrderType::Limit;
                }
                if pill_button(
                    ui,
                    "市价单",
                    ticket.order_type == OrderType::Market,
                    palette,
                )
                .clicked()
                {
                    ticket.order_type = OrderType::Market;
                }
            });

            ui.add_space(8.0);
            if ticket.order_type == OrderType::Limit {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("委托价格")
                            .size(11.5)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(lp) = last_price {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("填现价")
                                            .size(10.5)
                                            .color(palette.active_text),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                ticket.price_text = format_price(lp);
                            }
                        }
                    });
                });
                ui.add(
                    egui::TextEdit::singleline(&mut ticket.price_text)
                        .desired_width(ui.available_width())
                        .font(egui::FontId::monospace(12.5))
                        .hint_text("输入限价价格"),
                );
                ui.add_space(6.0);
            }

            labeled_mono_input(
                ui,
                "下单数量 (币)",
                &mut ticket.qty_text,
                "例如 0.01",
                12.5,
                palette,
            );

            let parsed_qty = parse_pos_f64(&ticket.qty_text);
            let parsed_price = if ticket.order_type == OrderType::Limit {
                parse_pos_f64(&ticket.price_text)
            } else {
                last_price
            };
            if let (Some(q), Some(p)) = (parsed_qty, parsed_price) {
                ui.label(
                    RichText::new(format!("预计名义价值: {:.2} USDT", q * p))
                        .size(11.0)
                        .color(palette.text_muted),
                );
            }

            ui.add_space(6.0);
            labeled_mono_input(
                ui,
                "止盈价 TP (可选)",
                &mut ticket.tp_text,
                "留空不挂止盈",
                12.0,
                palette,
            );
            ui.add_space(4.0);
            labeled_mono_input(
                ui,
                "止损价 SL (可选)",
                &mut ticket.sl_text,
                "留空不挂止损",
                12.0,
                palette,
            );

            if !hedge_mode {
                ui.add_space(6.0);
                ui.checkbox(&mut ticket.reduce_only, "只减仓 (Reduce Only)");
            }

            ui.add_space(12.0);
            let can_submit = parsed_qty.is_some()
                && (ticket.order_type == OrderType::Market || parsed_price.is_some());
            let btn_w = (ui.available_width() - 6.0) * 0.5;
            ui.horizontal(|ui| {
                let buy_btn = ui.add_enabled(
                    can_submit,
                    egui::Button::new(RichText::new("买入 / 做多").color(Color32::WHITE).strong())
                        .fill(palette.bull)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(btn_w, 34.0)),
                );
                let sell_btn = ui.add_enabled(
                    can_submit,
                    egui::Button::new(RichText::new("卖出 / 做空").color(Color32::WHITE).strong())
                        .fill(palette.bear)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(btn_w, 34.0)),
                );
                let chosen = if buy_btn.clicked() {
                    Some(OrderSide::Buy)
                } else if sell_btn.clicked() {
                    Some(OrderSide::Sell)
                } else {
                    None
                };
                if let (Some(side), Some(qty)) = (chosen, parsed_qty) {
                    let req = PlaceOrderRequest {
                        symbol: symbol.to_uppercase(),
                        side,
                        order_type: ticket.order_type,
                        qty,
                        price: (ticket.order_type == OrderType::Limit)
                            .then_some(parsed_price)
                            .flatten(),
                        stop_loss: parse_pos_f64(&ticket.sl_text),
                        take_profit: parse_pos_f64(&ticket.tp_text),
                        reduce_only: !hedge_mode && ticket.reduce_only,
                        position_side_override: None,
                    };
                    let ref_p = parsed_price.or(last_price).unwrap_or(0.0);
                    action = Some(TicketAction::Submit(req, ref_p));
                }
            });
        });

    action
}

pub fn render_positions_orders_drawer(
    ctx: &egui::Context,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    tab: &mut DrawerTab,
    palette: &ThemePalette,
) -> Option<DrawerAction> {
    let mut action = None;
    let frame = Frame::none()
        .fill(palette.panel_bg)
        .inner_margin(Margin::symmetric(12.0, 6.0));

    egui::TopBottomPanel::bottom("positions_drawer")
        .frame(frame)
        .exact_height(152.0)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left() - 12.0, rect.top() - 6.0),
                    Pos2::new(rect.right() + 12.0, rect.top() - 6.0),
                ],
                Stroke::new(1.0_f32, palette.border),
            );

            ui.horizontal(|ui| {
                if pill_button(
                    ui,
                    &format!("当前持仓 ({})", positions.len()),
                    *tab == DrawerTab::Positions,
                    palette,
                )
                .clicked()
                {
                    *tab = DrawerTab::Positions;
                }
                if pill_button(
                    ui,
                    &format!("当前挂单 ({})", open_orders.len()),
                    *tab == DrawerTab::Orders,
                    palette,
                )
                .clicked()
                {
                    *tab = DrawerTab::Orders;
                }
            });
            ui.add_space(4.0);

            egui::ScrollArea::vertical().show(ui, |ui| match *tab {
                DrawerTab::Positions => {
                    if positions.is_empty() {
                        ui.label(
                            RichText::new("暂无持仓")
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    } else {
                        egui::Grid::new("pos_grid")
                            .striped(true)
                            .spacing([18.0, 4.0])
                            .show(ui, |ui| {
                                for h in [
                                    "合约",
                                    "方向",
                                    "数量",
                                    "开仓均价",
                                    "标记价",
                                    "强平价",
                                    "未实现盈亏",
                                    "操作",
                                ] {
                                    ui.label(RichText::new(h).size(11.0).color(palette.text_muted));
                                }
                                ui.end_row();
                                for p in positions {
                                    if ui
                                        .link(
                                            RichText::new(&p.symbol)
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .clicked()
                                    {
                                        action = Some(DrawerAction::JumpSymbol(p.symbol.clone()));
                                    }
                                    let (side_s, sc) = if p.position_amt > 0.0 {
                                        (format!("多 {}x", p.leverage), palette.bull)
                                    } else {
                                        (format!("空 {}x", p.leverage), palette.bear)
                                    };
                                    ui.label(RichText::new(side_s).color(sc));
                                    ui.label(
                                        RichText::new(format!("{:.4}", p.position_amt.abs()))
                                            .monospace(),
                                    );
                                    ui.label(
                                        RichText::new(format_price(p.entry_price)).monospace(),
                                    );
                                    ui.label(RichText::new(format_price(p.mark_price)).monospace());
                                    ui.label(
                                        RichText::new(if p.liquidation_price > 0.0 {
                                            format_price(p.liquidation_price)
                                        } else {
                                            "-".to_string()
                                        })
                                        .monospace()
                                        .color(Color32::from_rgb(245, 158, 11)),
                                    );
                                    let pc = if p.unrealized_pnl >= 0.0 {
                                        palette.bull
                                    } else {
                                        palette.bear
                                    };
                                    ui.label(
                                        RichText::new(format!("{:+.2} U", p.unrealized_pnl))
                                            .monospace()
                                            .color(pc),
                                    );
                                    if ui.small_button("市价平仓").clicked() {
                                        action = Some(DrawerAction::ClosePosition(p.clone()));
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                }
                DrawerTab::Orders => {
                    if open_orders.is_empty() {
                        ui.label(
                            RichText::new("暂无挂单")
                                .size(12.0)
                                .color(palette.text_muted),
                        );
                    } else {
                        egui::Grid::new("ord_grid")
                            .striped(true)
                            .spacing([18.0, 4.0])
                            .show(ui, |ui| {
                                for h in ["合约", "类型", "方向", "委托/触发价", "数量", "操作"]
                                {
                                    ui.label(RichText::new(h).size(11.0).color(palette.text_muted));
                                }
                                ui.end_row();
                                for o in open_orders {
                                    if ui
                                        .link(
                                            RichText::new(&o.symbol)
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .clicked()
                                    {
                                        action = Some(DrawerAction::JumpSymbol(o.symbol.clone()));
                                    }
                                    ui.label(o.type_cn());
                                    let (s_txt, sc) = if o.side == "BUY" {
                                        ("买入", palette.bull)
                                    } else {
                                        ("卖出", palette.bear)
                                    };
                                    ui.label(RichText::new(s_txt).color(sc));
                                    ui.label(
                                        RichText::new(format_price(o.display_price())).monospace(),
                                    );
                                    ui.label(
                                        RichText::new(format!("{:.4}", o.orig_qty)).monospace(),
                                    );
                                    if ui.small_button("撤单").clicked() {
                                        action = Some(DrawerAction::CancelOrder(o.clone()));
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                }
            });
        });

    action
}

pub fn render_api_modal(
    ctx: &egui::Context,
    modal: &mut ApiModalState,
    config: &mut AppConfig,
    trade_status: &TradeConnectionStatus,
    palette: &ThemePalette,
) -> (Option<ApiModalAction>, bool) {
    if !modal.open {
        return (None, false);
    }
    let mut action = None;
    let mut config_dirty = false;
    let mut open = modal.open;

    egui::Window::new("Binance 合约 API 设置")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(400.0, 280.0))
        .show(ctx, |ui| {
            ui.label(
                RichText::new(if cfg!(target_os = "macos") {
                    "安全提示：密钥仅加密保存于 macOS 钥匙串，绝不写入明文 JSON。请在币安后台仅勾选「读取 / 合约交易」，严禁开启提现权限。"
                } else {
                    "安全提示：密钥仅加密保存于 Windows 凭据管理器，绝不写入明文 JSON。请在币安后台仅勾选「读取 / 合约交易」，严禁开启提现权限。"
                })
                .size(11.5)
                .color(palette.text_secondary),
            );
            ui.add_space(8.0);

            ui.label("API Key");
            ui.add(
                egui::TextEdit::singleline(&mut modal.api_key_input)
                    .desired_width(ui.available_width())
                    .hint_text("粘贴 Binance API Key"),
            );
            ui.add_space(4.0);

            ui.label("API Secret");
            ui.add(
                egui::TextEdit::singleline(&mut modal.api_secret_input)
                    .password(true)
                    .desired_width(ui.available_width())
                    .hint_text("粘贴 Binance API Secret"),
            );

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("单笔最大名义价值 (USDT):");
                if ui
                    .add(
                        egui::DragValue::new(&mut config.max_order_notional_usdt)
                            .speed(100.0)
                            .range(10.0..=10_000_000.0),
                    )
                    .changed()
                {
                    config_dirty = true;
                }
            });
            if ui
                .checkbox(&mut config.confirm_orders, "下单 / 改单 / 平仓前弹窗二次确认")
                .changed()
            {
                config_dirty = true;
            }

            if !modal.status_msg.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&modal.status_msg).size(11.5).color(palette.bear));
            } else if let TradeConnectionStatus::Error(err) = trade_status {
                ui.add_space(4.0);
                ui.label(RichText::new(err).size(11.5).color(palette.bear));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pill_button(ui, "保存并连接", true, palette).clicked() {
                    action = Some(ApiModalAction::SaveAndConnect {
                        api_key: modal.api_key_input.clone(),
                        api_secret: modal.api_secret_input.clone(),
                    });
                }
                if pill_button(ui, "断开连接", false, palette).clicked() {
                    action = Some(ApiModalAction::Disconnect);
                }
                if pill_button(ui, "清除本地密钥", false, palette).clicked() {
                    action = Some(ApiModalAction::ClearSaved);
                }
            });
        });

    modal.open = open;
    (action, config_dirty)
}

pub fn render_confirm_modal(
    ctx: &egui::Context,
    pending: &mut Option<PendingTradeConfirm>,
    palette: &ThemePalette,
) -> Option<PendingTradeConfirm> {
    let item = pending.clone()?;
    let mut confirmed = None;
    let mut cancel = false;

    egui::Window::new("确认实盘交易操作")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            match &item {
                PendingTradeConfirm::Place { req, ref_price } => {
                    ui.label(format!("合约: {}", req.symbol));
                    ui.label(format!(
                        "方向: {} ({})",
                        req.side.cn(),
                        req.order_type.as_str()
                    ));
                    ui.label(format!("数量: {:.6}", req.qty));
                    if let Some(p) = req.price {
                        ui.label(format!("委托价: {}", format_price(p)));
                    } else {
                        ui.label(format!("参考市价: {}", format_price(*ref_price)));
                    }
                    ui.label(format!("预计名义价值: {:.2} USDT", req.qty * ref_price));
                    if let Some(tp) = req.take_profit {
                        ui.label(format!("附带止盈 TP: {}", format_price(tp)));
                    }
                    if let Some(sl) = req.stop_loss {
                        ui.label(format!("附带止损 SL: {}", format_price(sl)));
                    }
                }
                PendingTradeConfirm::Cancel(o) => {
                    ui.label(format!(
                        "确认撤销 {} {} 挂单 #{} ({:.4} @ {})？",
                        o.symbol,
                        o.type_cn(),
                        o.order_id,
                        o.orig_qty,
                        format_price(o.display_price())
                    ));
                }
                PendingTradeConfirm::Modify { order, new_price } => {
                    ui.label(format!(
                        "确认将 {} {} #{} 价格修改为 {}？",
                        order.symbol,
                        order.type_cn(),
                        order.order_id,
                        format_price(*new_price)
                    ));
                }
                PendingTradeConfirm::Close(pos) => {
                    let side = if pos.position_amt > 0.0 {
                        "多单"
                    } else {
                        "空单"
                    };
                    ui.label(format!(
                        "确认市价平仓 {} {} ({:.4})？当前浮盈 {:+.2} USDT",
                        pos.symbol,
                        side,
                        pos.position_amt.abs(),
                        pos.unrealized_pnl
                    ));
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("确认执行").color(Color32::WHITE).strong())
                            .fill(palette.active_text)
                            .rounding(Rounding::same(6.0)),
                    )
                    .clicked()
                {
                    confirmed = Some(item);
                }
                if pill_button(ui, "取消", false, palette).clicked() {
                    cancel = true;
                }
            });
        });

    if confirmed.is_some() || cancel {
        *pending = None;
    }
    confirmed
}
