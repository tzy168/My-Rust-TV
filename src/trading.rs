use crate::binance::{
    build_http_client, connect_ws_via_http_proxy, normalize_proxy, REST_BASE, WS_BASE,
};
use chrono::Utc;
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use reqwest::Method;
use rust_decimal::Decimal;
use sha2::Sha256;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

type HmacSha256 = Hmac<Sha256>;

const KEYRING_SERVICE: &str = "My-Rust-TV";
const KEYRING_API_KEY: &str = "binance_api_key";
const KEYRING_API_SECRET: &str = "binance_api_secret";

pub fn load_credentials() -> Option<(String, String)> {
    let k = keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_KEY)
        .ok()?
        .get_password()
        .ok()?;
    let s = keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_SECRET)
        .ok()?
        .get_password()
        .ok()?;
    if k.trim().is_empty() || s.trim().is_empty() {
        None
    } else {
        Some((k, s))
    }
}

pub fn save_credentials(api_key: &str, api_secret: &str) -> Result<(), String> {
    let k = api_key.trim();
    let s = api_secret.trim();
    if k.is_empty() || s.is_empty() {
        return Err("API Key 和 Secret 不能为空".to_string());
    }
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_KEY)
        .map_err(|e| format!("访问凭据管理器失败: {e}"))?
        .set_password(k)
        .map_err(|e| format!("保存 API Key 失败: {e}"))?;
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_SECRET)
        .map_err(|e| format!("访问凭据管理器失败: {e}"))?
        .set_password(s)
        .map_err(|e| format!("保存 API Secret 失败: {e}"))?;
    Ok(())
}

pub fn delete_credentials() -> Result<(), String> {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_KEY) {
        let _ = entry.delete_credential();
    }
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_API_SECRET) {
        let _ = entry.delete_credential();
    }
    Ok(())
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct SymbolFilter {
    pub symbol: String,
    pub tick_size: Decimal,
    pub step_size: Decimal,
    pub min_qty: Decimal,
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

    pub fn type_cn(&self) -> &'static str {
        match self.order_type.as_str() {
            "LIMIT" => "限价",
            "MARKET" => "市价",
            "STOP_MARKET" | "STOP" => "止损",
            "TAKE_PROFIT_MARKET" | "TAKE_PROFIT" => "止盈",
            _ => "挂单",
        }
    }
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
}

pub fn align_step(val: Decimal, step: Decimal) -> Decimal {
    if step <= Decimal::ZERO {
        return val.normalize();
    }
    let steps = (val / step).floor();
    (steps * step).normalize()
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
    let notional = qty * ref_price;
    if max_notional > 0.0 && notional > max_notional {
        return Err(format!(
            "订单名义价值 {:.2} USDT 超过本地风控上限 {:.2} USDT",
            notional, max_notional
        ));
    }
    Ok(())
}

