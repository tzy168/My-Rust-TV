pub mod protocol;
pub use protocol::*;

use crate::binance::{
    build_http_client, connect_ws_via_http_proxy, normalize_proxy, REST_BASE, WS_BASE,
};
use chrono::Utc;
use futures_util::StreamExt;
use reqwest::Method;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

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
    let (k, s) = (api_key.trim(), api_secret.trim());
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
    for key in [KEYRING_API_KEY, KEYRING_API_SECRET] {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
            let _ = entry.delete_credential();
        }
    }
    Ok(())
}

#[derive(Default, Clone)]
struct TradingAuthState {
    api_key: String,
    api_secret: String,
    proxy_url: String,
    client: Option<reqwest::Client>,
    time_offset_ms: i64,
    hedge_mode: bool,
    filters: Arc<HashMap<String, SymbolFilter>>,
}

impl TradingAuthState {
    fn http_client(&self) -> Result<reqwest::Client, String> {
        match &self.client {
            Some(c) => Ok(c.clone()),
            None => build_http_client(&self.proxy_url),
        }
    }

    async fn signed_request(
        &self,
        client: &reqwest::Client,
        method: Method,
        path: &str,
        params: &[(String, String)],
    ) -> Result<String, String> {
        let ts = Utc::now().timestamp_millis() + self.time_offset_ms;
        let mut query = String::with_capacity(params.len() * 24 + 40);
        for (k, v) in params {
            if !query.is_empty() {
                query.push('&');
            }
            let _ = write!(query, "{k}={v}");
        }
        if !query.is_empty() {
            query.push('&');
        }
        let _ = write!(query, "recvWindow=5000&timestamp={ts}");
        let sig = sign_query(&query, &self.api_secret);
        let url = format!("{REST_BASE}{path}?{query}&signature={sig}");
        let resp = client
            .request(method, &url)
            .header("X-MBX-APIKEY", &self.api_key)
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
}

fn read_auth(auth: &RwLock<TradingAuthState>) -> TradingAuthState {
    auth.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn with_auth_write(auth: &RwLock<TradingAuthState>, f: impl FnOnce(&mut TradingAuthState)) {
    let mut guard = auth.write().unwrap_or_else(|e| e.into_inner());
    f(&mut guard);
}

fn send_action(tx: &Sender<TradeEvent>, ctx: &egui::Context, ok: bool, message: String) {
    if !ok {
        crate::log_warn!("交易操作失败: {message}");
    }
    let _ = tx.send(TradeEvent::ActionResult { ok, message });
    ctx.request_repaint();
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
    st: &TradingAuthState,
) -> Result<(Vec<AccountBalance>, Vec<PositionInfo>, Vec<OpenOrder>, bool), String> {
    let (dual_body, bal_body, pos_body, ord_body) = tokio::try_join!(
        st.signed_request(client, Method::GET, "/fapi/v1/positionSide/dual", &[]),
        st.signed_request(client, Method::GET, "/fapi/v3/balance", &[]),
        st.signed_request(client, Method::GET, "/fapi/v3/positionRisk", &[]),
        st.signed_request(client, Method::GET, "/fapi/v1/openOrders", &[]),
    )?;
    let hedge_mode = serde_json::from_str::<serde_json::Value>(&dual_body)
        .ok()
        .and_then(|v| v.get("dualSidePosition")?.as_bool())
        .unwrap_or(false);

    Ok((
        parse_balances(&bal_body)?,
        parse_positions(&pos_body)?,
        parse_open_orders(&ord_body)?,
        hedge_mode,
    ))
}

async fn refresh_snapshot(
    client: &reqwest::Client,
    st: &TradingAuthState,
    tx: &Sender<TradeEvent>,
    ctx: &egui::Context,
) {
    match fetch_account_snapshot(client, st).await {
        Ok((balances, positions, orders, hedge_mode)) => {
            let _ = tx.send(TradeEvent::Snapshot {
                balances,
                positions,
                orders,
                hedge_mode,
            });
            ctx.request_repaint();
        }
        Err(e) => crate::log_warn!("刷新账户快照失败: {e}"),
    }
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
    if let Err(e) = client
        .put(format!("{REST_BASE}/fapi/v1/listenKey"))
        .header("X-MBX-APIKEY", api_key)
        .send()
        .await
    {
        crate::log_warn!("listenKey 保活失败: {e}");
    }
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
                let api_key = read_auth(auth).api_key;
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
                                        let st = read_auth(auth);
                                        refresh_snapshot(client, &st, tx, ctx).await;
                                    }
                                }
                                UserWsDelta::AccountUpdate => {
                                    let st = read_auth(auth);
                                    refresh_snapshot(client, &st, tx, ctx).await;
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
        with_auth_write(&self.auth, |st| {
            st.api_key.clear();
            st.api_secret.clear();
            st.client = None;
        });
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
        with_auth_write(&self.auth, |st| {
            st.api_key = api_key.trim().to_string();
            st.api_secret = api_secret.trim().to_string();
            st.proxy_url = proxy_url.clone();
            st.client = None;
        });
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Connecting));
        ctx.request_repaint();

        let handle = self.rt.spawn(async move {
            let client = match build_http_client(&proxy_url) {
                Ok(c) => c,
                Err(e) => {
                    crate::log_warn!("实盘 HTTP 客户端初始化失败: {e}");
                    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                    ctx.request_repaint();
                    return;
                }
            };
            with_auth_write(&auth, |st| st.client = Some(client.clone()));

            let (offset, filters_opt) = tokio::join!(sync_server_time(&client), async {
                let resp = client
                    .get(format!("{REST_BASE}/fapi/v1/exchangeInfo"))
                    .send()
                    .await
                    .ok()?;
                let body = resp.text().await.ok()?;
                parse_exchange_info(&body).ok()
            });
            with_auth_write(&auth, |st| {
                st.time_offset_ms = offset;
                if let Some(filters) = filters_opt {
                    st.filters = Arc::new(filters);
                }
            });

            let st = read_auth(&auth);
            match fetch_account_snapshot(&client, &st).await {
                Ok((balances, positions, orders, hedge_mode)) => {
                    with_auth_write(&auth, |s| s.hedge_mode = hedge_mode);
                    let _ = tx.send(TradeEvent::Snapshot {
                        balances,
                        positions,
                        orders,
                        hedge_mode,
                    });
                    ctx.request_repaint();
                }
                Err(e) => {
                    crate::log_warn!("拉取初始账户快照失败: {e}");
                    let _ = tx.send(TradeEvent::Status(TradeConnectionStatus::Error(e)));
                    ctx.request_repaint();
                    return;
                }
            }

            let mut backoff_secs = 2u64;
            loop {
                let api_key = read_auth(&auth).api_key;
                let listen_key = match create_listen_key(&client, &api_key).await {
                    Ok(lk) => lk,
                    Err(e) => {
                        crate::log_warn!("创建 listenKey 失败: {e}");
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
                    crate::log_warn!("账户 WS 断开: {e}");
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
        let (tx, auth) = (self.tx.clone(), self.auth.clone());
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                send_action(
                    &tx,
                    &ctx,
                    false,
                    "请先在右上角「API」中配置并连接币安密钥".to_string(),
                );
                return;
            }
            if let Err(e) = check_notional_limit(req.qty, ref_price, max_notional, req.reduce_only)
            {
                send_action(&tx, &ctx, false, e);
                return;
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, &ctx, false, e),
            };
            let filter = st.filters.get(&req.symbol.to_uppercase());
            let (params, qty_str) = match build_order_query_params(&req, filter, st.hedge_mode) {
                Ok(p) => p,
                Err(e) => return send_action(&tx, &ctx, false, e),
            };
            match st
                .signed_request(&client, Method::POST, "/fapi/v1/order", &params)
                .await
            {
                Ok(_) => {
                    let mut note = format!("已提交 {} {} {}", req.symbol, req.side.cn(), qty_str);
                    for (price_opt, is_tp, label) in [
                        (req.stop_loss, false, "止损"),
                        (req.take_profit, true, "止盈"),
                    ] {
                        if let Some(trigger) = price_opt {
                            match build_bracket_params(
                                &req.symbol,
                                req.side,
                                &qty_str,
                                trigger,
                                is_tp,
                                filter,
                                st.hedge_mode,
                            ) {
                                Ok(p) => match st
                                    .signed_request(&client, Method::POST, "/fapi/v1/order", &p)
                                    .await
                                {
                                    Ok(_) => note.push_str(&format!(" + {label}单")),
                                    Err(e) => note.push_str(&format!(" ({label}失败: {e})")),
                                },
                                Err(e) => note.push_str(&format!(" ({label}无效: {e})")),
                            }
                        }
                    }
                    crate::log_info!("{note}");
                    send_action(&tx, &ctx, true, note);
                    refresh_snapshot(&client, &st, &tx, &ctx).await;
                }
                Err(e) => send_action(&tx, &ctx, false, format!("下单失败: {e}")),
            }
        });
    }

    pub fn cancel_order(&self, symbol: String, order_id: i64, ctx: egui::Context) {
        let (tx, auth) = (self.tx.clone(), self.auth.clone());
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, &ctx, false, format!("撤单失败: {e}")),
            };
            let params = [
                ("symbol".to_string(), symbol.to_uppercase()),
                ("orderId".to_string(), order_id.to_string()),
            ];
            match st
                .signed_request(&client, Method::DELETE, "/fapi/v1/order", &params)
                .await
            {
                Ok(_) => {
                    send_action(&tx, &ctx, true, format!("已撤单 #{order_id}"));
                    refresh_snapshot(&client, &st, &tx, &ctx).await;
                }
                Err(e) => send_action(&tx, &ctx, false, format!("撤单失败: {e}")),
            }
        });
    }

    pub fn modify_order_price(&self, order: OpenOrder, new_price: f64, ctx: egui::Context) {
        let (tx, auth) = (self.tx.clone(), self.auth.clone());
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, &ctx, false, format!("改价失败: {e}")),
            };
            let filter = st.filters.get(&order.symbol.to_uppercase());
            let raw_p = match f64_to_decimal(new_price) {
                Ok(p) => p,
                Err(e) => return send_action(&tx, &ctx, false, format!("改价失败: {e}")),
            };
            let price_str = format_decimal_clean(align_opt(raw_p, filter.map(|f| f.tick_size)));
            let qty_str = format_decimal_clean(align_opt(
                f64_to_decimal(order.orig_qty).unwrap_or(Decimal::ONE),
                filter.map(|f| f.step_size),
            ));

            if order.order_type == "LIMIT" {
                let params = [
                    ("symbol".to_string(), order.symbol.clone()),
                    ("orderId".to_string(), order.order_id.to_string()),
                    ("side".to_string(), order.side.clone()),
                    ("quantity".to_string(), qty_str),
                    ("price".to_string(), price_str.clone()),
                ];
                match st
                    .signed_request(&client, Method::PUT, "/fapi/v1/order", &params)
                    .await
                {
                    Ok(_) => {
                        send_action(&tx, &ctx, true, format!("已改价至 {price_str}"));
                        refresh_snapshot(&client, &st, &tx, &ctx).await;
                    }
                    Err(e) => send_action(&tx, &ctx, false, format!("改价失败: {e}")),
                }
            } else {
                // Cancel + recreate for STOP_MARKET / TAKE_PROFIT_MARKET
                let cancel_params = [
                    ("symbol".to_string(), order.symbol.clone()),
                    ("orderId".to_string(), order.order_id.to_string()),
                ];
                if let Err(e) = st
                    .signed_request(&client, Method::DELETE, "/fapi/v1/order", &cancel_params)
                    .await
                {
                    send_action(&tx, &ctx, false, format!("改价(撤旧单)失败: {e}"));
                    return;
                }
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
                match st
                    .signed_request(&client, Method::POST, "/fapi/v1/order", &new_params)
                    .await
                {
                    Ok(_) => send_action(&tx, &ctx, true, format!("已改价至 {price_str}")),
                    Err(e) => send_action(
                        &tx,
                        &ctx,
                        false,
                        format!("警告：原条件单已撤销，但新单提交失败（请立即检查止损/止盈）: {e}"),
                    ),
                }
                refresh_snapshot(&client, &st, &tx, &ctx).await;
            }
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
            position_side_override: (pos.position_side != "BOTH")
                .then(|| pos.position_side.clone()),
        };
        self.place_order(req, pos.mark_price, f64::INFINITY, ctx);
    }

    pub fn set_leverage(&self, symbol: String, leverage: u32, ctx: egui::Context) {
        let (tx, auth) = (self.tx.clone(), self.auth.clone());
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, &ctx, false, format!("调整杠杆失败: {e}")),
            };
            let params = [
                ("symbol".to_string(), symbol.to_uppercase()),
                ("leverage".to_string(), leverage.to_string()),
            ];
            match st
                .signed_request(&client, Method::POST, "/fapi/v1/leverage", &params)
                .await
            {
                Ok(_) => send_action(
                    &tx,
                    &ctx,
                    true,
                    format!("{symbol} 杠杆已调整为 {leverage}x"),
                ),
                Err(e) => send_action(&tx, &ctx, false, format!("调整杠杆失败: {e}")),
            }
        });
    }
}
