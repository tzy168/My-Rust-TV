use crate::model::{format_price, AppConfig};
use crate::theme::{
    accent_button, draw_close_icon, ghost_button, top_icon_button, tv_inline_number_field,
    tv_pasteable_input_field, underline_tab, ThemePalette,
};
use crate::trading::{
    find_position_tp_sl, AccountBalance, OpenOrder, OrderSide, OrderType, PlaceOrderRequest,
    PositionInfo, TradeConnectionStatus,
};
use egui::{Color32, Frame, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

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
    SetPositionTpSl {
        pos: PositionInfo,
        new_tp: Option<f64>,
        new_sl: Option<f64>,
        existing_tp: Option<Box<OpenOrder>>,
        existing_sl: Option<Box<OpenOrder>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerTab {
    #[default]
    Positions,
    Orders,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PortraitTradeTab {
    #[default]
    Order,
    Positions,
    Orders,
}

#[derive(Debug, Clone)]
pub struct PositionTpSlModalState {
    pub pos: PositionInfo,
    pub existing_tp: Option<OpenOrder>,
    pub existing_sl: Option<OpenOrder>,
    pub tp_text: String,
    pub sl_text: String,
}

impl PositionTpSlModalState {
    pub fn from_position(pos: PositionInfo, open_orders: &[OpenOrder]) -> Self {
        let (tp, sl) = find_position_tp_sl(&pos, open_orders);
        Self {
            tp_text: tp
                .map(|o| format_price(o.display_price()))
                .unwrap_or_default(),
            sl_text: sl
                .map(|o| format_price(o.display_price()))
                .unwrap_or_default(),
            existing_tp: tp.cloned(),
            existing_sl: sl.cloned(),
            pos,
        }
    }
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
    pub portrait_tab: PortraitTradeTab,
    pub portrait_expanded: bool,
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
            portrait_tab: PortraitTradeTab::Order,
            portrait_expanded: false,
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
        self.portrait_tab = PortraitTradeTab::Order;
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
    EditTpSl(PositionInfo),
    CancelOrder(OpenOrder),
}

pub enum PortraitSheetEvent {
    Ticket(TicketAction),
    Drawer(DrawerAction),
    CloseSheet,
}

fn parse_pos_f64(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|&v| v.is_finite() && v > 0.0)
}

fn soft_badge(ui: &mut egui::Ui, label: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28);
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(5.0))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(11.0).strong().color(color));
        });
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
                .size(11.5)
                .color(palette.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(val).monospace().size(12.0).color(color));
        });
    });
}

fn format_qty_compact(qty: f64) -> String {
    if qty >= 100.0 {
        format!("{qty:.2}")
    } else if qty >= 1.0 {
        format!("{qty:.3}")
    } else {
        format!("{qty:.4}")
    }
}

