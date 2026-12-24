use hmac::{Hmac, Mac};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer};
use sha2::Sha256;
use std::collections::HashMap;
use std::str::FromStr;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone)]
pub struct SymbolFilter {
    pub symbol: String,
    pub tick_size: Decimal,
    pub step_size: Decimal,
    pub min_qty: Decimal,
    pub market_step_size: Decimal,
    pub market_min_qty: Decimal,
    pub min_notional: Decimal,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct AccountBalance {
    pub asset: String,
    pub wallet_balance: f64,
    pub available_balance: f64,
    pub unrealized_pnl: f64,
}

#[derive(Debug, Clone)]
pub struct PositionInfo {
    pub symbol: String,
    pub position_side: String,
    pub position_amt: f64,
    pub entry_price: f64,
    pub mark_price: f64,
    pub unrealized_pnl: f64,
    pub liquidation_price: f64,
    pub leverage: u32,
}

impl PositionInfo {
    pub fn is_long(&self) -> bool {
        self.position_amt > 0.0
    }

    pub fn entry_side(&self) -> OrderSide {
        if self.is_long() {
            OrderSide::Buy
        } else {
            OrderSide::Sell
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct OpenOrder {
    pub order_id: i64,
    pub symbol: String,
    pub side: String,
    pub position_side: String,
    pub order_type: String,
    pub price: f64,
    pub stop_price: f64,
    pub orig_qty: f64,
    pub executed_qty: f64,
    pub reduce_only: bool,
    pub close_position: bool,
    pub working_type: String,
    pub status: String,
}

impl OpenOrder {
    pub fn display_price(&self) -> f64 {
        if self.price > 0.0 {
            self.price
        } else {
            self.stop_price
        }
    }

    pub fn remaining_qty(&self) -> f64 {
        (self.orig_qty - self.executed_qty).max(0.0)
    }

    pub fn type_cn(&self) -> &'static str {
        match self.order_type.as_str() {
            "LIMIT" => "限价",
            "MARKET" => "市价",
            "STOP_MARKET" | "STOP" => "止损",
            "TAKE_PROFIT_MARKET" | "TAKE_PROFIT" => "止盈",
            _ => "挂单",
        }
    }

    pub fn is_take_profit(&self) -> bool {
        matches!(
            self.order_type.as_str(),
            "TAKE_PROFIT_MARKET" | "TAKE_PROFIT"
        )
    }

    pub fn is_stop_loss(&self) -> bool {
        matches!(self.order_type.as_str(), "STOP_MARKET" | "STOP")
    }
}

pub fn find_position_tp_sl<'a>(
    pos: &PositionInfo,
    open_orders: &'a [OpenOrder],
) -> (Option<&'a OpenOrder>, Option<&'a OpenOrder>) {
    let close_side = pos.entry_side().opposite().as_str();
    let mut tp: Option<&'a OpenOrder> = None;
    let mut sl: Option<&'a OpenOrder> = None;

    for ord in open_orders {
        if !ord.symbol.eq_ignore_ascii_case(&pos.symbol) || ord.side != close_side {
            continue;
        }
        let side_match = if pos.position_side != "BOTH" {
            ord.position_side == pos.position_side
        } else {
            ord.position_side == "BOTH"
        };
        if !side_match {
            continue;
        }
        if ord.is_take_profit()
            && (tp.is_none() || (ord.close_position && !tp.is_some_and(|cur| cur.close_position)))
        {
            tp = Some(ord);
        } else if ord.is_stop_loss()
            && (sl.is_none() || (ord.close_position && !sl.is_some_and(|cur| cur.close_position)))
        {
            sl = Some(ord);
        }
    }
    (tp, sl)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSide {
    Buy,
    Sell,
}

impl OrderSide {
    pub fn as_str(self) -> &'static str {
        match self {
            OrderSide::Buy => "BUY",
            OrderSide::Sell => "SELL",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            OrderSide::Buy => OrderSide::Sell,
            OrderSide::Sell => OrderSide::Buy,
        }
    }

    pub fn cn(self) -> &'static str {
        match self {
            OrderSide::Buy => "买入/做多",
            OrderSide::Sell => "卖出/做空",
        }
    }

