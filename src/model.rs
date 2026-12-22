use crate::theme::{CandleStyle, ThemeMode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Candle {
    pub open_time: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub close_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Timeframe {
    M1,
    M3,
    M5,
    M15,
    M30,
    H1,
    H2,
    H4,
    H12,
    D1,
    W1,
}

impl Timeframe {
    pub const ALL: [Timeframe; 11] = [
        Timeframe::M1,
        Timeframe::M3,
        Timeframe::M5,
        Timeframe::M15,
        Timeframe::M30,
        Timeframe::H1,
        Timeframe::H2,
        Timeframe::H4,
        Timeframe::H12,
        Timeframe::D1,
        Timeframe::W1,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Timeframe::M1 => "1m",
            Timeframe::M3 => "3m",
            Timeframe::M5 => "5m",
            Timeframe::M15 => "15m",
            Timeframe::M30 => "30m",
            Timeframe::H1 => "1h",
            Timeframe::H2 => "2h",
            Timeframe::H4 => "4h",
            Timeframe::H12 => "12h",
            Timeframe::D1 => "1d",
            Timeframe::W1 => "1w",
        }
    }

    pub fn interval_ms(self) -> i64 {
        match self {
            Timeframe::M1 => 60_000,
            Timeframe::M3 => 180_000,
            Timeframe::M5 => 300_000,
            Timeframe::M15 => 900_000,
            Timeframe::M30 => 1_800_000,
            Timeframe::H1 => 3_600_000,
            Timeframe::H2 => 7_200_000,
            Timeframe::H4 => 14_400_000,
            Timeframe::H12 => 43_200_000,
            Timeframe::D1 => 86_400_000,
            Timeframe::W1 => 604_800_000,
        }
    }

    pub fn bit(self) -> u16 {
        match self {
            Timeframe::M1 => 1 << 0,
            Timeframe::M3 => 1 << 1,
            Timeframe::M5 => 1 << 2,
            Timeframe::M15 => 1 << 3,
            Timeframe::M30 => 1 << 4,
            Timeframe::H1 => 1 << 5,
            Timeframe::H2 => 1 << 6,
            Timeframe::H4 => 1 << 7,
            Timeframe::H12 => 1 << 8,
            Timeframe::D1 => 1 << 9,
            Timeframe::W1 => 1 << 10,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Disconnected,
    Connecting,
    Live,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum MarketEvent {
    HistoryLoaded {
        request_id: u64,
        candles: Vec<Candle>,
        prepend: bool,
    },
    CandleUpdate {
        request_id: u64,
        candle: Candle,
    },
    Status {
        request_id: u64,
        status: ConnectionStatus,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub proxy_url: String,
    pub log_scale: bool,
    pub magnet_enabled: bool,
    pub default_risk_usdt: f64,
    pub theme: ThemeMode,
    pub candle_style: CandleStyle,
    pub confirm_orders: bool,
    pub max_order_notional_usdt: f64,
}

impl Default for AppConfig {
    fn default() -> Self {
        let proxy_url = std::env::var("HTTPS_PROXY")
            .or_else(|_| std::env::var("https_proxy"))
            .or_else(|_| std::env::var("HTTP_PROXY"))
            .or_else(|_| std::env::var("http_proxy"))
            .unwrap_or_default();
        Self {
            symbol: "BTCUSDT".to_string(),
            timeframe: Timeframe::M15,
            proxy_url,
            log_scale: false,
            magnet_enabled: false,
            default_risk_usdt: 100.0,
            theme: ThemeMode::Dark,
            candle_style: CandleStyle::Solid,
            confirm_orders: true,
            max_order_notional_usdt: 10_000.0,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
        .unwrap_or_else(|| PathBuf::from("."));

    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("My-Rust-TV");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let content = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let content = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, content).map_err(|e| e.to_string())
}

pub fn upsert_candle(candles: &mut Vec<Candle>, incoming: Candle) {
    if let Some(last) = candles.last_mut() {
        if last.open_time == incoming.open_time {
            *last = incoming;
            return;
        }
        if incoming.open_time > last.open_time {
            candles.push(incoming);
            return;
        }
    }
    match candles.binary_search_by_key(&incoming.open_time, |c| c.open_time) {
        Ok(idx) => candles[idx] = incoming,
        Err(idx) => candles.insert(idx, incoming),
    }
}

pub fn merge_older_candles(candles: &mut Vec<Candle>, older: Vec<Candle>) {
    if older.is_empty() {
        return;
    }
    let mut merged = older;
    merged.append(candles);
    merged.sort_by_key(|c| c.open_time);
    merged.dedup_by_key(|c| c.open_time);
    *candles = merged;
}

pub fn format_price(price: f64) -> String {
    let abs = price.abs();
    if abs >= 10_000.0 {
        format!("{price:.1}")
    } else if abs >= 100.0 {
        format!("{price:.2}")
    } else if abs >= 1.0 {
        format!("{price:.4}")
    } else if abs >= 0.01 {
        format!("{price:.5}")
    } else {
        format!("{price:.6}")
    }
}

pub fn format_volume(vol: f64) -> String {
    let abs = vol.abs();
    if abs >= 1_000_000_000.0 {
        format!("{:.2}B", vol / 1_000_000_000.0)
    } else if abs >= 1_000_000.0 {
        format!("{:.2}M", vol / 1_000_000.0)
    } else if abs >= 1_000.0 {
        format!("{:.2}K", vol / 1_000.0)
    } else {
        format!("{vol:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_candle(ts: i64, close: f64) -> Candle {
        Candle {
            open_time: ts,
            open: close,
            high: close + 1.0,
            low: close - 1.0,
            close,
            volume: 10.0,
            close_time: ts + 59_999,
        }
    }

    #[test]
    fn test_upsert_and_merge_candles() {
        let mut candles = vec![make_candle(2000, 100.0), make_candle(3000, 101.0)];
        upsert_candle(&mut candles, make_candle(3000, 102.5));
        assert_eq!(candles.len(), 2);
        assert!((candles[1].close - 102.5).abs() < 1e-9);

        upsert_candle(&mut candles, make_candle(4000, 105.0));
        assert_eq!(candles.len(), 3);

        merge_older_candles(&mut candles, vec![make_candle(1000, 99.0), make_candle(2000, 100.0)]);
        assert_eq!(candles.len(), 4);
        assert_eq!(candles[0].open_time, 1000);
        assert_eq!(candles[3].open_time, 4000);
    }

    #[test]
    fn test_timeframe_bits_unique() {
        let mut combined = 0u16;
        for tf in Timeframe::ALL {
            assert_eq!(combined & tf.bit(), 0);
            combined |= tf.bit();
        }
    }

    #[test]
    fn test_config_backward_compat_defaults() {
        let old_json = r#"{"symbol":"ETHUSDT","timeframe":"H1","proxy_url":"","log_scale":true,"magnet_enabled":false,"default_risk_usdt":50.0}"#;
        let cfg: AppConfig = serde_json::from_str(old_json).expect("should deserialize old config");
        assert_eq!(cfg.symbol, "ETHUSDT");
        assert_eq!(cfg.theme, ThemeMode::Dark);
        assert_eq!(cfg.candle_style, CandleStyle::Solid);

        let updated = AppConfig {
            theme: ThemeMode::Light,
            candle_style: CandleStyle::Hollow,
            ..cfg
        };
        let serialized = serde_json::to_string(&updated).expect("serialize");
        let loaded: AppConfig = serde_json::from_str(&serialized).expect("roundtrip");
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.candle_style, CandleStyle::Hollow);
    }

    #[test]
    fn test_app_data_dir_ends_with_app_name() {
        let dir = app_data_dir();
        assert!(dir.ends_with("My-Rust-TV"));
    }
}
