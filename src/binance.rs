use crate::model::{Candle, ConnectionStatus, MarketEvent, Timeframe};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
#[cfg(target_os = "android")]
use std::sync::Once;
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;
use url::Url;

#[cfg(target_os = "android")]
type ProxyTlsStream = tokio_rustls::client::TlsStream<TcpStream>;
#[cfg(not(target_os = "android"))]
type ProxyTlsStream = tokio_native_tls::TlsStream<TcpStream>;

#[cfg(target_os = "android")]
static TLS_INIT: Once = Once::new();

pub(crate) fn ensure_tls_provider() {
    #[cfg(target_os = "android")]
    TLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

pub(crate) const REST_BASE: &str = "https://fapi.binance.com";
// Binance 已于 2026-04-23 停用旧版 /ws 路由，拆分为 /market/ws（行情）与 /private/ws（账户）
pub(crate) const MARKET_WS_BASE: &str = "wss://fstream.binance.com/market/ws";
pub(crate) const PRIVATE_WS_BASE: &str = "wss://fstream.binance.com/private/ws";
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
// K 线推送约 250ms 一次，心跳收紧以便在移动网络静默断流时尽快重连
const WS_PING_INTERVAL: Duration = Duration::from_secs(5);
const WS_PING_SEND_TIMEOUT: Duration = Duration::from_secs(5);
const WS_IDLE_TIMEOUT: Duration = Duration::from_secs(15);
// 仅靠 Pong 刷新连接活性会掩盖 K 线推送静默停滞，单独限制无行情数据超时
const WS_DATA_IDLE_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Deserialize)]
struct WsKlineEvent<'a> {
    e: &'a str,
    #[serde(borrow)]
    k: WsKlinePayload<'a>,
}

#[derive(Deserialize)]
struct WsKlinePayload<'a> {
    t: i64,
    #[serde(rename = "T")]
    close_time: i64,
    o: &'a str,
    h: &'a str,
    l: &'a str,
    c: &'a str,
    v: &'a str,
}

pub fn parse_rest_klines(body: &str) -> Result<Vec<Candle>, String> {
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(body).map_err(|e| format!("解析 K 线 JSON 失败: {e}"))?;
    let mut candles = Vec::with_capacity(rows.len());
    for row in rows {
        let arr = row
            .as_array()
            .ok_or_else(|| "K 线行格式不是数组".to_string())?;
        if arr.len() < 7 {
            continue;
        }
        let open_time = arr[0].as_i64().ok_or("缺少 open_time")?;
        candles.push(Candle {
            open_time,
            open: parse_f64_val(&arr[1])?,
            high: parse_f64_val(&arr[2])?,
            low: parse_f64_val(&arr[3])?,
            close: parse_f64_val(&arr[4])?,
            volume: parse_f64_val(&arr[5])?,
            close_time: arr[6].as_i64().unwrap_or(open_time),
        });
    }
    Ok(candles)
}

pub fn parse_ws_kline(text: &str) -> Option<Candle> {
    let ev: WsKlineEvent<'_> = serde_json::from_str(text).ok()?;
    if ev.e != "kline" {
        return None;
    }
    let k = ev.k;
    Some(Candle {
        open_time: k.t,
        open: k.o.parse().ok()?,
        high: k.h.parse().ok()?,
        low: k.l.parse().ok()?,
        close: k.c.parse().ok()?,
        volume: k.v.parse().ok()?,
        close_time: k.close_time,
    })
}

fn parse_f64_val(v: &serde_json::Value) -> Result<f64, String> {
    if let Some(s) = v.as_str() {
        s.parse::<f64>().map_err(|e| format!("解析数字失败: {e}"))
    } else if let Some(n) = v.as_f64() {
        Ok(n)
    } else {
        Err("无效数值字段".to_string())
    }
}

pub(crate) fn normalize_proxy(proxy_url: &str) -> Option<String> {
    let trimmed = proxy_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        Some(trimmed.to_string())
    } else {
        Some(format!("http://{trimmed}"))
    }
}