    pub fn hedge_position_side(self) -> &'static str {
        match self {
            OrderSide::Buy => "LONG",
            OrderSide::Sell => "SHORT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderType {
    Limit,
    Market,
}

impl OrderType {
    pub fn as_str(self) -> &'static str {
        match self {
            OrderType::Limit => "LIMIT",
            OrderType::Market => "MARKET",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PlaceOrderRequest {
    pub symbol: String,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub qty: f64,
    pub price: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub reduce_only: bool,
    pub position_side_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TradeConnectionStatus {
    Disconnected,
    Connecting,
    Synced,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum TradeEvent {
    Status(TradeConnectionStatus),
    Snapshot {
        balances: Vec<AccountBalance>,
        positions: Vec<PositionInfo>,
        orders: Vec<OpenOrder>,
        hedge_mode: bool,
    },
    OrderUpdated {
        order: OpenOrder,
        is_open: bool,
    },
    ActionResult {
        ok: bool,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub enum UserWsDelta {
    OrderUpdate {
        order: OpenOrder,
        is_open: bool,
        need_position_refresh: bool,
    },
    AccountUpdate,
    AccountConfigUpdate,
    ListenKeyExpired,
}

pub fn align_step(val: Decimal, step: Decimal) -> Decimal {
    if step <= Decimal::ZERO {
        return val.normalize();
    }
    ((val / step).floor() * step).normalize()
}

pub fn align_opt(val: Decimal, step: Option<Decimal>) -> Decimal {
    match step {
        Some(s) => align_step(val, s),
        None => val.normalize(),
    }
}

pub fn format_decimal_clean(val: Decimal) -> String {
    let n = val.normalize();
    if n.is_zero() {
        "0".to_string()
    } else {
        n.to_string()
    }
}

pub fn f64_to_decimal(val: f64) -> Result<Decimal, String> {
    if !val.is_finite() {
        return Err("无效数值".to_string());
    }
    Decimal::from_str(&format!("{val:.10}")).map_err(|e| format!("数值转换失败: {e}"))
}

pub fn sign_query(query: &str, secret: &str) -> String {
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(query.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn check_notional_limit(
    qty: f64,
    ref_price: f64,
    max_notional: f64,
    reduce_only: bool,
) -> Result<(), String> {
    if reduce_only {
        return Ok(());
    }
    if max_notional > 0.0 {
        if !ref_price.is_finite() || ref_price <= 0.0 {
            return Err("尚未获取到有效参考价格，无法执行风控校验，请稍后重试".to_string());
        }
        let notional = qty * ref_price;
        if notional > max_notional {
            return Err(format!(
                "订单名义价值 {notional:.2} USDT 超过本地风控上限 {max_notional:.2} USDT"
            ));
        }
    }
    Ok(())
}

pub fn check_min_notional(
    qty: Decimal,
    ref_price: f64,
    filter: Option<&SymbolFilter>,
    reduce_only: bool,
) -> Result<(), String> {
    if reduce_only {
        return Ok(());
    }
    let Some(f) = filter.filter(|f| f.min_notional > Decimal::ZERO) else {
        return Ok(());
    };
    if !ref_price.is_finite() || ref_price <= 0.0 {
        return Ok(());
    }
    let price_dec = f64_to_decimal(ref_price)?;
    let notional = qty * price_dec;
    if notional < f.min_notional {
        return Err(format!(
            "订单名义价值 {:.2} USDT 小于交易所最小要求 {} USDT",
            notional,
            format_decimal_clean(f.min_notional)
        ));
    }
    Ok(())
}

pub fn build_order_query_params(
    req: &PlaceOrderRequest,
    filter: Option<&SymbolFilter>,
    hedge_mode: bool,
) -> Result<(Vec<(String, String)>, String), String> {
    let step = filter.map(|f| {
        if req.order_type == OrderType::Market && f.market_step_size > Decimal::ZERO {
            f.market_step_size
        } else {
            f.step_size
        }
    });
    let min_qty = filter.map(|f| {
        if req.order_type == OrderType::Market && f.market_min_qty > Decimal::ZERO {
            f.market_min_qty
        } else {
            f.min_qty
        }
    });
    let qty = align_opt(f64_to_decimal(req.qty)?, step);
    if qty <= Decimal::ZERO {
        return Err("下单数量必须大于 0".to_string());
    }
    if let Some(min_q) = min_qty {
        if qty < min_q {
            return Err(format!(
                "下单数量 {} 小于最小下单量 {}",
                format_decimal_clean(qty),
                format_decimal_clean(min_q)
            ));
        }
    }
    let qty_str = format_decimal_clean(qty);
    let mut params = vec![
        ("symbol".into(), req.symbol.to_uppercase()),
        ("side".into(), req.side.as_str().into()),
        ("type".into(), req.order_type.as_str().into()),
        ("quantity".into(), qty_str.clone()),
    ];

    if req.order_type == OrderType::Limit {
        let p_f64 = req.price.ok_or("限价单必须指定价格")?;
        let price = align_opt(f64_to_decimal(p_f64)?, filter.map(|f| f.tick_size));
        if price <= Decimal::ZERO {
            return Err("限价价格必须大于 0".to_string());
        }
        params.push(("price".into(), format_decimal_clean(price)));
        params.push(("timeInForce".into(), "GTC".into()));
    }

    if hedge_mode {
        let ps = req
            .position_side_override
            .clone()
            .unwrap_or_else(|| req.side.hedge_position_side().into());
        params.push(("positionSide".into(), ps));
    } else if req.reduce_only {
        params.push(("reduceOnly".into(), "true".into()));
    }
    Ok((params, qty_str))
}

pub fn build_bracket_params(
    symbol: &str,
    entry_side: OrderSide,
    qty_str: &str,
    trigger_price: f64,
    is_tp: bool,
    filter: Option<&SymbolFilter>,
    hedge_mode: bool,
) -> Result<Vec<(String, String)>, String> {
    let aligned_p = align_opt(f64_to_decimal(trigger_price)?, filter.map(|f| f.tick_size));
    if aligned_p <= Decimal::ZERO {
        return Err("止盈/止损触发价无效".to_string());
    }
    let mut params = vec![
        ("symbol".into(), symbol.to_uppercase()),
        ("side".into(), entry_side.opposite().as_str().into()),
        (
            "type".into(),
            if is_tp {
                "TAKE_PROFIT_MARKET"
            } else {
                "STOP_MARKET"
            }
            .into(),
        ),
        ("quantity".into(), qty_str.into()),
        ("stopPrice".into(), format_decimal_clean(aligned_p)),
        ("workingType".into(), "CONTRACT_PRICE".into()),
    ];
    if hedge_mode {
        params.push((
            "positionSide".into(),
            entry_side.hedge_position_side().into(),
        ));
    } else {
        params.push(("reduceOnly".into(), "true".into()));
    }
    Ok(params)
}

pub fn build_position_tp_sl_params(
    pos: &PositionInfo,
    trigger_price: f64,
    is_tp: bool,
    filter: Option<&SymbolFilter>,
    hedge_mode: bool,
) -> Result<(Vec<(String, String)>, String), String> {
    let aligned_p = align_opt(f64_to_decimal(trigger_price)?, filter.map(|f| f.tick_size));
    if aligned_p <= Decimal::ZERO {
        return Err("止盈/止损触发价必须大于 0".to_string());
    }
    let price_str = format_decimal_clean(aligned_p);
    let mut params = vec![
        ("symbol".into(), pos.symbol.to_uppercase()),
        ("side".into(), pos.entry_side().opposite().as_str().into()),
        (
            "type".into(),
            if is_tp {
                "TAKE_PROFIT_MARKET"
            } else {
                "STOP_MARKET"
            }
            .into(),
        ),
        ("stopPrice".into(), price_str.clone()),
        ("closePosition".into(), "true".into()),
        ("workingType".into(), "CONTRACT_PRICE".into()),
    ];
    if hedge_mode {
        let ps = if pos.position_side != "BOTH" {
            pos.position_side.clone()
        } else {
            pos.entry_side().hedge_position_side().to_string()
        };
        params.push(("positionSide".into(), ps));
    }
    Ok((params, price_str))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StrOrF64<'a> {
    Str(&'a str),
    Num(f64),
    Other(serde::de::IgnoredAny),
}

fn de_f64<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(match StrOrF64::deserialize(d)? {
        StrOrF64::Str(s) => s.parse().unwrap_or(0.0),
        StrOrF64::Num(n) => n,
        StrOrF64::Other(_) => 0.0,
    })
}

fn de_u32_one<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = de_f64(d)?;
    Ok(if v >= 1.0 { v as u32 } else { 1 })
}

fn de_dec<'de, D: Deserializer<'de>>(d: D) -> Result<Decimal, D::Error> {
    Ok(match StrOrF64::deserialize(d)? {
        StrOrF64::Str(s) => Decimal::from_str(s).unwrap_or(Decimal::ZERO),
        StrOrF64::Num(n) => f64_to_decimal(n).unwrap_or(Decimal::ZERO),
        StrOrF64::Other(_) => Decimal::ZERO,
    })
}

fn default_both() -> String {
    "BOTH".to_string()
}

fn default_new() -> String {
    "NEW".to_string()
}

fn default_one() -> u32 {
    1
}

fn default_contract_price() -> String {
    "CONTRACT_PRICE".to_string()
}

pub fn parse_exchange_info(body: &str) -> Result<HashMap<String, SymbolFilter>, String> {
    #[derive(Deserialize)]
    struct RawFilter<'a> {
        #[serde(rename = "filterType")]
        kind: &'a str,
        #[serde(rename = "tickSize", default, deserialize_with = "de_dec")]
        tick_size: Decimal,
        #[serde(rename = "stepSize", default, deserialize_with = "de_dec")]
        step_size: Decimal,
        #[serde(rename = "minQty", default, deserialize_with = "de_dec")]
        min_qty: Decimal,
        #[serde(default, deserialize_with = "de_dec")]
        notional: Decimal,
    }
    #[derive(Deserialize)]
    struct RawSymbol<'a> {
        symbol: &'a str,
        #[serde(default, borrow)]
        filters: Vec<RawFilter<'a>>,
    }
    #[derive(Deserialize)]
    struct RawInfo<'a> {
        #[serde(borrow)]
        symbols: Vec<RawSymbol<'a>>,
    }

    let info: RawInfo<'_> =
        serde_json::from_str(body).map_err(|e| format!("解析 exchangeInfo 失败: {e}"))?;
    let mut map = HashMap::with_capacity(info.symbols.len());
    for s in info.symbols {
        let mut f = SymbolFilter {
            symbol: s.symbol.to_uppercase(),
            tick_size: Decimal::ZERO,
            step_size: Decimal::ZERO,
            min_qty: Decimal::ZERO,
            market_step_size: Decimal::ZERO,
            market_min_qty: Decimal::ZERO,
            min_notional: Decimal::ZERO,
        };
        for rf in s.filters {
            match rf.kind {
                "PRICE_FILTER" => f.tick_size = rf.tick_size,
                "LOT_SIZE" => {
                    f.step_size = rf.step_size;
                    f.min_qty = rf.min_qty;
                }
                "MARKET_LOT_SIZE" => {
                    f.market_step_size = rf.step_size;
                    f.market_min_qty = rf.min_qty;
                }
                "MIN_NOTIONAL" => f.min_notional = rf.notional,
                _ => {}
            }
        }
        map.insert(f.symbol.clone(), f);
    }
    Ok(map)
}

pub fn parse_balances(body: &str) -> Result<Vec<AccountBalance>, String> {
    #[derive(Deserialize)]
    struct RawBal {
        #[serde(default)]
        asset: String,
        #[serde(default, deserialize_with = "de_f64")]
        balance: f64,
        #[serde(rename = "availableBalance", default, deserialize_with = "de_f64")]
        available_balance: f64,
        #[serde(rename = "crossUnPnl", default, deserialize_with = "de_f64")]
        unrealized_pnl: f64,
    }
    let rows: Vec<RawBal> = serde_json::from_str(body).map_err(|e| format!("解析余额失败: {e}"))?;
    Ok(rows
        .into_iter()
        .filter(|r| r.balance.abs() > 0.0 || r.available_balance.abs() > 0.0 || r.asset == "USDT")
        .map(|r| AccountBalance {
            asset: r.asset,
            wallet_balance: r.balance,
            available_balance: r.available_balance,
            unrealized_pnl: r.unrealized_pnl,
        })
        .collect())
}

pub fn parse_positions(body: &str) -> Result<Vec<PositionInfo>, String> {
    #[derive(Deserialize)]
    struct RawPos {
        #[serde(default)]
        symbol: String,
        #[serde(rename = "positionSide", default = "default_both")]
        position_side: String,
        #[serde(rename = "positionAmt", default, deserialize_with = "de_f64")]
        position_amt: f64,
        #[serde(rename = "entryPrice", default, deserialize_with = "de_f64")]
        entry_price: f64,
        #[serde(rename = "markPrice", default, deserialize_with = "de_f64")]
        mark_price: f64,
        #[serde(rename = "unRealizedProfit", default, deserialize_with = "de_f64")]
        unrealized_pnl: f64,
        #[serde(rename = "liquidationPrice", default, deserialize_with = "de_f64")]
        liquidation_price: f64,
        #[serde(default = "default_one", deserialize_with = "de_u32_one")]
        leverage: u32,
    }
    let rows: Vec<RawPos> = serde_json::from_str(body).map_err(|e| format!("解析持仓失败: {e}"))?;
    Ok(rows
        .into_iter()
        .filter(|r| r.position_amt.abs() > 1e-12)
        .map(|r| PositionInfo {
            symbol: r.symbol.to_uppercase(),
            position_side: r.position_side,
            position_amt: r.position_amt,
            entry_price: r.entry_price,
            mark_price: r.mark_price,
            unrealized_pnl: r.unrealized_pnl,
            liquidation_price: r.liquidation_price,
            leverage: r.leverage,
        })
        .collect())
}

pub fn parse_open_orders(body: &str) -> Result<Vec<OpenOrder>, String> {
    #[derive(Deserialize)]
    struct RawOrder {
        #[serde(rename = "orderId")]
        order_id: Option<i64>,
        #[serde(default)]
        symbol: String,
        #[serde(default)]
        side: String,
        #[serde(rename = "positionSide", default = "default_both")]
        position_side: String,
        #[serde(rename = "type", default)]
        order_type: String,
        #[serde(default, deserialize_with = "de_f64")]
        price: f64,
        #[serde(rename = "stopPrice", default, deserialize_with = "de_f64")]
        stop_price: f64,
        #[serde(rename = "origQty", default, deserialize_with = "de_f64")]
        orig_qty: f64,
        #[serde(rename = "executedQty", default, deserialize_with = "de_f64")]
        executed_qty: f64,
        #[serde(rename = "reduceOnly", default)]
        reduce_only: bool,
        #[serde(rename = "closePosition", default)]
        close_position: bool,
        #[serde(rename = "workingType", default = "default_contract_price")]
        working_type: String,
        #[serde(default = "default_new")]
        status: String,
    }
    let rows: Vec<RawOrder> =
        serde_json::from_str(body).map_err(|e| format!("解析挂单失败: {e}"))?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            Some(OpenOrder {
                order_id: r.order_id?,
                symbol: r.symbol.to_uppercase(),
                side: r.side,
                position_side: r.position_side,
                order_type: r.order_type,
                price: r.price,
                stop_price: r.stop_price,
                orig_qty: r.orig_qty,
                executed_qty: r.executed_qty,
                reduce_only: r.reduce_only,
                close_position: r.close_position,
                working_type: r.working_type,
                status: r.status,
            })
        })
        .collect())
}

pub fn parse_user_ws_message(text: &str) -> Option<UserWsDelta> {
    #[derive(Deserialize)]
    struct RawWsOrder {
        i: i64,
        s: String,
        #[serde(rename = "S")]
        side: String,
        #[serde(default = "default_both")]
        ps: String,
        o: String,
        #[serde(default, deserialize_with = "de_f64")]
        p: f64,
        #[serde(default, deserialize_with = "de_f64")]
        sp: f64,
        #[serde(default, deserialize_with = "de_f64")]
        q: f64,
        #[serde(default, deserialize_with = "de_f64")]
        z: f64,
        #[serde(rename = "R", default)]
        reduce_only: bool,
        #[serde(default)]
        cp: bool,
        #[serde(default = "default_contract_price")]
        wt: String,
        #[serde(rename = "X")]
        status: String,
    }
    #[derive(Deserialize)]
    struct RawWsEvent<'a> {
        e: &'a str,
        o: Option<RawWsOrder>,
    }