#[allow(clippy::too_many_arguments)]
fn render_order_ticket_form(
    ui: &mut egui::Ui,
    symbol: &str,
    last_price: Option<f64>,
    balances: &[AccountBalance],
    positions: &[PositionInfo],
    hedge_mode: bool,
    trade_status: &TradeConnectionStatus,
    ticket: &mut OrderTicketState,
    touch_tall: bool,
    palette: &ThemePalette,
) -> Option<TicketAction> {
    let mut action = None;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(symbol)
                .size(14.0)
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
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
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
                    if touch_tall { 32.0 } else { 28.0 },
                    palette,
                )
                .clicked()
                {
                    action = Some(TicketAction::OpenApiModal);
                }
            });
    }

    let usdt_avail = balances
        .iter()
        .find(|b| b.asset == "USDT")
        .map(|u| u.available_balance);

    if let Some(usdt) = balances.iter().find(|b| b.asset == "USDT") {
        ui.add_space(8.0);
        Frame::none()
            .fill(palette.surface_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(10.0, 7.0))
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
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("杠杆")
                .size(11.5)
                .color(palette.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let lev_h = if touch_tall { 26.0 } else { 22.0 };
            for (lev, label) in [(50u32, "50x"), (20, "20x"), (10, "10x"), (5, "5x")] {
                let selected = active_lev == Some(lev);
                let resp = ui.add_sized(
                    Vec2::new(42.0, lev_h),
                    egui::Button::new(RichText::new(label).size(11.0).monospace().color(
                        if selected {
                            palette.active_text
                        } else {
                            palette.text_primary
                        },
                    ))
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
                    .rounding(Rounding::same(6.0)),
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

    // Rounded segmented Limit / Market switch
    ui.add_space(8.0);
    Frame::none()
        .fill(palette.surface_bg)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(3.0))
        .show(ui, |ui| {
            let seg_w = ((ui.available_width() - 4.0) * 0.5).max(60.0);
            let seg_h = if touch_tall { 28.0 } else { 24.0 };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (otype, label) in [
                    (OrderType::Limit, "限价委托"),
                    (OrderType::Market, "市价委托"),
                ] {
                    let selected = ticket.order_type == otype;
                    let resp = ui.add_sized(
                        Vec2::new(seg_w, seg_h),
                        egui::Button::new(
                            RichText::new(label)
                                .size(12.0)
                                .color(if selected {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                })
                                .strong(),
                        )
                        .fill(if selected {
                            palette.panel_bg
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if selected {
                            Stroke::new(1.0_f32, palette.border)
                        } else {
                            Stroke::NONE
                        })
                        .rounding(Rounding::same(6.0)),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        ticket.order_type = otype;
                    }
                }
            });
        });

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

    let parsed_price = if ticket.order_type == OrderType::Limit {
        parse_pos_f64(&ticket.price_text)
    } else {
        last_price
    };

    // Quick balance percentage buttons when available USDT and reference price exist
    if let (Some(avail), Some(ref_p)) = (usdt_avail.filter(|&v| v > 0.0), parsed_price) {
        let lev = active_lev.unwrap_or(10) as f64;
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let pct_w = ((ui.available_width() - 12.0) * 0.25).max(36.0);
            let pct_h = if touch_tall { 24.0 } else { 20.0 };
            for (pct, label) in [(0.10, "10%"), (0.25, "25%"), (0.50, "50%"), (1.00, "100%")] {
                let resp = ui.add_sized(
                    Vec2::new(pct_w, pct_h),
                    egui::Button::new(
                        RichText::new(label)
                            .size(10.5)
                            .color(palette.text_secondary),
                    )
                    .fill(palette.surface_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .rounding(Rounding::same(5.0)),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp
                    .on_hover_text(format!(
                        "按可用余额 {}% × {}x 估算数量",
                        (pct * 100.0) as u32,
                        lev as u32
                    ))
                    .clicked()
                {
                    let notional = avail * lev * pct * 0.98;
                    let qty = (notional / ref_p).max(0.0);
                    if qty > 0.0 {
                        ticket.qty_text = format_qty_compact(qty);
                    }
                }
            }
        });
    }

    let parsed_qty = parse_pos_f64(&ticket.qty_text);
    ui.add_space(4.0);
    if let (Some(q), Some(p)) = (parsed_qty, parsed_price) {
        balance_row(
            ui,
            "预计价值",
            format!("{:.2} USDT", q * p),
            palette.text_secondary,
            palette,
        );
    }

    // TP / SL rounded card
    ui.add_space(8.0);
    let has_tp_sl = !ticket.tp_text.trim().is_empty() || !ticket.sl_text.trim().is_empty();
    Frame::none()
        .fill(palette.surface_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 7.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("止盈 / 止损 (可选)")
                        .size(11.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if has_tp_sl {
                        let clr = ui.add(
                            egui::Button::new(
                                RichText::new("清空").size(10.5).color(palette.text_muted),
                            )
                            .frame(false),
                        );
                        if clr.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if clr.clicked() {
                            ticket.tp_text.clear();
                            ticket.sl_text.clear();
                        }
                    } else if ticket.order_type == OrderType::Limit {
                        ui.label(
                            RichText::new("成交后可于持仓修改")
                                .size(10.0)
                                .color(palette.text_muted),
                        );
                    }
                });
            });
            ui.add_space(5.0);
            if touch_tall && ui.available_width() >= 280.0 {
                let half_w = (ui.available_width() - 6.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.allocate_ui(Vec2::new(half_w, 32.0), |ui| {
                        ui.set_width(half_w);
                        tv_inline_number_field(
                            ui,
                            "ticket_tp_field",
                            "止盈",
                            &mut ticket.tp_text,
                            "TP 价格",
                            None,
                            palette,
                        );
                    });
                    ui.allocate_ui(Vec2::new(half_w, 32.0), |ui| {
                        ui.set_width(half_w);
                        tv_inline_number_field(
                            ui,
                            "ticket_sl_field",
                            "止损",
                            &mut ticket.sl_text,
                            "SL 价格",
                            None,
                            palette,
                        );
                    });
                });
            } else {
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
            }

            // Live PnL / RR preview when entry, qty and TP/SL are set
            let tp_val = parse_pos_f64(&ticket.tp_text);
            let sl_val = parse_pos_f64(&ticket.sl_text);
            if let (Some(q), Some(entry)) = (parsed_qty, parsed_price) {
                if tp_val.is_some() || sl_val.is_some() {
                    let assume_long = ticket.box_hint_side.unwrap_or(if let Some(tp) = tp_val {
                        tp >= entry
                    } else if let Some(sl) = sl_val {
                        sl <= entry
                    } else {
                        true
                    });
                    let sign = if assume_long { 1.0 } else { -1.0 };
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if let Some(tp) = tp_val {
                            let pnl = (tp - entry) * sign * q;
                            let col = if pnl >= 0.0 {
                                palette.bull
                            } else {
                                palette.warning
                            };
                            ui.label(
                                RichText::new(format!("预计止盈 {:+.2} U", pnl))
                                    .size(10.5)
                                    .monospace()
                                    .color(col),
                            );
                        }
                        if let Some(sl) = sl_val {
                            let pnl = (sl - entry) * sign * q;
                            let col = if pnl <= 0.0 {
                                palette.bear
                            } else {
                                palette.bull
                            };
                            ui.label(
                                RichText::new(format!("预计止损 {:+.2} U", pnl))
                                    .size(10.5)
                                    .monospace()
                                    .color(col),
                            );
                        }
                        if let (Some(tp), Some(sl)) = (tp_val, sl_val) {
                            let reward = (tp - entry) * sign;
                            let risk = (entry - sl) * sign;
                            if reward > 0.0 && risk > 0.0 {
                                ui.label(
                                    RichText::new(format!("盈亏比 1:{:.2}", reward / risk))
                                        .size(10.5)
                                        .monospace()
                                        .color(palette.active_text),
                                );
                            }
                        }
                    });
                }
            }
        });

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

    ui.add_space(10.0);
    let can_submit = parsed_qty.is_some() && parsed_price.is_some();
    let btn_w = (ui.available_width() - 8.0) * 0.5;
    let btn_h = if touch_tall { 42.0 } else { 38.0 };
    let (buy_label, sell_label) = if hedge_mode && ticket.hedge_close {
        ("买入平空", "卖出平多")
    } else {
        ("买入 / 做多", "卖出 / 做空")
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let buy_btn = ui.add_enabled(
            can_submit,
            egui::Button::new(
                RichText::new(buy_label)
                    .size(13.0)
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(palette.bull)
            .stroke(if ticket.box_hint_side == Some(true) {
                Stroke::new(2.0_f32, Color32::WHITE)
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(btn_w, btn_h)),
        );
        let sell_btn = ui.add_enabled(
            can_submit,
            egui::Button::new(
                RichText::new(sell_label)
                    .size(13.0)
                    .color(Color32::WHITE)
                    .strong(),
            )
            .fill(palette.bear)
            .stroke(if ticket.box_hint_side == Some(false) {
                Stroke::new(2.0_f32, Color32::WHITE)
            } else {
                Stroke::NONE
            })
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(btn_w, btn_h)),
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

    action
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
        244.0_f32.min((ctx.screen_rect().width() * 0.36).max(212.0))
    } else {
        268.0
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
                    action = render_order_ticket_form(
                        ui,
                        symbol,
                        last_price,
                        balances,
                        positions,
                        hedge_mode,
                        trade_status,
                        ticket,
                        false,
                        palette,
                    );
                });
        });

    action
}