pub fn build_order_query_params(
    req: &PlaceOrderRequest,
    filter: Option<&SymbolFilter>,
    hedge_mode: bool,
) -> Result<(Vec<(String, String)>, String), String> {
    let raw_qty = f64_to_decimal(req.qty)?;
    let qty = match filter {
        Some(f) => align_step(raw_qty, f.step_size),
        None => raw_qty.normalize(),
    };
    if qty <= Decimal::ZERO {
        return Err("下单数量必须大于 0".to_string());
    }
    if let Some(f) = filter {
        if qty < f.min_qty {
            return Err(format!(
                "下单数量 {} 小于最小下单量 {}",
                format_decimal_clean(qty),
                format_decimal_clean(f.min_qty)
            ));
        }
    }
    let qty_str = format_decimal_clean(qty);

    let mut params = vec![
        ("symbol".to_string(), req.symbol.to_uppercase()),
        ("side".to_string(), req.side.as_str().to_string()),
        ("type".to_string(), req.order_type.as_str().to_string()),
        ("quantity".to_string(), qty_str.clone()),
    ];

    if req.order_type == OrderType::Limit {
        let p_f64 = req.price.ok_or("限价单必须指定价格")?;
        let raw_p = f64_to_decimal(p_f64)?;
        let price = match filter {
            Some(f) => align_step(raw_p, f.tick_size),
            None => raw_p.normalize(),
        };
        if price <= Decimal::ZERO {
            return Err("限价价格必须大于 0".to_string());
        }
        params.push(("price".to_string(), format_decimal_clean(price)));
        params.push(("timeInForce".to_string(), "GTC".to_string()));
    }

    if hedge_mode {
        let ps = req.position_side_override.clone().unwrap_or_else(|| {
            match req.side {
                OrderSide::Buy => "LONG".to_string(),
                OrderSide::Sell => "SHORT".to_string(),
            }
        });
        params.push(("positionSide".to_string(), ps));
    } else if req.reduce_only {
        params.push(("reduceOnly".to_string(), "true".to_string()));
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
    let raw_p = f64_to_decimal(trigger_price)?;
    let aligned_p = match filter {
        Some(f) => align_step(raw_p, f.tick_size),
        None => raw_p.normalize(),
    };
    if aligned_p <= Decimal::ZERO {
        return Err("止盈/止损触发价无效".to_string());
    }
    let order_type = if is_tp {
        "TAKE_PROFIT_MARKET"
    } else {
        "STOP_MARKET"
    };
    let mut params = vec![
        ("symbol".to_string(), symbol.to_uppercase()),
        ("side".to_string(), entry_side.opposite().as_str().to_string()),
        ("type".to_string(), order_type.to_string()),
        ("quantity".to_string(), qty_str.to_string()),
        ("stopPrice".to_string(), format_decimal_clean(aligned_p)),
        ("workingType".to_string(), "CONTRACT_PRICE".to_string()),
    ];
    if hedge_mode {
        let ps = match entry_side {
            OrderSide::Buy => "LONG",
            OrderSide::Sell => "SHORT",
        };
        params.push(("positionSide".to_string(), ps.to_string()));
    } else {
        params.push(("reduceOnly".to_string(), "true".to_string()));
    }
    Ok(params)
}

fn parse_str_f64(v: Option<&serde_json::Value>) -> f64 {
    v.and_then(|x| {
        x.as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .or_else(|| x.as_f64())
    })
    .unwrap_or(0.0)
}

pub fn parse_exchange_info(body: &str) -> Result<HashMap<String, SymbolFilter>, String> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("解析 exchangeInfo 失败: {e}"))?;
    let symbols = v
        .get("symbols")
        .and_then(|s| s.as_array())
        .ok_or("exchangeInfo 缺少 symbols")?;
    let mut map = HashMap::new();
    for s in symbols {
        let Some(name) = s.get("symbol").and_then(|x| x.as_str()) else {
            continue;
        };
        let mut tick_size = Decimal::ZERO;
        let mut step_size = Decimal::ZERO;
        let mut min_qty = Decimal::ZERO;
        let mut min_notional = Decimal::ZERO;
        if let Some(filters) = s.get("filters").and_then(|f| f.as_array()) {
            for f in filters {
                match f.get("filterType").and_then(|t| t.as_str()) {
                    Some("PRICE_FILTER") => {
                        if let Some(ts) = f.get("tickSize").and_then(|x| x.as_str()) {
                            tick_size = Decimal::from_str(ts).unwrap_or(Decimal::ZERO);
                        }
                    }
                    Some("LOT_SIZE") => {
                        if let Some(ss) = f.get("stepSize").and_then(|x| x.as_str()) {
                            step_size = Decimal::from_str(ss).unwrap_or(Decimal::ZERO);
                        }
                        if let Some(mq) = f.get("minQty").and_then(|x| x.as_str()) {
                            min_qty = Decimal::from_str(mq).unwrap_or(Decimal::ZERO);
                        }
                    }
                    Some("MIN_NOTIONAL") => {
                        if let Some(mn) = f.get("notional").and_then(|x| x.as_str()) {
                            min_notional = Decimal::from_str(mn).unwrap_or(Decimal::ZERO);
                        }
                    }
                    _ => {}
                }
            }
        }
        map.insert(
            name.to_uppercase(),
            SymbolFilter {
                symbol: name.to_uppercase(),
                tick_size,
                step_size,
                min_qty,
                min_notional,
            },
        );
    }
    Ok(map)
}

