use crate::model::{format_price, AppConfig};
use crate::theme::{
    accent_button, ghost_button, tv_inline_number_field, tv_pasteable_input_field, underline_tab,
    ThemePalette,
};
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
    pub hedge_close: bool,
    pub box_hint_side: Option<bool>,
    pub selected_leverage: Option<u32>,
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
            hedge_close: false,
            box_hint_side: None,
            selected_leverage: None,
            drawer_tab: DrawerTab::Positions,
        }
    }
}

impl OrderTicketState {
    pub fn prefill_from_box(
        &mut self,
        is_long: bool,
        entry: f64,
        stop: f64,
        target: f64,
        qty: f64,
    ) {
        self.order_type = OrderType::Limit;
        self.price_text = format_price(entry);
        self.qty_text = format!("{qty:.4}");
        self.sl_text = format_price(stop);
        self.tp_text = format_price(target);
        self.reduce_only = false;
        self.hedge_close = false;
        self.box_hint_side = Some(is_long);
    }

    pub fn clear_for_symbol_switch(&mut self) {
        self.price_text.clear();
        self.sl_text.clear();
        self.tp_text.clear();
        self.box_hint_side = None;
        self.selected_leverage = None;
    }
}

#[derive(Default)]
pub struct ApiModalState {
    pub api_key_input: String,
    pub api_secret_input: String,
    pub has_saved_secret: bool,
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

fn balance_row(
    ui: &mut egui::Ui,
    label: &str,
    val: String,
    color: Color32,
    palette: &ThemePalette,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .size(11.0)
                .color(palette.text_secondary),
        );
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
    positions: &[PositionInfo],
    hedge_mode: bool,
    trade_status: &TradeConnectionStatus,
    ticket: &mut OrderTicketState,
    palette: &ThemePalette,
) -> Option<TicketAction> {
    let mut action = None;
    let frame = Frame::none()
        .fill(palette.panel_bg)
        .inner_margin(Margin::symmetric(12.0, 10.0));

    let ticket_w = if cfg!(target_os = "android") {
        236.0_f32.min((ctx.screen_rect().width() * 0.36).max(204.0))
    } else {
        256.0
    };

    egui::SidePanel::right("order_ticket")
        .frame(frame)
        .resizable(false)
        .exact_width(ticket_w)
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

            egui::ScrollArea::vertical()
                .id_salt("order_ticket_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(symbol)
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.label(RichText::new("永续").size(10.5).color(palette.text_muted));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mode_txt = if hedge_mode {
                                "双向持仓"
                            } else {
                                "单向持仓"
                            };
                            ui.label(RichText::new(mode_txt).size(10.5).color(palette.text_muted));
                        });
                    });

                    if *trade_status != TradeConnectionStatus::Synced {
                        ui.add_space(8.0);
                        Frame::none()
                            .fill(palette.surface_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("尚未连接 Binance 实盘账户")
                                        .size(11.5)
                                        .color(palette.text_secondary),
                                );
                                ui.add_space(6.0);
                                if accent_button(
                                    ui,
                                    "去设置 API 密钥",
                                    ui.available_width(),
                                    26.0,
                                    palette,
                                )
                                .clicked()
                                {
                                    action = Some(TicketAction::OpenApiModal);
                                }
                            });
                    }

                    if let Some(usdt) = balances.iter().find(|b| b.asset == "USDT") {
                        ui.add_space(8.0);
                        Frame::none()
                            .fill(palette.surface_bg)
                            .rounding(Rounding::same(4.0))
                            .inner_margin(Margin::symmetric(8.0, 6.0))
                            .show(ui, |ui| {
                                balance_row(
                                    ui,
                                    "可用余额",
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
                                    "未实现盈亏",
                                    format!("{:+.2} USDT", usdt.unrealized_pnl),
                                    pnl_c,
                                    palette,
                                );
                            });
                    }

                    // Segmented leverage row
                    let active_lev = positions
                        .iter()
                        .find(|p| p.symbol.eq_ignore_ascii_case(symbol))
                        .map(|p| p.leverage)
                        .or(ticket.selected_leverage);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("杠杆")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for (lev, label) in
                                [(50u32, "50x"), (20, "20x"), (10, "10x"), (5, "5x")]
                            {
                                let selected = active_lev == Some(lev);
                                let resp = ui.add_sized(
                                    Vec2::new(40.0, 22.0),
                                    egui::Button::new(
                                        RichText::new(label).size(11.0).monospace().color(
                                            if selected {
                                                palette.active_text
                                            } else {
                                                palette.text_primary
                                            },
                                        ),
                                    )
                                    .fill(if selected {
                                        palette.active_fill
                                    } else {
                                        palette.surface_bg
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if selected {
                                            palette.accent
                                        } else {
                                            palette.border
                                        },
                                    ))
                                    .rounding(Rounding::same(3.0)),
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    ticket.selected_leverage = Some(lev);
                                    action = Some(TicketAction::SetLeverage(lev));
                                }
                            }
                        });
                    });

                    // Underline tabs for Limit / Market
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if underline_tab(ui, "限价", ticket.order_type == OrderType::Limit, palette)
                            .clicked()
                        {
                            ticket.order_type = OrderType::Limit;
                        }
                        if underline_tab(
                            ui,
                            "市价",
                            ticket.order_type == OrderType::Market,
                            palette,
                        )
                        .clicked()
                        {
                            ticket.order_type = OrderType::Market;
                        }
                    });
                    let tab_line_y = ui.cursor().top() - 2.0;
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.left(), tab_line_y),
                            Pos2::new(rect.right(), tab_line_y),
                        ],
                        Stroke::new(1.0_f32, palette.border),
                    );
                    ui.add_space(8.0);

                    if ticket.order_type == OrderType::Limit {
                        let (_, fill_last) = tv_inline_number_field(
                            ui,
                            "ticket_price_field",
                            "价格",
                            &mut ticket.price_text,
                            "输入委托价",
                            last_price.map(|_| "现价"),
                            palette,
                        );
                        if fill_last {
                            if let Some(lp) = last_price {
                                ticket.price_text = format_price(lp);
                            }
                        }
                        ui.add_space(6.0);
                    }

                    tv_inline_number_field(
                        ui,
                        "ticket_qty_field",
                        "数量",
                        &mut ticket.qty_text,
                        "0.01",
                        None,
                        palette,
                    );

                    let parsed_qty = parse_pos_f64(&ticket.qty_text);
                    let parsed_price = if ticket.order_type == OrderType::Limit {
                        parse_pos_f64(&ticket.price_text)
                    } else {
                        last_price
                    };
                    ui.add_space(2.0);
                    if let (Some(q), Some(p)) = (parsed_qty, parsed_price) {
                        balance_row(
                            ui,
                            "预计价值",
                            format!("{:.2} USDT", q * p),
                            palette.text_secondary,
                            palette,
                        );
                    }

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(if ticket.order_type == OrderType::Market {
                            "止盈 / 止损（可选）"
                        } else {
                            "止盈 / 止损（仅立即成交时自动附挂）"
                        })
                        .size(11.0)
                        .color(palette.text_muted),
                    );
                    ui.add_space(3.0);
                    tv_inline_number_field(
                        ui,
                        "ticket_tp_field",
                        "止盈 TP",
                        &mut ticket.tp_text,
                        "留空不挂",
                        None,
                        palette,
                    );
                    ui.add_space(5.0);
                    tv_inline_number_field(
                        ui,
                        "ticket_sl_field",
                        "止损 SL",
                        &mut ticket.sl_text,
                        "留空不挂",
                        None,
                        palette,
                    );

                    ui.add_space(8.0);
                    if hedge_mode {
                        ui.checkbox(
                            &mut ticket.hedge_close,
                            RichText::new("平仓模式（买=平空 / 卖=平多）")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    } else {
                        ui.checkbox(
                            &mut ticket.reduce_only,
                            RichText::new("只减仓 (Reduce Only)")
                                .size(11.5)
                                .color(palette.text_secondary),
                        );
                    }

                    if let Some(is_long) = ticket.box_hint_side {
                        ui.add_space(6.0);
                        let (hint_txt, hint_col) = if is_long {
                            ("已按「做多」仓位盒预填参数", palette.bull)
                        } else {
                            ("已按「做空」仓位盒预填参数", palette.bear)
                        };
                        ui.label(RichText::new(hint_txt).size(11.0).color(hint_col));
                    }

                    ui.add_space(12.0);
                    let can_submit = parsed_qty.is_some() && parsed_price.is_some();
                    let btn_w = (ui.available_width() - 6.0) * 0.5;
                    let (buy_label, sell_label) = if hedge_mode && ticket.hedge_close {
                        ("买入平空", "卖出平多")
                    } else {
                        ("买入 / 做多", "卖出 / 做空")
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let buy_btn = ui.add_enabled(
                            can_submit,
                            egui::Button::new(
                                RichText::new(buy_label)
                                    .size(12.5)
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(palette.bull)
                            .stroke(if ticket.box_hint_side == Some(true) {
                                Stroke::new(2.0_f32, Color32::WHITE)
                            } else {
                                Stroke::NONE
                            })
                            .rounding(Rounding::same(4.0))
                            .min_size(Vec2::new(btn_w, 36.0)),
                        );
                        let sell_btn = ui.add_enabled(
                            can_submit,
                            egui::Button::new(
                                RichText::new(sell_label)
                                    .size(12.5)
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(palette.bear)
                            .stroke(if ticket.box_hint_side == Some(false) {
                                Stroke::new(2.0_f32, Color32::WHITE)
                            } else {
                                Stroke::NONE
                            })
                            .rounding(Rounding::same(4.0))
                            .min_size(Vec2::new(btn_w, 36.0)),
                        );
                        if buy_btn.hovered() || sell_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let chosen = if buy_btn.clicked() {
                            Some(OrderSide::Buy)
                        } else if sell_btn.clicked() {
                            Some(OrderSide::Sell)
                        } else {
                            None
                        };
                        if let (Some(side), Some(qty)) = (chosen, parsed_qty) {
                            let is_hedge_close = hedge_mode && ticket.hedge_close;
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
                                reduce_only: if hedge_mode {
                                    is_hedge_close
                                } else {
                                    ticket.reduce_only
                                },
                                position_side_override: is_hedge_close
                                    .then(|| side.opposite().hedge_position_side().to_string()),
                            };
                            let ref_p = parsed_price.or(last_price).unwrap_or(0.0);
                            ticket.box_hint_side = None;
                            action = Some(TicketAction::Submit(req, ref_p));
                        }
                    });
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

    let drawer_h = 152.0_f32.min((ctx.screen_rect().height() * 0.36).max(108.0));
    egui::TopBottomPanel::bottom("positions_drawer")
        .frame(frame)
        .exact_height(drawer_h)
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
                ui.spacing_mut().item_spacing.x = 6.0;
                if underline_tab(
                    ui,
                    &format!("当前持仓 ({})", positions.len()),
                    *tab == DrawerTab::Positions,
                    palette,
                )
                .clicked()
                {
                    *tab = DrawerTab::Positions;
                }
                if underline_tab(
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
            let line_y = ui.cursor().top() - 2.0;
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left() - 12.0, line_y),
                    Pos2::new(rect.right() + 12.0, line_y),
                ],
                Stroke::new(1.0_f32, palette.border),
            );
            ui.add_space(6.0);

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