fn render_positions_cards(
    ui: &mut egui::Ui,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    palette: &ThemePalette,
) -> Option<DrawerAction> {
    if positions.is_empty() {
        Frame::none()
            .fill(palette.surface_bg)
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(14.0, 22.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("暂无持仓")
                            .size(12.5)
                            .color(palette.text_muted),
                    );
                });
            });
        return None;
    }

    let mut action = None;
    for p in positions {
        let (tp_ord, sl_ord) = find_position_tp_sl(p, open_orders);
        let is_long = p.is_long();
        let side_col = if is_long { palette.bull } else { palette.bear };
        let pnl_col = if p.unrealized_pnl >= 0.0 {
            palette.bull
        } else {
            palette.bear
        };
        let notional = p.position_amt.abs() * p.entry_price;
        let margin = if p.leverage > 0 {
            notional / p.leverage as f64
        } else {
            notional
        };
        let roe_pct = if margin > 1e-9 {
            Some(p.unrealized_pnl / margin * 100.0)
        } else {
            None
        };

        Frame::none()
            .fill(palette.surface_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(12.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Header: side badge + symbol | PnL + ROE
                ui.horizontal(|ui| {
                    soft_badge(
                        ui,
                        &format!("{} {}x", if is_long { "多" } else { "空" }, p.leverage),
                        side_col,
                    );
                    let sym_btn = ui.add(
                        egui::Button::new(
                            RichText::new(&p.symbol)
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        )
                        .frame(false),
                    );
                    if sym_btn.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if sym_btn.clicked() {
                        action = Some(DrawerAction::JumpSymbol(p.symbol.clone()));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let pnl_str = if let Some(roe) = roe_pct {
                            format!("{:+.2} U ({:+.1}%)", p.unrealized_pnl, roe)
                        } else {
                            format!("{:+.2} U", p.unrealized_pnl)
                        };
                        ui.label(
                            RichText::new(pnl_str)
                                .monospace()
                                .strong()
                                .size(13.0)
                                .color(pnl_col),
                        );
                    });
                });

                ui.add_space(8.0);

                // 2x2 metrics grid
                let col_w = ((ui.available_width() - 12.0) * 0.5).max(100.0);
                let metric = |ui: &mut egui::Ui, label: &str, value: String, color: Color32| {
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(label).size(10.5).color(palette.text_muted));
                        ui.label(RichText::new(value).monospace().size(12.0).color(color));
                    });
                };

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    metric(
                        ui,
                        "持仓数量",
                        format_qty_compact(p.position_amt.abs()),
                        palette.text_primary,
                    );
                    metric(
                        ui,
                        "开仓均价",
                        format_price(p.entry_price),
                        palette.text_primary,
                    );
                });
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    metric(
                        ui,
                        "标记价格",
                        format_price(p.mark_price),
                        palette.text_primary,
                    );
                    metric(
                        ui,
                        "预估强平价",
                        if p.liquidation_price > 0.0 {
                            format_price(p.liquidation_price)
                        } else {
                            "-".to_string()
                        },
                        palette.warning,
                    );
                });

                ui.add_space(7.0);
                // TP/SL strip
                Frame::none()
                    .fill(palette.panel_bg)
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(
                                RichText::new("止盈/止损")
                                    .size(10.5)
                                    .color(palette.text_muted),
                            );
                            if tp_ord.is_none() && sl_ord.is_none() {
                                ui.label(
                                    RichText::new("未设置").size(11.0).color(palette.text_muted),
                                );
                            } else {
                                if let Some(tp) = tp_ord {
                                    ui.label(
                                        RichText::new(format!(
                                            "TP {}",
                                            format_price(tp.display_price())
                                        ))
                                        .size(11.0)
                                        .monospace()
                                        .color(palette.bull),
                                    );
                                }
                                if let Some(sl) = sl_ord {
                                    ui.label(
                                        RichText::new(format!(
                                            "SL {}",
                                            format_price(sl.display_price())
                                        ))
                                        .size(11.0)
                                        .monospace()
                                        .color(palette.bear),
                                    );
                                }
                            }
                        });
                    });

                ui.add_space(8.0);
                let btn_w = ((ui.available_width() - 8.0) * 0.5).max(80.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let tpsl_label = if tp_ord.is_some() || sl_ord.is_some() {
                        "修改止盈/止损"
                    } else {
                        "设置止盈/止损"
                    };
                    let tpsl_btn = ui.add_sized(
                        Vec2::new(btn_w, 32.0),
                        egui::Button::new(
                            RichText::new(tpsl_label)
                                .size(12.0)
                                .color(palette.text_primary),
                        )
                        .fill(palette.panel_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .rounding(Rounding::same(7.0)),
                    );
                    if tpsl_btn.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if tpsl_btn.clicked() {
                        action = Some(DrawerAction::EditTpSl(p.clone()));
                    }

                    let close_btn = ui.add_sized(
                        Vec2::new(btn_w, 32.0),
                        egui::Button::new(
                            RichText::new("市价平仓")
                                .size(12.0)
                                .strong()
                                .color(palette.bear),
                        )
                        .fill(Color32::from_rgba_unmultiplied(
                            palette.bear.r(),
                            palette.bear.g(),
                            palette.bear.b(),
                            26,
                        ))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(
                                palette.bear.r(),
                                palette.bear.g(),
                                palette.bear.b(),
                                80,
                            ),
                        ))
                        .rounding(Rounding::same(7.0)),
                    );
                    if close_btn.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if close_btn.clicked() {
                        action = Some(DrawerAction::ClosePosition(p.clone()));
                    }
                });
            });
        ui.add_space(8.0);
    }

    action
}

