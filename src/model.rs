use crate::chart::{EmaConfig, FvgConfig, PriceActionConfig, SmcConfig};
use crate::theme::{CandleColorScheme, CandleStyle, ThemeMode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(target_os = "android")]
use std::sync::OnceLock;

#[cfg(target_os = "android")]
static DATA_DIR_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_app_data_dir_override(dir: PathBuf) {
    let _ = DATA_DIR_OVERRIDE.set(dir);
}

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
        is_backfill: bool,
        reached_end: bool,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScreenOrientation {
    #[default]
    Auto,
    Portrait,
    Landscape,
}

impl ScreenOrientation {
    #[cfg(any(target_os = "android", test))]
    pub fn as_android_mode(self) -> i32 {
        match self {
            ScreenOrientation::Auto => 0,
            ScreenOrientation::Portrait => 1,
            ScreenOrientation::Landscape => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub symbol: String,
    pub watchlist: Vec<String>,
    pub timeframe: Timeframe,
    pub proxy_url: String,
    pub log_scale: bool,
    pub magnet_enabled: bool,
    pub default_risk_usdt: f64,
    pub theme: ThemeMode,
    pub candle_style: CandleStyle,
    pub candle_color_scheme: CandleColorScheme,
    pub show_grid: bool,
    pub confirm_orders: bool,
    pub max_order_notional_usdt: f64,
    pub show_chart_positions: bool,
    pub show_chart_orders: bool,
    pub screen_orientation: ScreenOrientation,
    pub fvg: FvgConfig,
    pub ema: EmaConfig,
    pub pa: PriceActionConfig,
    pub smc: SmcConfig,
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
            watchlist: vec!["BTCUSDT".to_string(), "ETHUSDT".to_string()],
            timeframe: Timeframe::M15,
            proxy_url,
            log_scale: false,
            magnet_enabled: false,
            default_risk_usdt: 100.0,
            theme: ThemeMode::Dark,
            candle_style: CandleStyle::Solid,
            candle_color_scheme: CandleColorScheme::Color,
            show_grid: true,
            confirm_orders: true,
            max_order_notional_usdt: 10_000.0,
            show_chart_positions: true,
            show_chart_orders: true,
            screen_orientation: ScreenOrientation::Auto,
            fvg: FvgConfig::default(),
            ema: EmaConfig::default(),
            pa: PriceActionConfig::default(),
            smc: SmcConfig::default(),
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(base) = DATA_DIR_OVERRIDE.get() {
        let dir = base.join("My-Rust-TV");
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }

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
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("My-Rust-TV");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            crate::log_warn!("读取 JSON 失败 ({}): {e}", path.display());
            return None;
        }
    };
    match serde_json::from_str(&content) {
        Ok(v) => Some(v),
        Err(e) => {
            crate::log_warn!("解析 JSON 失败 ({}): {e}", path.display());
            None
        }
    }
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let content = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("data"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    if let Err(e) = std::fs::write(&tmp_path, content) {
        crate::log_warn!("写入临时文件失败 ({}): {e}", tmp_path.display());
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        crate::log_warn!("原子替换文件失败 ({}): {e}", path.display());
        return Err(e.to_string());
    }
    Ok(())
}

pub fn visible_candle_slice(candles: &[Candle], t_min: f64, t_max: f64) -> &[Candle] {
    if candles.is_empty() || t_min > t_max {
        return &[];
    }
    let lo = t_min.floor() as i64;
    let hi = t_max.ceil() as i64;
    let start = candles.partition_point(|c| c.open_time < lo);
    let end = candles.partition_point(|c| c.open_time <= hi);
    if start < end {
        &candles[start..end]
    } else {
        &[]
    }
}

pub fn find_nearest_candle(candles: &[Candle], ts_ms: i64) -> Option<Candle> {
    if candles.is_empty() {
        return None;
    }
    let idx = match candles.binary_search_by_key(&ts_ms, |c| c.open_time) {
        Ok(i) => i,
        Err(0) => 0,
        Err(i) if i >= candles.len() => candles.len() - 1,
        Err(i) => {
            if (candles[i].open_time - ts_ms).abs() < (ts_ms - candles[i - 1].open_time).abs() {
                i
            } else {
                i - 1
            }
        }
    };
    Some(candles[idx])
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

pub fn merge_recent_candles(candles: &mut Vec<Candle>, recent: Vec<Candle>) {
    for c in recent {
        upsert_candle(candles, c);
    }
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

        merge_older_candles(
            &mut candles,
            vec![make_candle(1000, 99.0), make_candle(2000, 100.0)],
        );
        assert_eq!(candles.len(), 4);
        assert_eq!(candles[0].open_time, 1000);
        assert_eq!(candles[3].open_time, 4000);

        merge_recent_candles(
            &mut candles,
            vec![make_candle(4000, 106.0), make_candle(5000, 108.0)],
        );
        assert_eq!(candles.len(), 5);
        assert_eq!(candles[0].open_time, 1000);
        assert!((candles[3].close - 106.0).abs() < 1e-9);
        assert_eq!(candles[4].open_time, 5000);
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
        assert_eq!(cfg.watchlist, vec!["BTCUSDT", "ETHUSDT"]);
        assert_eq!(cfg.theme, ThemeMode::Dark);
        assert_eq!(cfg.candle_style, CandleStyle::Solid);
        assert_eq!(cfg.candle_color_scheme, CandleColorScheme::Color);
        assert!(cfg.show_grid);
        assert!(!cfg.ema.enabled);
        assert_eq!(cfg.ema.lines.len(), 1);
        assert_eq!(cfg.ema.lines[0].period, 20);
        assert!(!cfg.pa.enabled);
        assert!(cfg.pa.ema_filter);
        assert!(cfg.pa.show_gap_bar);
        assert!(cfg.pa.show_reversals);
        assert!(!cfg.smc.enabled);
        assert!(cfg.smc.show_ict_2022);
        assert!(cfg.smc.show_ifvg_reversal);
        assert!(!cfg.smc.killzone_filter);
        assert!(cfg.show_chart_positions);
        assert!(cfg.show_chart_orders);
        assert_eq!(cfg.screen_orientation, ScreenOrientation::Auto);
        assert_eq!(ScreenOrientation::Auto.as_android_mode(), 0);
        assert_eq!(ScreenOrientation::Portrait.as_android_mode(), 1);
        assert_eq!(ScreenOrientation::Landscape.as_android_mode(), 2);

        let updated = AppConfig {
            theme: ThemeMode::Light,
            candle_style: CandleStyle::Hollow,
            candle_color_scheme: CandleColorScheme::Monochrome,
            show_grid: false,
            ..cfg
        };
        let serialized = serde_json::to_string(&updated).expect("serialize");
        let loaded: AppConfig = serde_json::from_str(&serialized).expect("roundtrip");
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.candle_style, CandleStyle::Hollow);
        assert_eq!(loaded.candle_color_scheme, CandleColorScheme::Monochrome);
        assert!(!loaded.show_grid);
    }