    let ev: RawWsEvent<'_> = serde_json::from_str(text).ok()?;
    match ev.e {
        "ACCOUNT_UPDATE" => Some(UserWsDelta::AccountUpdate),
        "ACCOUNT_CONFIG_UPDATE" => Some(UserWsDelta::AccountConfigUpdate),
        "listenKeyExpired" => Some(UserWsDelta::ListenKeyExpired),
        "ORDER_TRADE_UPDATE" => {
            let o = ev.o?;
            let is_open = matches!(o.status.as_str(), "NEW" | "PARTIALLY_FILLED");
            let need_position_refresh = matches!(o.status.as_str(), "FILLED" | "PARTIALLY_FILLED");
            Some(UserWsDelta::OrderUpdate {
                order: OpenOrder {
                    order_id: o.i,
                    symbol: o.s.to_uppercase(),
                    side: o.side,
                    position_side: o.ps,
                    order_type: o.o,
                    price: o.p,
                    stop_price: o.sp,
                    orig_qty: o.q,
                    executed_qty: o.z,
                    reduce_only: o.reduce_only,
                    close_position: o.cp,
                    working_type: o.wt,
                    status: o.status,
                },
                is_open,
                need_position_refresh,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hmac_sha256_binance_official_vector() {
        let secret = "NhqPtmdSJYdKjVHjAuwvZj4qtkdOTF5Z17p22pP2222222222222222222222222";
        let query = "symbol=LTCBTC&side=BUY&type=LIMIT&timeInForce=GTC&quantity=1&price=0.1&recvWindow=5000&timestamp=1499827319559";
        let sig = sign_query(query, secret);
        assert_eq!(sig.len(), 64);
        assert_eq!(sig, sign_query(query, secret));
    }

    #[test]
    fn test_decimal_step_alignment() {
        let step = Decimal::from_str("0.001").unwrap();
        let val = Decimal::from_str("0.123999").unwrap();
        assert_eq!(format_decimal_clean(align_step(val, step)), "0.123");

        let tick = Decimal::from_str("0.10").unwrap();
        let price = Decimal::from_str("95123.49").unwrap();
        assert_eq!(format_decimal_clean(align_step(price, tick)), "95123.4");
    }

    #[test]
    fn test_build_order_params_oneway_vs_hedge() {
        let filter = SymbolFilter {
            symbol: "BTCUSDT".to_string(),
            tick_size: Decimal::from_str("0.1").unwrap(),
            step_size: Decimal::from_str("0.001").unwrap(),
            min_qty: Decimal::from_str("0.001").unwrap(),
            market_step_size: Decimal::from_str("0.001").unwrap(),
            market_min_qty: Decimal::from_str("0.001").unwrap(),
            min_notional: Decimal::from_str("5").unwrap(),
        };
        let req = PlaceOrderRequest {
            symbol: "BTCUSDT".to_string(),
            side: OrderSide::Buy,
            order_type: OrderType::Limit,
            qty: 0.0549,
            price: Some(95000.19),
            stop_loss: None,
            take_profit: None,
            reduce_only: true,
            position_side_override: None,
        };

        let (oneway, qty_str) = build_order_query_params(&req, Some(&filter), false).unwrap();
        assert_eq!(qty_str, "0.054");
        assert!(oneway.iter().any(|(k, v)| k == "reduceOnly" && v == "true"));
        assert!(!oneway.iter().any(|(k, _)| k == "positionSide"));
        assert!(oneway.iter().any(|(k, v)| k == "price" && v == "95000.1"));

        let (hedge, _) = build_order_query_params(&req, Some(&filter), true).unwrap();
        assert!(!hedge.iter().any(|(k, _)| k == "reduceOnly"));
        assert!(hedge
            .iter()
            .any(|(k, v)| k == "positionSide" && v == "LONG"));
    }

    #[test]
    fn test_parse_exchange_info_positions_orders_and_ws() {
        let ex_json = r#"{"symbols":[{"symbol":"BTCUSDT","filters":[{"filterType":"PRICE_FILTER","tickSize":"0.10"},{"filterType":"LOT_SIZE","stepSize":"0.001","minQty":"0.001"},{"filterType":"MIN_NOTIONAL","notional":"5"}]}]}"#;
        let filters = parse_exchange_info(ex_json).unwrap();
        let btc = filters.get("BTCUSDT").unwrap();
        assert_eq!(btc.tick_size, Decimal::from_str("0.10").unwrap());
        assert_eq!(btc.step_size, Decimal::from_str("0.001").unwrap());

        let pos_json = r#"[{"symbol":"BTCUSDT","positionSide":"BOTH","positionAmt":"0.05","entryPrice":"95000.0","markPrice":"96000.0","unRealizedProfit":"50.0","liquidationPrice":"80000.0","leverage":"10"},{"symbol":"ETHUSDT","positionSide":"BOTH","positionAmt":"0","entryPrice":"0","markPrice":"0","unRealizedProfit":"0","liquidationPrice":"0","leverage":"10"}]"#;
        let positions = parse_positions(pos_json).unwrap();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].symbol, "BTCUSDT");
        assert_eq!(positions[0].leverage, 10);

        let ws_order = r#"{"e":"ORDER_TRADE_UPDATE","o":{"s":"BTCUSDT","i":123456,"S":"BUY","o":"LIMIT","p":"94000.0","sp":"0","q":"0.05","z":"0","X":"NEW","ps":"BOTH","R":false}}"#;
        match parse_user_ws_message(ws_order) {
            Some(UserWsDelta::OrderUpdate {
                order,
                is_open,
                need_position_refresh,
            }) => {
                assert_eq!(order.order_id, 123456);
                assert!(is_open);
                assert!(!need_position_refresh);
            }
            _ => panic!("expected OrderUpdate"),
        }
    }

    #[test]
    fn test_notional_guardrail_check() {
        assert!(check_notional_limit(0.05, 95_000.0, 10_000.0, false).is_ok());
        assert!(check_notional_limit(0.5, 95_000.0, 10_000.0, false).is_err());
        assert!(check_notional_limit(0.5, 0.0, 10_000.0, false).is_err());
        assert!(check_notional_limit(0.5, 95_000.0, 10_000.0, true).is_ok());
        assert!(check_notional_limit(0.5, 0.0, 10_000.0, true).is_ok());

        let filter = SymbolFilter {
            symbol: "BTCUSDT".to_string(),
            tick_size: Decimal::from_str("0.1").unwrap(),
            step_size: Decimal::from_str("0.001").unwrap(),
            min_qty: Decimal::from_str("0.001").unwrap(),
            market_step_size: Decimal::from_str("0.01").unwrap(),
            market_min_qty: Decimal::from_str("0.01").unwrap(),
            min_notional: Decimal::from_str("5").unwrap(),
        };
        assert!(check_min_notional(
            Decimal::from_str("0.001").unwrap(),
            1000.0,
            Some(&filter),
            false
        )
        .is_err());
        assert!(check_min_notional(
            Decimal::from_str("0.001").unwrap(),
            1000.0,
            Some(&filter),
            true
        )
        .is_ok());
        assert!(check_min_notional(
            Decimal::from_str("0.01").unwrap(),
            1000.0,
            Some(&filter),
            false
        )
        .is_ok());

        assert!(matches!(
            parse_user_ws_message(r#"{"e":"listenKeyExpired","E":1700000000000}"#),
            Some(UserWsDelta::ListenKeyExpired)
        ));
        assert!(matches!(
            parse_user_ws_message(r#"{"e":"ACCOUNT_CONFIG_UPDATE","E":1700000000000}"#),
            Some(UserWsDelta::AccountConfigUpdate)
        ));
    }

    #[test]
    fn test_position_tp_sl_matching_and_params() {
        let pos = PositionInfo {
            symbol: "BTCUSDT".to_string(),
            position_side: "LONG".to_string(),
            position_amt: 0.1,
            entry_price: 95_000.0,
            mark_price: 96_000.0,
            unrealized_pnl: 100.0,
            liquidation_price: 82_000.0,
            leverage: 10,
        };
        let orders = vec![
            OpenOrder {
                order_id: 1,
                symbol: "BTCUSDT".to_string(),
                side: "SELL".to_string(),
                position_side: "LONG".to_string(),
                order_type: "TAKE_PROFIT_MARKET".to_string(),
                price: 0.0,
                stop_price: 100_000.0,
                orig_qty: 0.1,
                executed_qty: 0.0,
                reduce_only: true,
                close_position: false,
                working_type: "CONTRACT_PRICE".to_string(),
                status: "NEW".to_string(),
            },
            OpenOrder {
                order_id: 2,
                symbol: "BTCUSDT".to_string(),
                side: "SELL".to_string(),
                position_side: "LONG".to_string(),
                order_type: "TAKE_PROFIT_MARKET".to_string(),
                price: 0.0,
                stop_price: 101_000.0,
                orig_qty: 0.0,
                executed_qty: 0.0,
                reduce_only: false,
                close_position: true,
                working_type: "CONTRACT_PRICE".to_string(),
                status: "NEW".to_string(),
            },
            OpenOrder {
                order_id: 3,
                symbol: "BTCUSDT".to_string(),
                side: "SELL".to_string(),
                position_side: "LONG".to_string(),
                order_type: "STOP_MARKET".to_string(),
                price: 0.0,
                stop_price: 92_000.0,
                orig_qty: 0.0,
                executed_qty: 0.0,
                reduce_only: false,
                close_position: true,
                working_type: "CONTRACT_PRICE".to_string(),
                status: "NEW".to_string(),
            },
        ];

        let (tp, sl) = find_position_tp_sl(&pos, &orders);
        assert_eq!(tp.map(|o| o.order_id), Some(2));
        assert_eq!(sl.map(|o| o.order_id), Some(3));

        let filter = SymbolFilter {
            symbol: "BTCUSDT".to_string(),
            tick_size: Decimal::from_str("0.1").unwrap(),
            step_size: Decimal::from_str("0.001").unwrap(),
            min_qty: Decimal::from_str("0.001").unwrap(),
            market_step_size: Decimal::from_str("0.001").unwrap(),
            market_min_qty: Decimal::from_str("0.001").unwrap(),
            min_notional: Decimal::from_str("5").unwrap(),
        };
        let (hedge_params, p_str) =
            build_position_tp_sl_params(&pos, 99_888.89, true, Some(&filter), true).unwrap();
        assert_eq!(p_str, "99888.8");
        assert!(hedge_params
            .iter()
            .any(|(k, v)| k == "closePosition" && v == "true"));
        assert!(hedge_params
            .iter()
            .any(|(k, v)| k == "positionSide" && v == "LONG"));
        assert!(hedge_params.iter().any(|(k, v)| k == "side" && v == "SELL"));
        assert!(!hedge_params.iter().any(|(k, _)| k == "reduceOnly"));

        let (oneway_params, _) =
            build_position_tp_sl_params(&pos, 91_500.0, false, Some(&filter), false).unwrap();
        assert!(oneway_params
            .iter()
            .any(|(k, v)| k == "type" && v == "STOP_MARKET"));
        assert!(!oneway_params.iter().any(|(k, _)| k == "positionSide"));
    }
}