fn render_orders_cards(
    ui: &mut egui::Ui,
    open_orders: &[OpenOrder],
    palette: &ThemePalette,
) -> Option<DrawerAction> {
    if open_orders.is_empty() {
        Frame::none()
            .fill(palette.surface_bg)
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(14.0, 22.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("暂无挂单")
                            .size(12.5)
                            .color(palette.text_muted),
                    );
                });
            });
        return None;
    }

    let mut action = None;
    for o in open_orders {
        let side_col = if o.side == "BUY" {
            palette.bull
        } else {
            palette.bear
        };
        let side_txt = if o.side == "BUY" { "买入" } else { "卖出" };
        let type_col = if o.is_take_profit() {
            palette.bull
        } else if o.is_stop_loss() {
            palette.warning
        } else {
            palette.active_text
        };

        Frame::none()
            .fill(palette.surface_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(12.0, 9.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    soft_badge(ui, o.type_cn(), type_col);
                    soft_badge(ui, side_txt, side_col);
                    let sym_btn = ui.add(
                        egui::Button::new(
                            RichText::new(&o.symbol)
                                .size(13.0)
                                .strong()
                                .color(palette.text_primary),
                        )
                        .frame(false),
                    );
                    if sym_btn.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if sym_btn.clicked() {
                        action = Some(DrawerAction::JumpSymbol(o.symbol.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let cancel_btn = ui.add_sized(
                            Vec2::new(56.0, 26.0),
                            egui::Button::new(
                                RichText::new("撤单").size(11.5).color(palette.text_primary),
                            )
                            .fill(palette.panel_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(Rounding::same(6.0)),
                        );
                        if cancel_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if cancel_btn.clicked() {
                            action = Some(DrawerAction::CancelOrder(o.clone()));
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("触发/委托价")
                            .size(11.0)
                            .color(palette.text_muted),
                    );
                    ui.label(
                        RichText::new(format_price(o.display_price()))
                            .monospace()
                            .size(12.0)
                            .color(palette.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let qty_txt = if o.close_position {
                            "整仓".to_string()
                        } else {
                            format_qty_compact(o.orig_qty)
                        };
                        ui.label(
                            RichText::new(qty_txt)
                                .monospace()
                                .size(12.0)
                                .color(palette.text_primary),
                        );
                        ui.label(RichText::new("数量").size(11.0).color(palette.text_muted));
                    });
                });
            });
        ui.add_space(7.0);
    }

    action
}

fn render_positions_table(
    ui: &mut egui::Ui,
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    palette: &ThemePalette,
) -> Option<DrawerAction> {
    if positions.is_empty() {
        ui.label(
            RichText::new("暂无持仓")
                .size(12.0)
                .color(palette.text_muted),
        );
        return None;
    }

    let mut action = None;
    egui::Grid::new("pos_grid")
        .striped(true)
        .spacing([14.0, 6.0])
        .show(ui, |ui| {
            for h in [
                "合约",
                "方向",
                "数量",
                "开仓均价",
                "标记价",
                "强平价",
                "止盈 / 止损",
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
                let (side_s, sc) = if p.is_long() {
                    (format!("多 {}x", p.leverage), palette.bull)
                } else {
                    (format!("空 {}x", p.leverage), palette.bear)
                };
                ui.label(RichText::new(side_s).color(sc));
                ui.label(RichText::new(format_qty_compact(p.position_amt.abs())).monospace());
                ui.label(RichText::new(format_price(p.entry_price)).monospace());
                ui.label(RichText::new(format_price(p.mark_price)).monospace());
                ui.label(
                    RichText::new(if p.liquidation_price > 0.0 {
                        format_price(p.liquidation_price)
                    } else {
                        "-".to_string()
                    })
                    .monospace()
                    .color(palette.warning),
                );
                let (tp_ord, sl_ord) = find_position_tp_sl(p, open_orders);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if tp_ord.is_none() && sl_ord.is_none() {
                        ui.label(RichText::new("-").size(11.5).color(palette.text_muted));
                    } else {
                        if let Some(tp) = tp_ord {
                            ui.label(
                                RichText::new(format!("TP {}", format_price(tp.display_price())))
                                    .size(11.0)
                                    .monospace()
                                    .color(palette.bull),
                            );
                        }
                        if let Some(sl) = sl_ord {
                            ui.label(
                                RichText::new(format!("SL {}", format_price(sl.display_price())))
                                    .size(11.0)
                                    .monospace()
                                    .color(palette.bear),
                            );
                        }
                    }
                });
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
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if ui.small_button("止盈/止损").clicked() {
                        action = Some(DrawerAction::EditTpSl(p.clone()));
                    }
                    if ui.small_button("市价平仓").clicked() {
                        action = Some(DrawerAction::ClosePosition(p.clone()));
                    }
                });
                ui.end_row();
            }
        });
    action
}