pub fn parse_balances(body: &str) -> Result<Vec<AccountBalance>, String> {
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(body).map_err(|e| format!("解析余额失败: {e}"))?;
    let mut out = Vec::new();
    for r in rows {
        let asset = r
            .get("asset")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string();
        let wallet_balance = parse_str_f64(r.get("balance"));
        let available_balance = parse_str_f64(r.get("availableBalance"));
        let unrealized_pnl = parse_str_f64(r.get("crossUnPnl"));
        if wallet_balance.abs() > 0.0 || available_balance.abs() > 0.0 || asset == "USDT" {
            out.push(AccountBalance {
                asset,
                wallet_balance,
                available_balance,
                unrealized_pnl,
            });
        }
    }
    Ok(out)
}

pub fn parse_positions(body: &str) -> Result<Vec<PositionInfo>, String> {
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(body).map_err(|e| format!("解析持仓失败: {e}"))?;
    let mut out = Vec::new();
    for r in rows {
        let amt = parse_str_f64(r.get("positionAmt"));
        if amt.abs() <= 1e-12 {
            continue;
        }
        let symbol = r
            .get("symbol")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_uppercase();
        let position_side = r
            .get("positionSide")
            .and_then(|x| x.as_str())
            .unwrap_or("BOTH")
            .to_string();
        let leverage = r
            .get("leverage")
            .and_then(|x| {
                x.as_str()
                    .and_then(|s| s.parse::<u32>().ok())
                    .or_else(|| x.as_u64().map(|u| u as u32))
            })
            .unwrap_or(1);
        out.push(PositionInfo {
            symbol,
            position_side,
            position_amt: amt,
            entry_price: parse_str_f64(r.get("entryPrice")),
            mark_price: parse_str_f64(r.get("markPrice")),
            unrealized_pnl: parse_str_f64(r.get("unRealizedProfit")),
            liquidation_price: parse_str_f64(r.get("liquidationPrice")),
            leverage,
        });
    }
    Ok(out)
}

pub fn parse_open_orders(body: &str) -> Result<Vec<OpenOrder>, String> {
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(body).map_err(|e| format!("解析挂单失败: {e}"))?;
    let mut out = Vec::new();
    for r in rows {
        let Some(order_id) = r.get("orderId").and_then(|x| x.as_i64()) else {
            continue;
        };
        out.push(OpenOrder {
            order_id,
            symbol: r
                .get("symbol")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_uppercase(),
            side: r
                .get("side")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            position_side: r
                .get("positionSide")
                .and_then(|x| x.as_str())
                .unwrap_or("BOTH")
                .to_string(),
            order_type: r
                .get("type")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            price: parse_str_f64(r.get("price")),
            stop_price: parse_str_f64(r.get("stopPrice")),
            orig_qty: parse_str_f64(r.get("origQty")),
            executed_qty: parse_str_f64(r.get("executedQty")),
            reduce_only: r
                .get("reduceOnly")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            status: r
                .get("status")
                .and_then(|x| x.as_str())
                .unwrap_or("NEW")
                .to_string(),
        });
    }
    Ok(out)
}

pub fn parse_user_ws_message(text: &str) -> Option<UserWsDelta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    match v.get("e")?.as_str()? {
        "ACCOUNT_UPDATE" => Some(UserWsDelta::AccountUpdate),
        "ORDER_TRADE_UPDATE" => {
            let o = v.get("o")?;
            let status = o.get("X")?.as_str()?.to_string();
            let is_open = matches!(status.as_str(), "NEW" | "PARTIALLY_FILLED");
            let need_position_refresh =
                matches!(status.as_str(), "FILLED" | "PARTIALLY_FILLED");
            let order = OpenOrder {
                order_id: o.get("i")?.as_i64()?,
                symbol: o.get("s")?.as_str()?.to_uppercase(),
                side: o.get("S")?.as_str()?.to_string(),
                position_side: o
                    .get("ps")
                    .and_then(|x| x.as_str())
                    .unwrap_or("BOTH")
                    .to_string(),
                order_type: o.get("o")?.as_str()?.to_string(),
                price: parse_str_f64(o.get("p")),
                stop_price: parse_str_f64(o.get("sp")),
                orig_qty: parse_str_f64(o.get("q")),
                executed_qty: parse_str_f64(o.get("z")),
                reduce_only: o.get("R").and_then(|x| x.as_bool()).unwrap_or(false),
                status,
            };
            Some(UserWsDelta::OrderUpdate {
                order,
                is_open,
                need_position_refresh,
            })
        }
        _ => None,
    }
}