pub fn render_api_settings_content(
    ui: &mut egui::Ui,
    modal: &mut ApiModalState,
    config: &mut AppConfig,
    trade_status: &TradeConnectionStatus,
    palette: &ThemePalette,
) -> (Option<ApiModalAction>, bool) {
    let mut action = None;
    let mut config_dirty = false;

    Frame::none()
        .fill(palette.surface_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(if cfg!(target_os = "macos") {
                        "密钥仅加密保存于 macOS 钥匙串，不写入明文 JSON。币安后台请仅勾选「读取 / 合约交易」，严禁开启提现权限。"
                    } else if cfg!(target_os = "android") {
                        "密钥经本地认证加密保存于 Android 应用私有沙盒，不写入明文 JSON。币安后台请仅勾选「读取 / 合约交易」，严禁开启提现权限。"
                    } else {
                        "密钥仅加密保存于 Windows 凭据管理器，不写入明文 JSON。币安后台请仅勾选「读取 / 合约交易」，严禁开启提现权限。"
                    })
                    .size(11.5)
                    .color(palette.text_secondary),
                )
                .wrap(),
            );
        });

    ui.add_space(12.0);
    ui.label(
        RichText::new("API Key")
            .size(11.5)
            .color(palette.text_secondary),
    );
    ui.add_space(2.0);
    match tv_pasteable_input_field(
        ui,
        "settings_api_key",
        &mut modal.api_key_input,
        "粘贴 Binance API Key",
        false,
        true,
        palette,
    ) {
        Some(true) => modal.status_msg.clear(),
        Some(false) => modal.status_msg = "剪贴板为空，请先复制后再粘贴".into(),
        None => {}
    }
    ui.add_space(10.0);

    ui.label(
        RichText::new("API Secret")
            .size(11.5)
            .color(palette.text_secondary),
    );
    ui.add_space(2.0);
    let secret_hint = if modal.has_saved_secret {
        "已保存在本地凭据中（留空则沿用原 Secret）"
    } else {
        "粘贴 Binance API Secret"
    };
    match tv_pasteable_input_field(
        ui,
        "settings_api_secret",
        &mut modal.api_secret_input,
        secret_hint,
        true,
        true,
        palette,
    ) {
        Some(true) => modal.status_msg.clear(),
        Some(false) => modal.status_msg = "剪贴板为空，请先复制后再粘贴".into(),
        None => {}
    }

    ui.add_space(14.0);
    ui.separator();
    ui.add_space(10.0);
    ui.label(
        RichText::new("风控参数")
            .size(12.0)
            .strong()
            .color(palette.text_primary),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("单笔最大名义价值 (USDT)")
                .size(12.0)
                .color(palette.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_sized(
                    Vec2::new(110.0, 24.0),
                    egui::DragValue::new(&mut config.max_order_notional_usdt)
                        .speed(100.0)
                        .range(10.0..=10_000_000.0),
                )
                .changed()
            {
                config_dirty = true;
            }
        });
    });
    ui.add_space(6.0);
    if ui
        .checkbox(
            &mut config.confirm_orders,
            RichText::new("下单 / 改单 / 平仓前弹窗二次确认")
                .size(12.0)
                .color(palette.text_primary),
        )
        .changed()
    {
        config_dirty = true;
    }

    let err_text = if !modal.status_msg.is_empty() {
        Some(modal.status_msg.as_str())
    } else if let TradeConnectionStatus::Error(err) = trade_status {
        Some(err.as_str())
    } else {
        None
    };
    if let Some(err) = err_text {
        ui.add_space(10.0);
        Frame::none()
            .fill(Color32::from_rgba_unmultiplied(
                palette.bear.r(),
                palette.bear.g(),
                palette.bear.b(),
                20,
            ))
            .stroke(Stroke::new(1.0_f32, palette.bear.linear_multiply(0.45)))
            .rounding(Rounding::same(4.0))
            .inner_margin(Margin::symmetric(10.0, 7.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(err).size(11.5).color(palette.bear)).wrap());
            });
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if accent_button(ui, "保存并连接", 98.0, 30.0, palette).clicked() {
            action = Some(ApiModalAction::SaveAndConnect {
                api_key: modal.api_key_input.clone(),
                api_secret: modal.api_secret_input.clone(),
            });
        }
        if ghost_button(ui, "断开连接", 86.0, 30.0, palette).clicked() {
            action = Some(ApiModalAction::Disconnect);
        }
        if ghost_button(ui, "清除密钥", 86.0, 30.0, palette).clicked() {
            action = Some(ApiModalAction::ClearSaved);
        }
    });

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

    egui::Window::new(RichText::new("确认实盘交易操作").size(13.5).strong())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(320.0)
        .show(ctx, |ui| {
            match &item {
                PendingTradeConfirm::Place { req, ref_price } => {
                    egui::Grid::new("confirm_kv_grid")
                        .num_columns(2)
                        .spacing([24.0, 6.0])
                        .show(ui, |ui| {
                            let row = |ui: &mut egui::Ui, k: &str, v: String, c: Color32| {
                                ui.label(RichText::new(k).size(12.0).color(palette.text_secondary));
                                ui.label(RichText::new(v).monospace().size(12.0).color(c));
                                ui.end_row();
                            };
                            row(ui, "合约", req.symbol.clone(), palette.text_primary);
                            let sc = if req.side == OrderSide::Buy {
                                palette.bull
                            } else {
                                palette.bear
                            };
                            row(
                                ui,
                                "方向",
                                format!("{} ({})", req.side.cn(), req.order_type.as_str()),
                                sc,
                            );
                            row(ui, "数量", format!("{:.6}", req.qty), palette.text_primary);
                            if let Some(p) = req.price {
                                row(ui, "委托价", format_price(p), palette.text_primary);
                            } else {
                                row(
                                    ui,
                                    "参考市价",
                                    format_price(*ref_price),
                                    palette.text_primary,
                                );
                            }
                            row(
                                ui,
                                "预计名义价值",
                                format!("{:.2} USDT", req.qty * ref_price),
                                palette.text_primary,
                            );
                            if let Some(tp) = req.take_profit {
                                row(ui, "附带止盈 TP", format_price(tp), palette.bull);
                            }
                            if let Some(sl) = req.stop_loss {
                                row(ui, "附带止损 SL", format_price(sl), palette.bear);
                            }
                        });
                }
                PendingTradeConfirm::Cancel(o) => {
                    ui.label(
                        RichText::new(format!(
                            "确认撤销 {} {} 挂单 #{}（{:.4} @ {}）？",
                            o.symbol,
                            o.type_cn(),
                            o.order_id,
                            o.orig_qty,
                            format_price(o.display_price())
                        ))
                        .size(12.5)
                        .color(palette.text_primary),
                    );
                }
                PendingTradeConfirm::Modify { order, new_price } => {
                    ui.label(
                        RichText::new(format!(
                            "确认将 {} {} #{} 价格修改为 {}？",
                            order.symbol,
                            order.type_cn(),
                            order.order_id,
                            format_price(*new_price)
                        ))
                        .size(12.5)
                        .color(palette.text_primary),
                    );
                }
                PendingTradeConfirm::Close(pos) => {
                    let side = if pos.position_amt > 0.0 {
                        "多单"
                    } else {
                        "空单"
                    };
                    ui.label(
                        RichText::new(format!(
                            "确认市价平仓 {} {}（{:.4}）？当前浮盈 {:+.2} USDT",
                            pos.symbol,
                            side,
                            pos.position_amt.abs(),
                            pos.unrealized_pnl
                        ))
                        .size(12.5)
                        .color(palette.text_primary),
                    );
                }
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if accent_button(ui, "确认执行", 96.0, 28.0, palette).clicked() {
                    confirmed = Some(item);
                }
                if ghost_button(ui, "取消", 76.0, 28.0, palette).clicked() {
                    cancel = true;
                }
            });
        });

    if confirmed.is_some() || cancel {
        *pending = None;
    }
    confirmed
}