fn render_orders_table(
    ui: &mut egui::Ui,
    open_orders: &[OpenOrder],
    palette: &ThemePalette,
) -> Option<DrawerAction> {
    if open_orders.is_empty() {
        ui.label(
            RichText::new("暂无挂单")
                .size(12.0)
                .color(palette.text_muted),
        );
        return None;
    }

    let mut action = None;
    egui::Grid::new("ord_grid")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in ["合约", "类型", "方向", "委托/触发价", "数量", "操作"] {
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
                ui.label(RichText::new(format_price(o.display_price())).monospace());
                ui.label(
                    RichText::new(if o.close_position {
                        "整仓".to_string()
                    } else {
                        format_qty_compact(o.orig_qty)
                    })
                    .monospace(),
                );
                if ui.small_button("撤单").clicked() {
                    action = Some(DrawerAction::CancelOrder(o.clone()));
                }
                ui.end_row();
            }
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

    let drawer_h = 166.0_f32.min((ctx.screen_rect().height() * 0.36).max(114.0));
    let use_cards = ctx.screen_rect().width() < 760.0;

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
                    action = if use_cards {
                        render_positions_cards(ui, positions, open_orders, palette)
                    } else {
                        render_positions_table(ui, positions, open_orders, palette)
                    };
                }
                DrawerTab::Orders => {
                    action = if use_cards {
                        render_orders_cards(ui, open_orders, palette)
                    } else {
                        render_orders_table(ui, open_orders, palette)
                    };
                }
            });
        });

    action
}