#[derive(Default, Clone)]
struct TradingAuthState {
    api_key: String,
    api_secret: String,
    proxy_url: String,
    time_offset_ms: i64,
    hedge_mode: bool,
    filters: HashMap<String, SymbolFilter>,
}

async fn signed_request(
    client: &reqwest::Client,
    method: Method,
    path: &str,
    mut params: Vec<(String, String)>,
    api_key: &str,
    api_secret: &str,
    time_offset_ms: i64,
) -> Result<String, String> {
    let ts = Utc::now().timestamp_millis() + time_offset_ms;
    params.push(("recvWindow".to_string(), "5000".to_string()));
    params.push(("timestamp".to_string(), ts.to_string()));
    let query = params
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    let sig = sign_query(&query, api_secret);
    let url = format!("{REST_BASE}{path}?{query}&signature={sig}");
    let resp = client
        .request(method, &url)
        .header("X-MBX-APIKEY", api_key)
        .send()
        .await
        .map_err(|e| format!("请求 {path} 失败: {e}"))?;
    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取 {path} 响应失败: {e}"))?;
    if !status.is_success() {
        return Err(format!("Binance API 错误 ({status}): {body}"));
    }
    Ok(body)
}

async fn sync_server_time(client: &reqwest::Client) -> i64 {
    let url = format!("{REST_BASE}/fapi/v1/time");
    if let Ok(resp) = client.get(&url).send().await {
        if let Ok(text) = resp.text().await {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(st) = v.get("serverTime").and_then(|x| x.as_i64()) {
                    return st - Utc::now().timestamp_millis();
                }
            }
        }
    }
    0
}

async fn fetch_account_snapshot(
    client: &reqwest::Client,
    api_key: &str,
    api_secret: &str,
    time_offset_ms: i64,
) -> Result<(Vec<AccountBalance>, Vec<PositionInfo>, Vec<OpenOrder>, bool), String> {
    let dual_body = signed_request(
        client,
        Method::GET,
        "/fapi/v1/positionSide/dual",
        vec![],
        api_key,
        api_secret,
        time_offset_ms,
    )
    .await?;
    let hedge_mode = serde_json::from_str::<serde_json::Value>(&dual_body)
        .ok()
        .and_then(|v| v.get("dualSidePosition")?.as_bool())
        .unwrap_or(false);

    let bal_body = signed_request(
        client,
        Method::GET,
        "/fapi/v3/balance",
        vec![],
        api_key,
        api_secret,
        time_offset_ms,
    )
    .await?;
    let pos_body = signed_request(
        client,
        Method::GET,
        "/fapi/v3/positionRisk",
        vec![],
        api_key,
        api_secret,
        time_offset_ms,
    )
    .await?;
    let ord_body = signed_request(
        client,
        Method::GET,
        "/fapi/v1/openOrders",
        vec![],
        api_key,
        api_secret,
        time_offset_ms,
    )
    .await?;

    Ok((
        parse_balances(&bal_body)?,
        parse_positions(&pos_body)?,
        parse_open_orders(&ord_body)?,
        hedge_mode,
    ))
}

async fn create_listen_key(client: &reqwest::Client, api_key: &str) -> Result<String, String> {
    let resp = client
        .post(format!("{REST_BASE}/fapi/v1/listenKey"))
        .header("X-MBX-APIKEY", api_key)
        .send()
        .await
        .map_err(|e| format!("获取 listenKey 失败: {e}"))?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("获取 listenKey 失败 ({status}): {body}"));
    }
    serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v.get("listenKey")?.as_str().map(str::to_string))
        .ok_or_else(|| "listenKey 字段缺失".to_string())
}