    #[test]
    fn test_app_data_dir_ends_with_app_name() {
        let dir = app_data_dir();
        assert!(dir.ends_with("My-Rust-TV"));
    }

    #[test]
    fn test_visible_slice_and_nearest_candle() {
        let candles = vec![
            make_candle(1000, 10.0),
            make_candle(2000, 20.0),
            make_candle(3000, 30.0),
            make_candle(4000, 40.0),
        ];
        let vis = visible_candle_slice(&candles, 1500.0, 3500.0);
        assert_eq!(vis.len(), 2);
        assert_eq!(vis[0].open_time, 2000);
        assert_eq!(vis[1].open_time, 3000);

        assert_eq!(find_nearest_candle(&candles, 2400).unwrap().open_time, 2000);
        assert_eq!(find_nearest_candle(&candles, 2600).unwrap().open_time, 3000);
    }

    #[test]
    fn test_atomic_save_json_overwrites_cleanly() {
        let path = std::env::temp_dir().join(format!(
            "my_rust_tv_atomic_test_{}.json",
            std::process::id()
        ));
        save_json(&path, &AppConfig::default()).expect("first write");
        let updated = AppConfig {
            symbol: "SOLUSDT".to_string(),
            ..AppConfig::default()
        };
        save_json(&path, &updated).expect("atomic overwrite");
        let loaded: AppConfig = load_json(&path).expect("reload");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.symbol, "SOLUSDT");
    }
}