#[allow(clippy::too_many_arguments)]
pub fn render_portrait_trade_sheet(
    ctx: &egui::Context,
    symbol: &str,
    last_price: Option<f64>,
    balances: &[AccountBalance],
    positions: &[PositionInfo],
    open_orders: &[OpenOrder],
    hedge_mode: bool,
    trade_status: &TradeConnectionStatus,
    ticket: &mut OrderTicketState,
    palette: &ThemePalette,
) -> Option<PortraitSheetEvent> {
    let mut event = None;
    let screen_h = ctx.screen_rect().height();
    let ratio = if ticket.portrait_expanded { 0.74 } else { 0.52 };
    let sheet_h = (screen_h * ratio).clamp(260.0, (screen_h - 110.0).max(260.0));

    let frame = Frame::none()
        .fill(palette.panel_bg)
        .inner_margin(Margin::symmetric(12.0, 8.0));

    egui::TopBottomPanel::bottom("portrait_trade_sheet")
        .frame(frame)
        .exact_height(sheet_h)
        .show_separator_line(false)
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left() - 12.0, rect.top() - 8.0),
                    Pos2::new(rect.right() + 12.0, rect.top() - 8.0),
                ],
                Stroke::new(1.0_f32, palette.border),
            );

            // Subtle sheet grab handle
            let handle_rect = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() - 2.0),
                Vec2::new(34.0, 3.5),
            );
            ui.painter()
                .rect_filled(handle_rect, Rounding::same(2.0), palette.border_strong);

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if underline_tab(
                    ui,
                    "下单",
                    ticket.portrait_tab == PortraitTradeTab::Order,
                    palette,
                )
                .clicked()
                {
                    ticket.portrait_tab = PortraitTradeTab::Order;
                }
                if underline_tab(
                    ui,
                    &format!("持仓 ({})", positions.len()),
                    ticket.portrait_tab == PortraitTradeTab::Positions,
                    palette,
                )
                .clicked()
                {
                    ticket.portrait_tab = PortraitTradeTab::Positions;
                }
                if underline_tab(
                    ui,
                    &format!("挂单 ({})", open_orders.len()),
                    ticket.portrait_tab == PortraitTradeTab::Orders,
                    palette,
                )
                .clicked()
                {
                    ticket.portrait_tab = PortraitTradeTab::Orders;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if top_icon_button(ui, false, "收起交易面板", palette, draw_close_icon)
                        .clicked()
                    {
                        event = Some(PortraitSheetEvent::CloseSheet);
                    }
                    let exp_lbl = if ticket.portrait_expanded {
                        "半屏"
                    } else {
                        "展开"
                    };
                    let exp_btn = ui.add(
                        egui::Button::new(
                            RichText::new(exp_lbl)
                                .size(11.0)
                                .color(palette.text_secondary),
                        )
                        .fill(palette.surface_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(40.0, 24.0)),
                    );
                    if exp_btn.clicked() {
                        ticket.portrait_expanded = !ticket.portrait_expanded;
                    }
                });
            });

            let line_y = ui.cursor().top() - 2.0;
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left() - 12.0, line_y),
                    Pos2::new(rect.right() + 12.0, line_y),
                ],
                Stroke::new(1.0_f32, palette.border),
            );
            ui.add_space(8.0);

            egui::ScrollArea::vertical()
                .id_salt("portrait_trade_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| match ticket.portrait_tab {
                    PortraitTradeTab::Order => {
                        if let Some(act) = render_order_ticket_form(
                            ui,
                            symbol,
                            last_price,
                            balances,
                            positions,
                            hedge_mode,
                            trade_status,
                            ticket,
                            true,
                            palette,
                        ) {
                            event = Some(PortraitSheetEvent::Ticket(act));
                        }
                    }
                    PortraitTradeTab::Positions => {
                        if let Some(act) =
                            render_positions_cards(ui, positions, open_orders, palette)
                        {
                            event = Some(PortraitSheetEvent::Drawer(act));
                        }
                    }
                    PortraitTradeTab::Orders => {
                        if let Some(act) = render_orders_cards(ui, open_orders, palette) {
                            event = Some(PortraitSheetEvent::Drawer(act));
                        }
                    }
                });
        });

    event
}