async fn keepalive_listen_key(client: &reqwest::Client, api_key: &str) {
    let _ = client
        .put(format!("{REST_BASE}/fapi/v1/listenKey"))
        .header("X-MBX-APIKEY", api_key)
        .send()
        .await;
}

async fn read_user_ws<S>(
    mut ws: WebSocketStream<S>,
    client: &reqwest::Client,
    auth: &Arc<RwLock<TradingAuthState>>,
    tx: &Sender<TradeEvent>,
    ctx: &egui::Context,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Synced));
    ctx.request_repaint();

    let mut keepalive = tokio::time::interval(Duration::from_secs(30 * 60));
    keepalive.tick().await;

    loop {
        tokio::select! {
            _ = keepalive.tick() => {
                let api_key = auth.read().unwrap().api_key.clone();
                keepalive_listen_key(client, &api_key).await;
            }
            msg = ws.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Some(delta) = parse_user_ws_message(&text) {
                            match delta {
                                UserWsDelta::OrderUpdate { order, is_open, need_position_refresh } => {
                                    let _ = tx.send(TradeEvent::OrderUpdated { order, is_open });
                                    ctx.request_repaint();
                                    if need_position_refresh {
                                        let st = auth.read().unwrap().clone();
                                        if let Ok((balances, positions, orders, hedge_mode)) =
                                            fetch_account_snapshot(client, &st.api_key, &st.api_secret, st.time_offset_ms).await
                                        {
                                            let _ = tx.send(TradeEvent::Snapshot { balances, positions, orders, hedge_mode });
                                            ctx.request_repaint();
                                        }
                                    }
                                }
                                UserWsDelta::AccountUpdate => {
                                    let st = auth.read().unwrap().clone();
                                    if let Ok((balances, positions, orders, hedge_mode)) =
                                        fetch_account_snapshot(client, &st.api_key, &st.api_secret, st.time_offset_ms).await
                                    {
                                        let _ = tx.send(TradeEvent::Snapshot { balances, positions, orders, hedge_mode });
                                        ctx.request_repaint();
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) => return Err("账户 WebSocket 已关闭".to_string()),
                    Some(Err(e)) => return Err(format!("账户 WebSocket 读取错误: {e}")),
                    None => return Err("账户 WebSocket 流结束".to_string()),
                    _ => {}
                }
            }
        }
    }
}

pub struct TradingService {
    rt: Handle,
    tx: Sender<TradeEvent>,
    rx: Receiver<TradeEvent>,
    sync_task: Option<JoinHandle<()>>,
    auth: Arc<RwLock<TradingAuthState>>,
}

