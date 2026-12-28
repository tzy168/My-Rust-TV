pub mod protocol;
pub use protocol::*;

use crate::binance::{
    build_http_client, connect_ws_via_http_proxy, normalize_proxy, PRIVATE_WS_BASE, REST_BASE,
};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use reqwest::Method;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

const NOT_CONNECTED_MSG: &str = "请先在「设置 → 实盘 API 与风控」中配置并连接币安密钥";
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const USER_WS_PING_INTERVAL: Duration = Duration::from_secs(30);
const USER_WS_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

#[cfg(not(target_os = "android"))]
const KEYRING_SERVICE: &str = "My-Rust-TV";
#[cfg(not(target_os = "android"))]
const KEYRING_API_KEY: &str = "binance_api_key";
#[cfg(not(target_os = "android"))]
const KEYRING_API_SECRET: &str = "binance_api_secret";

#[cfg(not(target_os = "android"))]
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

#[cfg(not(target_os = "android"))]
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

#[cfg(not(target_os = "android"))]
pub fn delete_credentials() -> Result<(), String> {
    for key in [KEYRING_API_KEY, KEYRING_API_SECRET] {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, key) {
            let _ = entry.delete_credential();
        }
    }
    Ok(())
}

#[cfg(any(target_os = "android", test))]
mod sealed_store {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    type HmacSha256 = Hmac<Sha256>;
    const MAGIC: &[u8; 4] = b"MTV1";

    fn keystream_block(master_key: &[u8; 32], nonce: &[u8; 16], counter: u32) -> [u8; 32] {
        let mut mac = HmacSha256::new_from_slice(master_key).expect("HMAC accepts any key length");
        mac.update(b"enc");
        mac.update(nonce);
        mac.update(&counter.to_be_bytes());
        let out = mac.finalize().into_bytes();
        let mut block = [0u8; 32];
        block.copy_from_slice(&out);
        block
    }

    fn compute_tag(master_key: &[u8; 32], nonce: &[u8; 16], ciphertext: &[u8]) -> [u8; 32] {
        let mut mac = HmacSha256::new_from_slice(master_key).expect("HMAC accepts any key length");
        mac.update(b"mac");
        mac.update(MAGIC);
        mac.update(nonce);
        mac.update(ciphertext);
        let out = mac.finalize().into_bytes();
        let mut tag = [0u8; 32];
        tag.copy_from_slice(&out);
        tag
    }

    pub(super) fn seal(master_key: &[u8; 32], nonce: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
        let mut ct = Vec::with_capacity(plaintext.len());
        for (i, chunk) in plaintext.chunks(32).enumerate() {
            let ks = keystream_block(master_key, nonce, i as u32);
            for (b, k) in chunk.iter().zip(ks.iter()) {
                ct.push(b ^ k);
            }
        }
        let tag = compute_tag(master_key, nonce, &ct);
        let mut out = Vec::with_capacity(4 + 16 + ct.len() + 32);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(nonce);
        out.extend_from_slice(&ct);
        out.extend_from_slice(&tag);
        out
    }

    pub(super) fn open(master_key: &[u8; 32], blob: &[u8]) -> Option<Vec<u8>> {
        if blob.len() < 4 + 16 + 32 || &blob[..4] != MAGIC {
            return None;
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&blob[4..20]);
        let ct = &blob[20..blob.len() - 32];
        let tag = &blob[blob.len() - 32..];
        let expected = compute_tag(master_key, &nonce, ct);
        let mut diff = 0u8;
        for (a, b) in tag.iter().zip(expected.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return None;
        }
        let mut pt = Vec::with_capacity(ct.len());
        for (i, chunk) in ct.chunks(32).enumerate() {
            let ks = keystream_block(master_key, &nonce, i as u32);
            for (b, k) in chunk.iter().zip(ks.iter()) {
                pt.push(b ^ k);
            }
        }
        Some(pt)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn seal_open_roundtrip_and_tamper_detect() {
            let key = [0x42u8; 32];
            let nonce = [0x11u8; 16];
            let pt = br#"{"api_key":"abc","api_secret":"xyz1234567890"}"#;
            let blob = seal(&key, &nonce, pt);
            assert_eq!(open(&key, &blob).as_deref(), Some(pt.as_slice()));
            let mut tampered = blob.clone();
            tampered[25] ^= 0x01;
            assert!(open(&key, &tampered).is_none());
        }
    }
}