pub fn render_tp_sl_modal(
    ctx: &egui::Context,
    modal_opt: &mut Option<PositionTpSlModalState>,
    palette: &ThemePalette,
) -> Option<PendingTradeConfirm> {
    if modal_opt.is_none() {
        return None;
    }

    let mut close = false;
    let mut submit: Option<PendingTradeConfirm> = None;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("tpsl_modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 96));
            if resp.clicked() {
                close = true;
            }
        });

    let modal_w = 356.0_f32.min((screen.width() - 24.0).max(270.0));
    if let Some(modal) = modal_opt.as_mut() {
        let is_long = modal.pos.is_long();
        let side_col = if is_long { palette.bull } else { palette.bear };
        let ref_mark = if modal.pos.mark_price > 0.0 {
            modal.pos.mark_price
        } else {
            modal.pos.entry_price
        };
        let qty = modal.pos.position_amt.abs();
        let sign = if is_long { 1.0 } else { -1.0 };

        egui::Window::new("持仓止盈止损")
            .id(egui::Id::new("position_tp_sl_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(modal_w, 0.0))
            .frame(
                Frame::none()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border_strong))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(16.0)),
            )
            .show(ctx, |ui| {
                ui.set_width(modal_w - 32.0);

                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("设置 / 修改止盈止损")
                            .size(14.5)
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if top_icon_button(ui, false, "关闭 (Esc)", palette, draw_close_icon)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });

                ui.add_space(10.0);

                // Position summary card
                Frame::none()
                    .fill(palette.surface_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            soft_badge(
                                ui,
                                &format!(
                                    "{} {}x",
                                    if is_long { "多" } else { "空" },
                                    modal.pos.leverage
                                ),
                                side_col,
                            );
                            ui.label(
                                RichText::new(&modal.pos.symbol)
                                    .size(13.0)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!("数量 {}", format_qty_compact(qty)))
                                            .monospace()
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                    );
                                },
                            );
                        });
                        ui.add_space(4.0);
                        balance_row(
                            ui,
                            "开仓均价",
                            format_price(modal.pos.entry_price),
                            palette.text_primary,
                            palette,
                        );
                        balance_row(
                            ui,
                            "当前标记价",
                            format_price(ref_mark),
                            palette.text_primary,
                            palette,
                        );
                    });

                ui.add_space(12.0);

                // TP input
                let tp_has_text = !modal.tp_text.trim().is_empty();
                let (_, clear_tp) = tv_inline_number_field(
                    ui,
                    "modal_tp_input",
                    "止盈 TP",
                    &mut modal.tp_text,
                    "留空不设/取消",
                    tp_has_text.then_some("清空"),
                    palette,
                );
                if clear_tp {
                    modal.tp_text.clear();
                }

                let tp_raw = modal.tp_text.trim();
                let tp_parsed = parse_pos_f64(tp_raw);
                let mut tp_err: Option<&str> = None;
                if !tp_raw.is_empty() {
                    if let Some(tp) = tp_parsed {
                        if (is_long && tp <= ref_mark) || (!is_long && tp >= ref_mark) {
                            tp_err = Some(if is_long {
                                "多仓止盈价需高于当前标记价，否则会立即触发"
                            } else {
                                "空仓止盈价需低于当前标记价，否则会立即触发"
                            });
                        } else {
                            let est = (tp - modal.pos.entry_price) * sign * qty;
                            ui.label(
                                RichText::new(format!("预计止盈盈亏：{:+.2} USDT", est))
                                    .size(11.0)
                                    .monospace()
                                    .color(if est >= 0.0 {
                                        palette.bull
                                    } else {
                                        palette.warning
                                    }),
                            );
                        }
                    } else {
                        tp_err = Some("请输入有效的正数价格");
                    }
                }
                if let Some(err) = tp_err {
                    ui.label(RichText::new(err).size(11.0).color(palette.bear));
                }

                ui.add_space(10.0);

                // SL input
                let sl_has_text = !modal.sl_text.trim().is_empty();
                let (_, clear_sl) = tv_inline_number_field(
                    ui,
                    "modal_sl_input",
                    "止损 SL",
                    &mut modal.sl_text,
                    "留空不设/取消",
                    sl_has_text.then_some("清空"),
                    palette,
                );
                if clear_sl {
                    modal.sl_text.clear();
                }

                let sl_raw = modal.sl_text.trim();
                let sl_parsed = parse_pos_f64(sl_raw);
                let mut sl_err: Option<&str> = None;
                if !sl_raw.is_empty() {
                    if let Some(sl) = sl_parsed {
                        if (is_long && sl >= ref_mark) || (!is_long && sl <= ref_mark) {
                            sl_err = Some(if is_long {
                                "多仓止损价需低于当前标记价，否则会立即触发"
                            } else {
                                "空仓止损价需高于当前标记价，否则会立即触发"
                            });
                        } else {
                            let est = (sl - modal.pos.entry_price) * sign * qty;
                            ui.label(
                                RichText::new(format!("预计止损盈亏：{:+.2} USDT", est))
                                    .size(11.0)
                                    .monospace()
                                    .color(if est >= 0.0 {
                                        palette.bull
                                    } else {
                                        palette.bear
                                    }),
                            );
                        }
                    } else {
                        sl_err = Some("请输入有效的正数价格");
                    }
                }
                if let Some(err) = sl_err {
                    ui.label(RichText::new(err).size(11.0).color(palette.bear));
                }

                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "按最新合约价整仓市价触发；清空原有价格并保存将撤销对应条件单。",
                        )
                        .size(11.0)
                        .color(palette.text_muted),
                    )
                    .wrap(),
                );

                ui.add_space(14.0);
                let can_save = tp_err.is_none() && sl_err.is_none();
                let btn_w = (ui.available_width() - 8.0) * 0.5;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ghost_button(ui, "取消", btn_w, 34.0, palette).clicked() {
                        close = true;
                    }
                    ui.add_enabled_ui(can_save, |ui| {
                        if accent_button(ui, "保存设置", btn_w, 34.0, palette).clicked() {
                            submit = Some(PendingTradeConfirm::SetPositionTpSl {
                                pos: modal.pos.clone(),
                                new_tp: tp_parsed,
                                new_sl: sl_parsed,
                                existing_tp: modal.existing_tp.clone().map(Box::new),
                                existing_sl: modal.existing_sl.clone().map(Box::new),
                            });
                            close = true;
                        }
                    });
                });
            });
    }

    if close {
        *modal_opt = None;
    }
    submit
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
        .rounding(Rounding::same(8.0))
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
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(10.0, 7.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(err).size(11.5).color(palette.bear)).wrap());
            });
    }

    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        if accent_button(ui, "保存并连接", 98.0, 32.0, palette).clicked() {
            action = Some(ApiModalAction::SaveAndConnect {
                api_key: modal.api_key_input.clone(),
                api_secret: modal.api_secret_input.clone(),
            });
        }
        if ghost_button(ui, "断开连接", 86.0, 32.0, palette).clicked() {
            action = Some(ApiModalAction::Disconnect);
        }
        if ghost_button(ui, "清除密钥", 86.0, 32.0, palette).clicked() {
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

    let screen = ctx.screen_rect();
    let modal_w = 340.0_f32.min((screen.width() - 24.0).max(260.0));

    egui::Window::new(RichText::new("确认实盘交易操作").size(14.0).strong())
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(modal_w)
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
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "确认撤销 {} {} 挂单 #{}（{} @ {}）？",
                                o.symbol,
                                o.type_cn(),
                                o.order_id,
                                if o.close_position {
                                    "整仓".to_string()
                                } else {
                                    format_qty_compact(o.orig_qty)
                                },
                                format_price(o.display_price())
                            ))
                            .size(12.5)
                            .color(palette.text_primary),
                        )
                        .wrap(),
                    );
                }
                PendingTradeConfirm::Modify { order, new_price } => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "确认将 {} {} #{} 价格修改为 {}？",
                                order.symbol,
                                order.type_cn(),
                                order.order_id,
                                format_price(*new_price)
                            ))
                            .size(12.5)
                            .color(palette.text_primary),
                        )
                        .wrap(),
                    );
                }
                PendingTradeConfirm::Close(pos) => {
                    let side = if pos.is_long() { "多单" } else { "空单" };
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "确认市价平仓 {} {}（{}）？当前浮盈 {:+.2} USDT",
                                pos.symbol,
                                side,
                                format_qty_compact(pos.position_amt.abs()),
                                pos.unrealized_pnl
                            ))
                            .size(12.5)
                            .color(palette.text_primary),
                        )
                        .wrap(),
                    );
                }
                PendingTradeConfirm::SetPositionTpSl {
                    pos,
                    new_tp,
                    new_sl,
                    existing_tp,
                    existing_sl,
                } => {
                    let side = if pos.is_long() { "多单" } else { "空单" };
                    ui.label(
                        RichText::new(format!("更新 {} {} 整仓止盈止损：", pos.symbol, side))
                            .size(12.5)
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.add_space(6.0);
                    egui::Grid::new("confirm_tpsl_grid")
                        .num_columns(2)
                        .spacing([20.0, 5.0])
                        .show(ui, |ui| {
                            let tp_desc = match (new_tp, existing_tp) {
                                (Some(p), _) => (format_price(*p), palette.bull),
                                (None, Some(_)) => ("取消原止盈单".to_string(), palette.warning),
                                (None, None) => ("不设置".to_string(), palette.text_muted),
                            };
                            let sl_desc = match (new_sl, existing_sl) {
                                (Some(p), _) => (format_price(*p), palette.bear),
                                (None, Some(_)) => ("取消原止损单".to_string(), palette.warning),
                                (None, None) => ("不设置".to_string(), palette.text_muted),
                            };
                            ui.label(
                                RichText::new("止盈 TP")
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            );
                            ui.label(
                                RichText::new(tp_desc.0)
                                    .monospace()
                                    .size(12.0)
                                    .color(tp_desc.1),
                            );
                            ui.end_row();
                            ui.label(
                                RichText::new("止损 SL")
                                    .size(12.0)
                                    .color(palette.text_secondary),
                            );
                            ui.label(
                                RichText::new(sl_desc.0)
                                    .monospace()
                                    .size(12.0)
                                    .color(sl_desc.1),
                            );
                            ui.end_row();
                        });
                }
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if accent_button(ui, "确认执行", 98.0, 32.0, palette).clicked() {
                    confirmed = Some(item);
                }
                if ghost_button(ui, "取消", 78.0, 32.0, palette).clicked() {
                    cancel = true;
                }
            });
        });

    if confirmed.is_some() || cancel {
        *pending = None;
    }
    confirmed
}