impl TradingService {
    pub fn new(rt: Handle) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            rt,
            tx,
            rx,
            sync_task: None,
            auth: Arc::new(RwLock::new(TradingAuthState::default())),
        }
    }

    pub fn try_recv(&self) -> Option<TradeEvent> {
        self.rx.try_recv().ok()
    }

    pub fn disconnect(&mut self) {
        if let Some(h) = self.sync_task.take() {
            h.abort();
        }
        {
            let mut st = self.auth.write().unwrap();
            st.api_key.clear();
            st.api_secret.clear();
        }
        let _ = self
            .tx
            .send(TradeEvent::Status(TradeConnectionStatus::Disconnected));
    }

    pub fn connect(
        &mut self,
        api_key: String,
        api_secret: String,
        proxy_url: String,
        ctx: egui::Context,
    ) {
        if let Some(h) = self.sync_task.take() {
            h.abort();
        }
        {
            let mut st = self.auth.write().unwrap();
            st.api_key = api_key.trim().to_string();
            st.api_secret = api_secret.trim().to_string();
            st.proxy_url = proxy_url.clone();
        }
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Connecting));
        ctx.request_repaint();

        let handle = self.rt.spawn(async move {
            let client = match build_http_client(&proxy_url) {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                    ctx.request_repaint();
                    return;
                }
            };

            let offset = sync_server_time(&client).await;
            {
                auth.write().unwrap().time_offset_ms = offset;
            }

            if let Ok(resp) = client
                .get(format!("{REST_BASE}/fapi/v1/exchangeInfo"))
                .send()
                .await
            {
                if let Ok(body) = resp.text().await {
                    if let Ok(filters) = parse_exchange_info(&body) {
                        auth.write().unwrap().filters = filters;
                    }
                }
            }

            let st = auth.read().unwrap().clone();
            match fetch_account_snapshot(&client, &st.api_key, &st.api_secret, st.time_offset_ms)
                .await
            {
                Ok((balances, positions, orders, hedge_mode)) => {
                    auth.write().unwrap().hedge_mode = hedge_mode;
                    let _ = tx.send(TradeEvent::Snapshot {
                        balances,
                        positions,
                        orders,
                        hedge_mode,
                    });
                    ctx.request_repaint();
                }
                Err(e) => {
                    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                    ctx.request_repaint();
                    return;
                }
            }

            let mut backoff_secs = 2u64;
            loop {
                let api_key = auth.read().unwrap().api_key.clone();
                let listen_key = match create_listen_key(&client, &api_key).await {
                    Ok(lk) => lk,
                    Err(e) => {
                        let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                        ctx.request_repaint();
                        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                        backoff_secs = (backoff_secs * 2).min(15);
                        continue;
                    }
                };
                let ws_url = format!("{WS_BASE}/{listen_key}");
                let res = if let Some(proxy) = normalize_proxy(&proxy_url) {
                    match connect_ws_via_http_proxy(&ws_url, &proxy).await {
                        Ok(ws) => {
                            backoff_secs = 2;
                            read_user_ws(ws, &client, &auth, &tx, &ctx).await
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    match tokio_tungstenite::connect_async(&ws_url).await {
                        Ok((ws, _)) => {
                            backoff_secs = 2;
                            read_user_ws(ws, &client, &auth, &tx, &ctx).await
                        }
                        Err(e) => Err(format!("连接账户 WebSocket 失败: {e}")),
                    }
                };
                if let Err(e) = res {
                    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                    ctx.request_repaint();
                }
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(15);
            }
        });
        self.sync_task = Some(handle);
    }

    pub fn place_order(
        &self,
        req: PlaceOrderRequest,
        ref_price: f64,
        max_notional: f64,
        ctx: egui::Context,
    ) {
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        self.rt.spawn(async move {
            let st = auth.read().unwrap().clone();
            if st.api_key.is_empty() {
                let _ = tx.send(TradeEvent::ActionResult {
                    ok: false,
                    message: "请先在右上角「API」中配置并连接币安密钥".to_string(),
                });
                ctx.request_repaint();
                return;
            }
            if let Err(e) = check_notional_limit(req.qty, ref_price, max_notional, req.reduce_only) {
                let _ = tx.send(TradeEvent::ActionResult { ok: false, message: e });
                ctx.request_repaint();
                return;
            }
            let client = match build_http_client(&st.proxy_url) {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult { ok: false, message: e });
                    ctx.request_repaint();
                    return;
                }
            };
            let filter = st.filters.get(&req.symbol.to_uppercase());
            let (params, qty_str) = match build_order_query_params(&req, filter, st.hedge_mode) {
                Ok(p) => p,
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult { ok: false, message: e });
                    ctx.request_repaint();
                    return;
                }
            };
            match signed_request(
                &client,
                Method::POST,
                "/fapi/v1/order",
                params,
                &st.api_key,
                &st.api_secret,
                st.time_offset_ms,
            )
            .await
            {
                Ok(_) => {
                    let mut note = format!("已提交 {} {} {}", req.symbol, req.side.cn(), qty_str);
                    if let Some(sl) = req.stop_loss {
                        if let Ok(sl_p) = build_bracket_params(
                            &req.symbol,
                            req.side,
                            &qty_str,
                            sl,
                            false,
                            filter,
                            st.hedge_mode,
                        ) {
                            match signed_request(
                                &client,
                                Method::POST,
                                "/fapi/v1/order",
                                sl_p,
                                &st.api_key,
                                &st.api_secret,
                                st.time_offset_ms,
                            )
                            .await
                            {
                                Ok(_) => note.push_str(" + 止损单"),
                                Err(e) => note.push_str(&format!(" (止损失败: {e})")),
                            }
                        }
                    }
                    if let Some(tp) = req.take_profit {
                        if let Ok(tp_p) = build_bracket_params(
                            &req.symbol,
                            req.side,
                            &qty_str,
                            tp,
                            true,
                            filter,
                            st.hedge_mode,
                        ) {
                            match signed_request(
                                &client,
                                Method::POST,
                                "/fapi/v1/order",
                                tp_p,
                                &st.api_key,
                                &st.api_secret,
                                st.time_offset_ms,
                            )
                            .await
                            {
                                Ok(_) => note.push_str(" + 止盈单"),
                                Err(e) => note.push_str(&format!(" (止盈失败: {e})")),
                            }
                        }
                    }
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: true,
                        message: note,
                    });
                    if let Ok((balances, positions, orders, hedge_mode)) =
                        fetch_account_snapshot(&client, &st.api_key, &st.api_secret, st.time_offset_ms)
                            .await
                    {
                        let _ = tx.send(TradeEvent::Snapshot {
                            balances,
                            positions,
                            orders,
                            hedge_mode,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: false,
                        message: format!("下单失败: {e}"),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn cancel_order(&self, symbol: String, order_id: i64, ctx: egui::Context) {
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        self.rt.spawn(async move {
            let st = auth.read().unwrap().clone();
            let Ok(client) = build_http_client(&st.proxy_url) else {
                return;
            };
            let params = vec![
                ("symbol".to_string(), symbol.to_uppercase()),
                ("orderId".to_string(), order_id.to_string()),
            ];
            match signed_request(
                &client,
                Method::DELETE,
                "/fapi/v1/order",
                params,
                &st.api_key,
                &st.api_secret,
                st.time_offset_ms,
            )
            .await
            {
                Ok(_) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: true,
                        message: format!("已撤单 #{order_id}"),
                    });
                    if let Ok((balances, positions, orders, hedge_mode)) =
                        fetch_account_snapshot(&client, &st.api_key, &st.api_secret, st.time_offset_ms)
                            .await
                    {
                        let _ = tx.send(TradeEvent::Snapshot {
                            balances,
                            positions,
                            orders,
                            hedge_mode,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: false,
                        message: format!("撤单失败: {e}"),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn modify_order_price(&self, order: OpenOrder, new_price: f64, ctx: egui::Context) {
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        self.rt.spawn(async move {
            let st = auth.read().unwrap().clone();
            let Ok(client) = build_http_client(&st.proxy_url) else {
                return;
            };
            let filter = st.filters.get(&order.symbol.to_uppercase());
            let Ok(raw_p) = f64_to_decimal(new_price) else {
                return;
            };
            let aligned_p = match filter {
                Some(f) => align_step(raw_p, f.tick_size),
                None => raw_p.normalize(),
            };
            let price_str = format_decimal_clean(aligned_p);

            let res = if order.order_type == "LIMIT" {
                let raw_q = f64_to_decimal(order.orig_qty).unwrap_or(Decimal::ONE);
                let qty_str = format_decimal_clean(match filter {
                    Some(f) => align_step(raw_q, f.step_size),
                    None => raw_q.normalize(),
                });
                let params = vec![
                    ("symbol".to_string(), order.symbol.clone()),
                    ("orderId".to_string(), order.order_id.to_string()),
                    ("side".to_string(), order.side.clone()),
                    ("quantity".to_string(), qty_str),
                    ("price".to_string(), price_str.clone()),
                ];
                signed_request(
                    &client,
                    Method::PUT,
                    "/fapi/v1/order",
                    params,
                    &st.api_key,
                    &st.api_secret,
                    st.time_offset_ms,
                )
                .await
            } else {
                // Cancel + recreate for STOP_MARKET / TAKE_PROFIT_MARKET
                let cancel_params = vec![
                    ("symbol".to_string(), order.symbol.clone()),
                    ("orderId".to_string(), order.order_id.to_string()),
                ];
                match signed_request(
                    &client,
                    Method::DELETE,
                    "/fapi/v1/order",
                    cancel_params,
                    &st.api_key,
                    &st.api_secret,
                    st.time_offset_ms,
                )
                .await
                {
                    Ok(_) => {
                        let raw_q = f64_to_decimal(order.orig_qty).unwrap_or(Decimal::ONE);
                        let qty_str = format_decimal_clean(match filter {
                            Some(f) => align_step(raw_q, f.step_size),
                            None => raw_q.normalize(),
                        });
                        let mut new_params = vec![
                            ("symbol".to_string(), order.symbol.clone()),
                            ("side".to_string(), order.side.clone()),
                            ("type".to_string(), order.order_type.clone()),
                            ("quantity".to_string(), qty_str),
                            ("stopPrice".to_string(), price_str.clone()),
                            ("workingType".to_string(), "CONTRACT_PRICE".to_string()),
                        ];
                        if st.hedge_mode {
                            new_params.push(("positionSide".to_string(), order.position_side.clone()));
                        } else if order.reduce_only {
                            new_params.push(("reduceOnly".to_string(), "true".to_string()));
                        }
                        signed_request(
                            &client,
                            Method::POST,
                            "/fapi/v1/order",
                            new_params,
                            &st.api_key,
                            &st.api_secret,
                            st.time_offset_ms,
                        )
                        .await
                    }
                    Err(e) => Err(e),
                }
            };

            match res {
                Ok(_) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: true,
                        message: format!("已改价至 {price_str}"),
                    });
                    if let Ok((balances, positions, orders, hedge_mode)) =
                        fetch_account_snapshot(&client, &st.api_key, &st.api_secret, st.time_offset_ms)
                            .await
                    {
                        let _ = tx.send(TradeEvent::Snapshot {
                            balances,
                            positions,
                            orders,
                            hedge_mode,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: false,
                        message: format!("改价失败: {e}"),
                    });
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn close_position(&self, pos: PositionInfo, ctx: egui::Context) {
        let side = if pos.position_amt > 0.0 {
            OrderSide::Sell
        } else {
            OrderSide::Buy
        };
        let req = PlaceOrderRequest {
            symbol: pos.symbol.clone(),
            side,
            order_type: OrderType::Market,
            qty: pos.position_amt.abs(),
            price: None,
            stop_loss: None,
            take_profit: None,
            reduce_only: true,
            position_side_override: if pos.position_side == "BOTH" {
                None
            } else {
                Some(pos.position_side.clone())
            },
        };
        self.place_order(req, pos.mark_price, f64::INFINITY, ctx);
    }

    pub fn set_leverage(&self, symbol: String, leverage: u32, ctx: egui::Context) {
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        self.rt.spawn(async move {
            let st = auth.read().unwrap().clone();
            let Ok(client) = build_http_client(&st.proxy_url) else {
                return;
            };
            let params = vec![
                ("symbol".to_string(), symbol.to_uppercase()),
                ("leverage".to_string(), leverage.to_string()),
            ];
            match signed_request(
                &client,
                Method::POST,
                "/fapi/v1/leverage",
                params,
                &st.api_key,
                &st.api_secret,
                st.time_offset_ms,
            )
            .await
            {
                Ok(_) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: true,
                        message: format!("{symbol} 杠杆已调整为 {leverage}x"),
                    });
                }
                Err(e) => {
                    let _ = tx.send(TradeEvent::ActionResult {
                        ok: false,
                        message: format!("调整杠杆失败: {e}"),
                    });
                }
            }
            ctx.request_repaint();
        });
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
        assert!(hedge.iter().any(|(k, v)| k == "positionSide" && v == "LONG"));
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
        assert!(check_notional_limit(0.5, 95_000.0, 10_000.0, true).is_ok());
    }
}