#[cfg(target_os = "android")]
mod android_creds {
    use super::sealed_store;
    use std::fs::{self, OpenOptions};
    use std::io::{Read, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    fn key_path() -> PathBuf {
        crate::model::app_data_dir().join(".cred_key")
    }

    fn cred_path() -> PathBuf {
        crate::model::app_data_dir().join("credentials.enc")
    }

    fn read_random_bytes<const N: usize>() -> Result<[u8; N], String> {
        let mut buf = [0u8; N];
        let mut f =
            fs::File::open("/dev/urandom").map_err(|e| format!("读取系统随机数失败: {e}"))?;
        f.read_exact(&mut buf)
            .map_err(|e| format!("读取随机数不足: {e}"))?;
        Ok(buf)
    }

    fn write_private_file(path: &Path, data: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建凭据目录失败: {e}"))?;
        }
        let tmp = path.with_extension("tmp");
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| format!("创建凭据文件失败: {e}"))?;
        f.write_all(data)
            .map_err(|e| format!("写入凭据文件失败: {e}"))?;
        f.sync_all().ok();
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("保存凭据文件失败: {e}")
        })
    }

    fn load_or_create_master_key() -> Result<[u8; 32], String> {
        let path = key_path();
        if let Ok(bytes) = fs::read(&path) {
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
        let key = read_random_bytes::<32>()?;
        write_private_file(&path, &key)?;
        Ok(key)
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct StoredCreds {
        api_key: String,
        api_secret: String,
    }

    pub fn load() -> Option<(String, String)> {
        let key_bytes = fs::read(key_path()).ok()?;
        if key_bytes.len() != 32 {
            return None;
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&key_bytes);
        let blob = fs::read(cred_path()).ok()?;
        let pt = sealed_store::open(&key, &blob)?;
        let creds: StoredCreds = serde_json::from_slice(&pt).ok()?;
        if creds.api_key.trim().is_empty() || creds.api_secret.trim().is_empty() {
            None
        } else {
            Some((creds.api_key, creds.api_secret))
        }
    }

    pub fn save(api_key: &str, api_secret: &str) -> Result<(), String> {
        let (k, s) = (api_key.trim(), api_secret.trim());
        if k.is_empty() || s.is_empty() {
            return Err("API Key 和 Secret 不能为空".to_string());
        }
        let key = load_or_create_master_key()?;
        let nonce = read_random_bytes::<16>()?;
        let payload = serde_json::to_vec(&StoredCreds {
            api_key: k.to_string(),
            api_secret: s.to_string(),
        })
        .map_err(|e| format!("序列化凭据失败: {e}"))?;
        let blob = sealed_store::seal(&key, &nonce, &payload);
        write_private_file(&cred_path(), &blob)
    }

    pub fn delete() -> Result<(), String> {
        let _ = fs::remove_file(cred_path());
        Ok(())
    }
}

#[cfg(target_os = "android")]
pub fn load_credentials() -> Option<(String, String)> {
    android_creds::load()
}

#[cfg(target_os = "android")]
pub fn save_credentials(api_key: &str, api_secret: &str) -> Result<(), String> {
    android_creds::save(api_key, api_secret)
}

#[cfg(target_os = "android")]
pub fn delete_credentials() -> Result<(), String> {
    android_creds::delete()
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

fn send_event(
    tx: &Sender<(u64, TradeEvent)>,
    session_id: u64,
    ev: TradeEvent,
    ctx: &egui::Context,
) {
    let _ = tx.send((session_id, ev));
    ctx.request_repaint();
}

fn send_action(
    tx: &Sender<(u64, TradeEvent)>,
    session_id: u64,
    ctx: &egui::Context,
    ok: bool,
    message: String,
) {
    if !ok {
        crate::log_warn!("交易操作失败: {message}");
    }
    send_event(
        tx,
        session_id,
        TradeEvent::ActionResult { ok, message },
        ctx,
    );
}

pub(crate) async fn sync_server_time(client: &reqwest::Client) -> i64 {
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
    auth: &Arc<RwLock<TradingAuthState>>,
    tx: &Sender<(u64, TradeEvent)>,
    session_id: u64,
    ctx: &egui::Context,
) {
    let st = read_auth(auth);
    if st.api_key.is_empty() {
        return;
    }
    match fetch_account_snapshot(client, &st).await {
        Ok((balances, positions, orders, hedge_mode)) => {
            with_auth_write(auth, |s| s.hedge_mode = hedge_mode);
            send_event(
                tx,
                session_id,
                TradeEvent::Snapshot {
                    balances,
                    positions,
                    orders,
                    hedge_mode,
                },
                ctx,
            );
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

async fn keepalive_listen_key(client: &reqwest::Client, api_key: &str) -> Result<(), String> {
    let resp = client
        .put(format!("{REST_BASE}/fapi/v1/listenKey"))
        .header("X-MBX-APIKEY", api_key)
        .send()
        .await
        .map_err(|e| format!("listenKey 保活请求失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("listenKey 保活失败 ({status}): {body}"));
    }
    Ok(())
}

async fn read_user_ws<S>(
    mut ws: WebSocketStream<S>,
    client: &reqwest::Client,
    auth: &Arc<RwLock<TradingAuthState>>,
    tx: &Sender<(u64, TradeEvent)>,
    session_id: u64,
    ctx: &egui::Context,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    send_event(
        tx,
        session_id,
        TradeEvent::Status(TradeConnectionStatus::Synced),
        ctx,
    );

    let mut keepalive = tokio::time::interval(Duration::from_secs(30 * 60));
    keepalive.tick().await;
    let mut ping_iv = tokio::time::interval(USER_WS_PING_INTERVAL);
    ping_iv.tick().await;
    let mut last_rx = tokio::time::Instant::now();

    loop {
        tokio::select! {
            _ = keepalive.tick() => {
                let api_key = read_auth(auth).api_key;
                keepalive_listen_key(client, &api_key).await?;
            }
            _ = ping_iv.tick() => {
                if last_rx.elapsed() >= USER_WS_IDLE_TIMEOUT {
                    return Err("账户 WebSocket 心跳超时".to_string());
                }
                if let Err(e) = ws.send(Message::Ping(Vec::new())).await {
                    return Err(format!("发送账户 WS 心跳失败: {e}"));
                }
            }
            msg = ws.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        last_rx = tokio::time::Instant::now();
                        if let Some(delta) = parse_user_ws_message(&text) {
                            match delta {
                                UserWsDelta::OrderUpdate { order, is_open, need_position_refresh } => {
                                    send_event(tx, session_id, TradeEvent::OrderUpdated { order, is_open }, ctx);
                                    if need_position_refresh {
                                        refresh_snapshot(client, auth, tx, session_id, ctx).await;
                                    }
                                }
                                UserWsDelta::AccountUpdate | UserWsDelta::AccountConfigUpdate => {
                                    refresh_snapshot(client, auth, tx, session_id, ctx).await;
                                }
                                UserWsDelta::ListenKeyExpired => {
                                    return Err("listenKey 已过期，正在重建连接".to_string());
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => {
                        last_rx = tokio::time::Instant::now();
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
    tx: Sender<(u64, TradeEvent)>,
    rx: Receiver<(u64, TradeEvent)>,
    sync_task: Option<JoinHandle<()>>,
    auth: Arc<RwLock<TradingAuthState>>,
    session_id: u64,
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
            session_id: 0,
        }
    }

    pub fn try_recv(&self) -> Option<TradeEvent> {
        while let Ok((sid, ev)) = self.rx.try_recv() {
            if sid == self.session_id {
                return Some(ev);
            }
        }
        None
    }

    pub fn disconnect(&mut self) {
        if let Some(h) = self.sync_task.take() {
            h.abort();
        }
        self.session_id += 1;
        with_auth_write(&self.auth, |st| {
            st.api_key.clear();
            st.api_secret.clear();
            st.client = None;
        });
        let _ = self.tx.send((
            self.session_id,
            TradeEvent::Status(TradeConnectionStatus::Disconnected),
        ));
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
        self.session_id += 1;
        let sid = self.session_id;
        with_auth_write(&self.auth, |st| {
            st.api_key = api_key.trim().to_string();
            st.api_secret = api_secret.trim().to_string();
            st.proxy_url = proxy_url.clone();
            st.client = None;
        });
        let tx = self.tx.clone();
        let auth = self.auth.clone();
        send_event(
            &tx,
            sid,
            TradeEvent::Status(TradeConnectionStatus::Connecting),
            &ctx,
        );

        let handle = self.rt.spawn(async move {
            let client = match build_http_client(&proxy_url) {
                Ok(c) => c,
                Err(e) => {
                    crate::log_warn!("实盘 HTTP 客户端初始化失败: {e}");
                    send_event(
                        &tx,
                        sid,
                        TradeEvent::Status(TradeConnectionStatus::Error(e)),
                        &ctx,
                    );
                    return;
                }
            };
            with_auth_write(&auth, |st| st.client = Some(client.clone()));

            let mut backoff_secs = 2u64;
            loop {
                let need_filters = read_auth(&auth).filters.is_empty();
                let (offset, filters_opt) = tokio::join!(sync_server_time(&client), async {
                    if !need_filters {
                        return None;
                    }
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
                        send_event(
                            &tx,
                            sid,
                            TradeEvent::Snapshot {
                                balances,
                                positions,
                                orders,
                                hedge_mode,
                            },
                            &ctx,
                        );
                    }
                    Err(e) => {
                        crate::log_warn!("拉取账户快照失败: {e}");
                        send_event(
                            &tx,
                            sid,
                            TradeEvent::Status(TradeConnectionStatus::Error(e)),
                            &ctx,
                        );
                        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                        backoff_secs = (backoff_secs * 2).min(15);
                        continue;
                    }
                }

                let api_key = read_auth(&auth).api_key;
                let listen_key = match create_listen_key(&client, &api_key).await {
                    Ok(lk) => lk,
                    Err(e) => {
                        crate::log_warn!("创建 listenKey 失败: {e}");
                        send_event(
                            &tx,
                            sid,
                            TradeEvent::Status(TradeConnectionStatus::Error(e)),
                            &ctx,
                        );
                        tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                        backoff_secs = (backoff_secs * 2).min(15);
                        continue;
                    }
                };
                let ws_url = format!("{PRIVATE_WS_BASE}/{listen_key}");
                let res = if let Some(proxy) = normalize_proxy(&proxy_url) {
                    match connect_ws_via_http_proxy(&ws_url, &proxy).await {
                        Ok(ws) => {
                            backoff_secs = 2;
                            read_user_ws(ws, &client, &auth, &tx, sid, &ctx).await
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    match tokio::time::timeout(
                        WS_CONNECT_TIMEOUT,
                        tokio_tungstenite::connect_async(&ws_url),
                    )
                    .await
                    {
                        Ok(Ok((ws, _))) => {
                            backoff_secs = 2;
                            read_user_ws(ws, &client, &auth, &tx, sid, &ctx).await
                        }
                        Ok(Err(e)) => Err(format!("连接账户 WebSocket 失败: {e}")),
                        Err(_) => Err("连接账户 WebSocket 超时".to_string()),
                    }
                };
                if let Err(e) = res {
                    crate::log_warn!("账户 WS 断开: {e}");
                    send_event(
                        &tx,
                        sid,
                        TradeEvent::Status(TradeConnectionStatus::Error(e)),
                        &ctx,
                    );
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
        let (tx, auth, sid) = (self.tx.clone(), self.auth.clone(), self.session_id);
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                return send_action(&tx, sid, &ctx, false, NOT_CONNECTED_MSG.to_string());
            }
            if let Err(e) = check_notional_limit(req.qty, ref_price, max_notional, req.reduce_only)
            {
                return send_action(&tx, sid, &ctx, false, e);
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, sid, &ctx, false, e),
            };
            let filter = st.filters.get(&req.symbol.to_uppercase());
            let (params, qty_str) = match build_order_query_params(&req, filter, st.hedge_mode) {
                Ok(p) => p,
                Err(e) => return send_action(&tx, sid, &ctx, false, e),
            };
            if let Ok(aligned_qty) = Decimal::from_str(&qty_str) {
                if let Err(e) = check_min_notional(aligned_qty, ref_price, filter, req.reduce_only)
                {
                    return send_action(&tx, sid, &ctx, false, e);
                }
            }
            match st
                .signed_request(&client, Method::POST, "/fapi/v1/order", &params)
                .await
            {
                Ok(body) => {
                    let order_status = serde_json::from_str::<serde_json::Value>(&body)
                        .ok()
                        .and_then(|v| v.get("status")?.as_str().map(str::to_string))
                        .unwrap_or_default();
                    let has_brackets = req.stop_loss.is_some() || req.take_profit.is_some();
                    let filled_now =
                        req.order_type == OrderType::Market || order_status == "FILLED";
                    let mut note = format!("已提交 {} {} {}", req.symbol, req.side.cn(), qty_str);

                    if has_brackets && !filled_now {
                        note.push_str("（限价单未立即成交，成交后可在持仓中一键设置止盈止损）");
                    } else {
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
                    }
                    crate::log_info!("{note}");
                    send_action(&tx, sid, &ctx, true, note);
                    refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
                }
                Err(e) => send_action(&tx, sid, &ctx, false, format!("下单失败: {e}")),
            }
        });
    }

    pub fn cancel_order(&self, symbol: String, order_id: i64, ctx: egui::Context) {
        let (tx, auth, sid) = (self.tx.clone(), self.auth.clone(), self.session_id);
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                return send_action(&tx, sid, &ctx, false, NOT_CONNECTED_MSG.to_string());
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, sid, &ctx, false, format!("撤单失败: {e}")),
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
                    send_action(&tx, sid, &ctx, true, format!("已撤单 #{order_id}"));
                    refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
                }
                Err(e) => send_action(&tx, sid, &ctx, false, format!("撤单失败: {e}")),
            }
        });
    }

    pub fn modify_order_price(&self, order: OpenOrder, new_price: f64, ctx: egui::Context) {
        let (tx, auth, sid) = (self.tx.clone(), self.auth.clone(), self.session_id);
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                return send_action(&tx, sid, &ctx, false, NOT_CONNECTED_MSG.to_string());
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, sid, &ctx, false, format!("改价失败: {e}")),
            };
            let filter = st.filters.get(&order.symbol.to_uppercase());
            let tick = filter.map(|f| f.tick_size);
            let raw_p = match f64_to_decimal(new_price) {
                Ok(p) => p,
                Err(e) => return send_action(&tx, sid, &ctx, false, format!("改价失败: {e}")),
            };
            let price_dec = align_opt(raw_p, tick);
            if price_dec <= Decimal::ZERO {
                return send_action(
                    &tx,
                    sid,
                    &ctx,
                    false,
                    "改价失败: 价格必须大于 0".to_string(),
                );
            }
            let price_str = format_decimal_clean(price_dec);

            if order.order_type == "LIMIT" {
                let qty_str = format_decimal_clean(align_opt(
                    f64_to_decimal(order.orig_qty).unwrap_or(Decimal::ONE),
                    filter.map(|f| f.step_size),
                ));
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
                        send_action(&tx, sid, &ctx, true, format!("已改价至 {price_str}"));
                        refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
                    }
                    Err(e) => send_action(&tx, sid, &ctx, false, format!("改价失败: {e}")),
                }
                return;
            }

            let is_stop_market = matches!(
                order.order_type.as_str(),
                "STOP_MARKET" | "TAKE_PROFIT_MARKET"
            );
            let is_stop_limit = matches!(order.order_type.as_str(), "STOP" | "TAKE_PROFIT");
            if !is_stop_market && !is_stop_limit {
                return send_action(
                    &tx,
                    sid,
                    &ctx,
                    false,
                    format!("暂不支持拖拽修改 {} 类型订单", order.order_type),
                );
            }

            let working_type = if order.working_type.is_empty() {
                "CONTRACT_PRICE".to_string()
            } else {
                order.working_type.clone()
            };
            let mut new_params = vec![
                ("symbol".to_string(), order.symbol.clone()),
                ("side".to_string(), order.side.clone()),
                ("type".to_string(), order.order_type.clone()),
                ("workingType".to_string(), working_type),
            ];
            if is_stop_limit {
                let offset = if order.price > 0.0 && order.stop_price > 0.0 {
                    order.stop_price - order.price
                } else {
                    0.0
                };
                let new_stop = (new_price + offset).max(1e-9);
                let stop_dec = align_opt(f64_to_decimal(new_stop).unwrap_or(price_dec), tick);
                new_params.push(("price".to_string(), price_str.clone()));
                new_params.push(("stopPrice".to_string(), format_decimal_clean(stop_dec)));
                new_params.push(("timeInForce".to_string(), "GTC".to_string()));
            } else {
                new_params.push(("stopPrice".to_string(), price_str.clone()));
            }

            if order.close_position {
                new_params.push(("closePosition".to_string(), "true".to_string()));
                if st.hedge_mode {
                    new_params.push(("positionSide".to_string(), order.position_side.clone()));
                }
            } else {
                let rem = order.remaining_qty();
                let qty_dec = align_opt(
                    f64_to_decimal(rem).unwrap_or(Decimal::ZERO),
                    filter.map(|f| f.step_size),
                );
                if qty_dec <= Decimal::ZERO {
                    return send_action(
                        &tx,
                        sid,
                        &ctx,
                        false,
                        "改价失败: 原订单剩余数量为 0".to_string(),
                    );
                }
                new_params.push(("quantity".to_string(), format_decimal_clean(qty_dec)));
                if st.hedge_mode {
                    new_params.push(("positionSide".to_string(), order.position_side.clone()));
                } else if order.reduce_only {
                    new_params.push(("reduceOnly".to_string(), "true".to_string()));
                }
            }

            let cancel_params = [
                ("symbol".to_string(), order.symbol.clone()),
                ("orderId".to_string(), order.order_id.to_string()),
            ];
            if let Err(e) = st
                .signed_request(&client, Method::DELETE, "/fapi/v1/order", &cancel_params)
                .await
            {
                return send_action(&tx, sid, &ctx, false, format!("改价(撤旧单)失败: {e}"));
            }
            match st
                .signed_request(&client, Method::POST, "/fapi/v1/order", &new_params)
                .await
            {
                Ok(_) => send_action(&tx, sid, &ctx, true, format!("已改价至 {price_str}")),
                Err(e) => send_action(
                    &tx,
                    sid,
                    &ctx,
                    false,
                    format!("警告：原条件单已撤销，但新单提交失败（请立即检查止损/止盈）: {e}"),
                ),
            }
            refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
        });
    }

    pub fn set_position_tp_sl(
        &self,
        pos: PositionInfo,
        new_tp: Option<f64>,
        new_sl: Option<f64>,
        existing_tp: Option<OpenOrder>,
        existing_sl: Option<OpenOrder>,
        ctx: egui::Context,
    ) {
        let (tx, auth, sid) = (self.tx.clone(), self.auth.clone(), self.session_id);
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                return send_action(&tx, sid, &ctx, false, NOT_CONNECTED_MSG.to_string());
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => {
                    return send_action(&tx, sid, &ctx, false, format!("设置止盈止损失败: {e}"))
                }
            };
            let filter = st.filters.get(&pos.symbol.to_uppercase());
            let tick = filter.map(|f| f.tick_size);

            let mut notes = Vec::new();
            let mut all_ok = true;

            for (new_price_opt, existing_opt, is_tp, label) in [
                (new_tp, existing_tp, true, "止盈"),
                (new_sl, existing_sl, false, "止损"),
            ] {
                let aligned_new = match new_price_opt {
                    Some(p) => match f64_to_decimal(p) {
                        Ok(d) => {
                            let a = align_opt(d, tick);
                            if a <= Decimal::ZERO {
                                all_ok = false;
                                notes.push(format!("{label}价格无效"));
                                continue;
                            }
                            Some((p, format_decimal_clean(a)))
                        }
                        Err(e) => {
                            all_ok = false;
                            notes.push(format!("{label}价格无效: {e}"));
                            continue;
                        }
                    },
                    None => None,
                };

                // Skip unchanged TP/SL order
                if let (Some((_, ref new_str)), Some(ref old)) = (&aligned_new, &existing_opt) {
                    let old_aligned = f64_to_decimal(old.display_price())
                        .ok()
                        .map(|d| format_decimal_clean(align_opt(d, tick)));
                    if old_aligned.as_deref() == Some(new_str.as_str()) {
                        continue;
                    }
                }

                // Cancel previous order if present
                if let Some(old) = existing_opt {
                    let cancel_params = [
                        ("symbol".to_string(), old.symbol.clone()),
                        ("orderId".to_string(), old.order_id.to_string()),
                    ];
                    if let Err(e) = st
                        .signed_request(&client, Method::DELETE, "/fapi/v1/order", &cancel_params)
                        .await
                    {
                        all_ok = false;
                        notes.push(format!("撤销旧{label}单失败: {e}"));
                        continue;
                    }
                    if aligned_new.is_none() {
                        notes.push(format!("已取消{label}"));
                        continue;
                    }
                }

                if let Some((raw_p, _)) = aligned_new {
                    match build_position_tp_sl_params(&pos, raw_p, is_tp, filter, st.hedge_mode) {
                        Ok((params, price_str)) => match st
                            .signed_request(&client, Method::POST, "/fapi/v1/order", &params)
                            .await
                        {
                            Ok(_) => notes.push(format!("{label} {price_str}")),
                            Err(e) => {
                                all_ok = false;
                                notes.push(format!("设置{label}失败: {e}"));
                            }
                        },
                        Err(e) => {
                            all_ok = false;
                            notes.push(format!("{label}参数错误: {e}"));
                        }
                    }
                }
            }

            if notes.is_empty() {
                send_action(&tx, sid, &ctx, true, "止盈止损未发生变化".to_string());
            } else {
                send_action(
                    &tx,
                    sid,
                    &ctx,
                    all_ok,
                    format!("{} {}", pos.symbol, notes.join(" · ")),
                );
                refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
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
        let (tx, auth, sid) = (self.tx.clone(), self.auth.clone(), self.session_id);
        self.rt.spawn(async move {
            let st = read_auth(&auth);
            if st.api_key.is_empty() {
                return send_action(&tx, sid, &ctx, false, NOT_CONNECTED_MSG.to_string());
            }
            let client = match st.http_client() {
                Ok(c) => c,
                Err(e) => return send_action(&tx, sid, &ctx, false, format!("调整杠杆失败: {e}")),
            };
            let params = [
                ("symbol".to_string(), symbol.to_uppercase()),
                ("leverage".to_string(), leverage.to_string()),
            ];
            match st
                .signed_request(&client, Method::POST, "/fapi/v1/leverage", &params)
                .await
            {
                Ok(_) => {
                    send_action(
                        &tx,
                        sid,
                        &ctx,
                        true,
                        format!("{symbol} 杠杆已调整为 {leverage}x"),
                    );
                    refresh_snapshot(&client, &auth, &tx, sid, &ctx).await;
                }
                Err(e) => send_action(&tx, sid, &ctx, false, format!("调整杠杆失败: {e}")),
            }
        });
    }
}