pub(crate) fn build_http_client(proxy_url: &str) -> Result<reqwest::Client, String> {
    ensure_tls_provider();
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(10));
    if let Some(proxy) = normalize_proxy(proxy_url) {
        builder = builder.proxy(
            reqwest::Proxy::all(&proxy).map_err(|e| format!("代理地址无效 ({proxy}): {e}"))?,
        );
    } else {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

async fn fetch_klines(
    client: &reqwest::Client,
    symbol: &str,
    tf: Timeframe,
    limit: usize,
    end_time: Option<i64>,
) -> Result<Vec<Candle>, String> {
    let mut url = format!(
        "{REST_BASE}/fapi/v1/klines?symbol={}&interval={}&limit={limit}",
        symbol.to_uppercase(),
        tf.as_str()
    );
    if let Some(et) = end_time {
        url.push_str(&format!("&endTime={et}"));
    }
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("拉取历史 K 线失败: {e}"))?;
    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if !status.is_success() {
        return Err(format!("Binance API 错误 ({status}): {body}"));
    }
    parse_rest_klines(&body)
}

async fn read_ws_loop<S>(
    mut ws: WebSocketStream<S>,
    request_id: u64,
    tx: &Sender<MarketEvent>,
    ctx: &egui::Context,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let _ = tx.send(MarketEvent::Status {
        request_id,
        status: ConnectionStatus::Live,
    });
    ctx.request_repaint();

    let mut ping_iv = tokio::time::interval(WS_PING_INTERVAL);
    ping_iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_iv.tick().await;
    // 用墙钟计时：Android 息屏休眠期间单调时钟不前进，回到前台后需立刻判定连接已失效
    let mut last_rx = SystemTime::now();
    let mut last_kline_rx = SystemTime::now();

    loop {
        tokio::select! {
            _ = ping_iv.tick() => {
                if last_rx.elapsed().is_ok_and(|d| d >= WS_IDLE_TIMEOUT) {
                    return Err("WebSocket 心跳超时".to_string());
                }
                if last_kline_rx.elapsed().is_ok_and(|d| d >= WS_DATA_IDLE_TIMEOUT) {
                    return Err("WebSocket 行情推送超时".to_string());
                }
                match tokio::time::timeout(
                    WS_PING_SEND_TIMEOUT,
                    ws.send(Message::Ping(Vec::new())),
                )
                .await
                {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => return Err(format!("发送 WS 心跳失败: {e}")),
                    Err(_) => return Err("发送 WS 心跳超时".to_string()),
                }
            }
            msg = ws.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        last_rx = SystemTime::now();
                        if let Some(candle) = parse_ws_kline(&text) {
                            last_kline_rx = SystemTime::now();
                            let _ = tx.send(MarketEvent::CandleUpdate { request_id, candle });
                            ctx.request_repaint();
                        }
                    }
                    Some(Ok(Message::Pong(_) | Message::Ping(_))) => {
                        last_rx = SystemTime::now();
                    }
                    Some(Ok(Message::Close(_))) => return Err("WebSocket 连接已关闭".to_string()),
                    Some(Err(e)) => return Err(format!("WebSocket 读取错误: {e}")),
                    None => return Err("WebSocket 流结束".to_string()),
                    _ => {}
                }
            }
        }
    }
}

pub(crate) async fn connect_ws_via_http_proxy(
    ws_url: &str,
    proxy_url: &str,
) -> Result<WebSocketStream<ProxyTlsStream>, String> {
    tokio::time::timeout(
        WS_CONNECT_TIMEOUT,
        connect_ws_via_http_proxy_inner(ws_url, proxy_url),
    )
    .await
    .map_err(|_| "通过代理连接 WebSocket 超时".to_string())?
}

async fn connect_ws_via_http_proxy_inner(
    ws_url: &str,
    proxy_url: &str,
) -> Result<WebSocketStream<ProxyTlsStream>, String> {
    ensure_tls_provider();
    let proxy = Url::parse(proxy_url).map_err(|e| format!("代理 URL 无效: {e}"))?;
    let proxy_host = proxy.host_str().ok_or("代理缺少主机名")?;
    let proxy_port = proxy.port_or_known_default().unwrap_or(8080);

    let target = Url::parse(ws_url).map_err(|e| format!("WS URL 无效: {e}"))?;
    let target_host = target.host_str().ok_or("WS 缺少主机名")?;
    let target_port = target.port_or_known_default().unwrap_or(443);

    let mut tcp = TcpStream::connect((proxy_host, proxy_port))
        .await
        .map_err(|e| format!("连接代理 {proxy_host}:{proxy_port} 失败: {e}"))?;
    let _ = tcp.set_nodelay(true);

    let auth_header = if !proxy.username().is_empty() || proxy.password().is_some() {
        let cred = format!("{}:{}", proxy.username(), proxy.password().unwrap_or(""));
        format!(
            "Proxy-Authorization: Basic {}\r\n",
            encode_base64(cred.as_bytes())
        )
    } else {
        String::new()
    };
    let req = format!(
        "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\n{auth_header}Proxy-Connection: Keep-Alive\r\n\r\n"
    );
    tcp.write_all(req.as_bytes())
        .await
        .map_err(|e| format!("发送代理 CONNECT 失败: {e}"))?;

    let mut buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        let n = tcp
            .read(&mut byte)
            .await
            .map_err(|e| format!("读取代理响应失败: {e}"))?;
        if n == 0 {
            return Err("代理连接意外关闭".to_string());
        }
        buf.push(byte[0]);
        if buf.len() > 8192 {
            return Err("代理响应头过长".to_string());
        }
    }
    let header = String::from_utf8_lossy(&buf);
    let first_line = header.lines().next().unwrap_or_default();
    if !first_line.contains(" 200 ") {
        return Err(format!("代理 CONNECT 拒绝: {first_line}"));
    }

    #[cfg(target_os = "android")]
    let tls_stream = {
        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls_config = rustls::ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_config));
        let server_name = rustls_pki_types::ServerName::try_from(target_host.to_string())
            .map_err(|_| format!("无效 TLS 主机名: {target_host}"))?;
        connector
            .connect(server_name, tcp)
            .await
            .map_err(|e| format!("TLS 握手失败: {e}"))?
    };

    #[cfg(not(target_os = "android"))]
    let tls_stream = {
        let native_connector =
            native_tls::TlsConnector::new().map_err(|e| format!("初始化 TLS 失败: {e}"))?;
        let connector = tokio_native_tls::TlsConnector::from(native_connector);
        connector
            .connect(target_host, tcp)
            .await
            .map_err(|e| format!("TLS 握手失败: {e}"))?
    };

    let (ws, _) = tokio_tungstenite::client_async(ws_url, tls_stream)
        .await
        .map_err(|e| format!("WebSocket 握手失败: {e}"))?;
    Ok(ws)
}

pub struct BinanceFeed {
    rt: Runtime,
    tx: Sender<MarketEvent>,
    rx: Receiver<MarketEvent>,
    cached_http: Option<(String, reqwest::Client)>,
    current_task: Option<JoinHandle<()>>,
    older_task: Option<JoinHandle<()>>,
    server_time_offset_ms: Arc<AtomicI64>,
    request_id: u64,
    pub loading_older: bool,
    pub no_more_older: bool,
}

impl BinanceFeed {
    pub fn new() -> Self {
        let rt = Runtime::new().expect("创建 Tokio Runtime 失败");
        let (tx, rx) = mpsc::channel();
        Self {
            rt,
            tx,
            rx,
            cached_http: None,
            current_task: None,
            older_task: None,
            server_time_offset_ms: Arc::new(AtomicI64::new(0)),
            request_id: 0,
            loading_older: false,
            no_more_older: false,
        }
    }

    pub fn server_time_offset_ms(&self) -> i64 {
        self.server_time_offset_ms.load(Ordering::Relaxed)
    }

    fn http_client(&mut self, proxy_url: &str) -> Result<reqwest::Client, String> {
        if let Some((cached_proxy, client)) = &self.cached_http {
            if cached_proxy == proxy_url {
                return Ok(client.clone());
            }
        }
        let client = build_http_client(proxy_url)?;
        self.cached_http = Some((proxy_url.to_string(), client.clone()));
        Ok(client)
    }

    pub fn current_request_id(&self) -> u64 {
        self.request_id
    }

    pub fn rt_handle(&self) -> tokio::runtime::Handle {
        self.rt.handle().clone()
    }

    pub fn try_recv(&self) -> Option<MarketEvent> {
        self.rx.try_recv().ok()
    }

    pub fn subscribe(
        &mut self,
        symbol: String,
        tf: Timeframe,
        proxy_url: String,
        ctx: egui::Context,
    ) {
        if let Some(handle) = self.current_task.take() {
            handle.abort();
        }
        if let Some(handle) = self.older_task.take() {
            handle.abort();
        }
        self.loading_older = false;
        self.no_more_older = false;
        self.request_id += 1;
        let req_id = self.request_id;
        let tx = self.tx.clone();
        let time_offset = self.server_time_offset_ms.clone();

        let client = match self.http_client(&proxy_url) {
            Ok(c) => c,
            Err(err) => {
                crate::log_warn!("行情客户端初始化失败: {err}");
                let _ = tx.send(MarketEvent::Status {
                    request_id: req_id,
                    status: ConnectionStatus::Error(err),
                });
                ctx.request_repaint();
                return;
            }
        };

        let _ = tx.send(MarketEvent::Status {
            request_id: req_id,
            status: ConnectionStatus::Connecting,
        });
        ctx.request_repaint();

        let handle = self.rt.spawn(async move {
            let ws_url = format!(
                "{MARKET_WS_BASE}/{}@kline_{}",
                symbol.to_lowercase(),
                tf.as_str()
            );
            let mut backoff_secs = 2u64;
            let mut has_initial_history = false;

            loop {
                let (offset, history_res) = tokio::join!(
                    crate::trading::sync_server_time(&client),
                    fetch_klines(&client, &symbol, tf, 500, None),
                );
                if offset != 0 {
                    time_offset.store(offset, Ordering::Relaxed);
                }

                match history_res {
                    Ok(candles) => {
                        let is_backfill = has_initial_history;
                        has_initial_history = true;
                        backoff_secs = 2;
                        let _ = tx.send(MarketEvent::HistoryLoaded {
                            request_id: req_id,
                            candles,
                            prepend: false,
                            is_backfill,
                            reached_end: false,
                        });
                        ctx.request_repaint();
                    }
                    Err(err) => {
                        crate::log_warn!("拉取 K 线失败 ({symbol} {}): {err}", tf.as_str());
                        if !has_initial_history {
                            let _ = tx.send(MarketEvent::Status {
                                request_id: req_id,
                                status: ConnectionStatus::Error(err),
                            });
                            ctx.request_repaint();
                            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                            backoff_secs = (backoff_secs * 2).min(10);
                            let _ = tx.send(MarketEvent::Status {
                                request_id: req_id,
                                status: ConnectionStatus::Connecting,
                            });
                            ctx.request_repaint();
                            continue;
                        }
                    }
                }

                let result = if let Some(proxy) = normalize_proxy(&proxy_url) {
                    match connect_ws_via_http_proxy(&ws_url, &proxy).await {
                        Ok(ws) => {
                            backoff_secs = 2;
                            read_ws_loop(ws, req_id, &tx, &ctx).await
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    match tokio::time::timeout(
                        WS_CONNECT_TIMEOUT,
                        tokio_tungstenite::connect_async_with_config(&ws_url, None, true),
                    )
                    .await
                    {
                        Ok(Ok((ws, _))) => {
                            backoff_secs = 2;
                            read_ws_loop(ws, req_id, &tx, &ctx).await
                        }
                        Ok(Err(e)) => Err(format!("连接 WebSocket 失败: {e}")),
                        Err(_) => Err("连接 WebSocket 超时".to_string()),
                    }
                };

                if let Err(err) = result {
                    crate::log_warn!("行情 WS 断开 ({symbol}): {err}");
                    let _ = tx.send(MarketEvent::Status {
                        request_id: req_id,
                        status: ConnectionStatus::Error(err),
                    });
                    ctx.request_repaint();
                }

                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(10);
                let _ = tx.send(MarketEvent::Status {
                    request_id: req_id,
                    status: ConnectionStatus::Connecting,
                });
                ctx.request_repaint();
            }
        });

        self.current_task = Some(handle);
    }

    pub fn fetch_older(
        &mut self,
        symbol: String,
        tf: Timeframe,
        proxy_url: String,
        end_time: i64,
        ctx: egui::Context,
    ) {
        if self.loading_older || self.no_more_older {
            return;
        }
        let Ok(client) = self.http_client(&proxy_url) else {
            return;
        };
        self.loading_older = true;
        let req_id = self.request_id;
        let tx = self.tx.clone();

        let handle = self.rt.spawn(async move {
            let (candles, reached_end) =
                match fetch_klines(&client, &symbol, tf, 500, Some(end_time)).await {
                    Ok(c) => {
                        let end = c.is_empty();
                        (c, end)
                    }
                    Err(err) => {
                        crate::log_warn!("加载更早历史 K 线失败 ({symbol}): {err}");
                        (Vec::new(), false)
                    }
                };
            let _ = tx.send(MarketEvent::HistoryLoaded {
                request_id: req_id,
                candles,
                prepend: true,
                is_backfill: false,
                reached_end,
            });
            ctx.request_repaint();
        });
        self.older_task = Some(handle);
    }
}

const EXIT_IP_ENDPOINTS: &[&str] = &[
    "https://api64.ipify.org",
    "https://api.ipify.org",
    "https://ifconfig.me/ip",
];

#[derive(Debug, Clone, Default)]
pub enum ExitIpState {
    #[default]
    Idle,
    Checking,
    Found(String),
    Error(String),
}

fn parse_exit_ip(raw: &str) -> Option<String> {
    let ip = raw.trim().parse::<std::net::IpAddr>().ok()?;
    Some(ip.to_string())
}

pub fn spawn_exit_ip_check(
    rt: &tokio::runtime::Handle,
    proxy_url: String,
    ctx: egui::Context,
) -> mpsc::Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    rt.spawn(async move {
        let res = fetch_exit_ip(&proxy_url).await;
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

async fn fetch_exit_ip(proxy_url: &str) -> Result<String, String> {
    let client = build_http_client(proxy_url)?;
    let mut last_err = String::from("未能获取出口 IP");
    for &url in EXIT_IP_ENDPOINTS {
        match client
            .get(url)
            .timeout(Duration::from_secs(6))
            .header("User-Agent", "curl/8.0")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(body) => {
                    if let Some(ip) = parse_exit_ip(&body) {
                        return Ok(ip);
                    }
                    last_err = format!("接口 {url} 返回非有效 IP");
                }
                Err(e) => last_err = format!("读取响应失败: {e}"),
            },
            Ok(resp) => last_err = format!("接口返回状态 {}", resp.status()),
            Err(e) => last_err = format!("请求失败: {e}"),
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_rest_klines() {
        let raw = r#"[
            [1700000000000,"35000.5","35200.0","34900.1","35150.2","1234.56",1700000899999,"0",10,"0","0","0"]
        ]"#;
        let candles = parse_rest_klines(raw).expect("should parse");
        assert_eq!(candles.len(), 1);
        assert_eq!(candles[0].open_time, 1700000000000);
        assert!((candles[0].open - 35000.5).abs() < 1e-9);
        assert!((candles[0].high - 35200.0).abs() < 1e-9);
        assert!((candles[0].low - 34900.1).abs() < 1e-9);
        assert!((candles[0].close - 35150.2).abs() < 1e-9);
        assert!((candles[0].volume - 1234.56).abs() < 1e-9);
    }

    #[test]
    fn test_parse_ws_kline() {
        let raw = r#"{
            "e":"kline",
            "E":1700000010000,
            "s":"BTCUSDT",
            "k":{
                "t":1700000000000,
                "T":1700000899999,
                "s":"BTCUSDT",
                "i":"15m",
                "o":"35000.0",
                "c":"35123.4",
                "h":"35200.0",
                "l":"34950.0",
                "v":"512.8",
                "x":false
            }
        }"#;
        let candle = parse_ws_kline(raw).expect("should parse ws kline");
        assert_eq!(candle.open_time, 1700000000000);
        assert!((candle.close - 35123.4).abs() < 1e-9);
        assert_eq!(candle.close_time, 1700000899999);
    }

    #[test]
    fn test_encode_base64() {
        assert_eq!(encode_base64(b"user:pass"), "dXNlcjpwYXNz");
        assert_eq!(encode_base64(b"a"), "YQ==");
        assert_eq!(encode_base64(b"ab"), "YWI=");
    }

    #[test]
    fn test_parse_exit_ip() {
        assert_eq!(parse_exit_ip("203.0.113.42\n"), Some("203.0.113.42".into()));
        assert_eq!(parse_exit_ip("  2001:db8::1  "), Some("2001:db8::1".into()));
        assert_eq!(parse_exit_ip("<html>403</html>"), None);
        assert_eq!(parse_exit_ip(""), None);
    }
}
