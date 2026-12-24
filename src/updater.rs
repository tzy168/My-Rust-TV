use crate::binance::build_http_client;
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver};
use tokio::runtime::Handle;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_NUMBER: Option<&str> = option_env!("APP_BUILD_NUMBER");
pub const BUILD_SHA: Option<&str> = option_env!("APP_BUILD_SHA");

const REPO_API_BASE: &str = "https://api.github.com/repos/tzy168/My-Rust-TV/releases";
const REPO_RELEASES_PAGE: &str = "https://github.com/tzy168/My-Rust-TV/releases";
const ANDROID_APK_ASSET: &str = "My-Rust-TV-android-arm64.apk";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub title: String,
    pub tag_name: String,
    pub published_at: String,
    pub download_url: String,
    pub page_url: String,
    pub has_update: bool,
}

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    Result(ReleaseInfo),
    Error(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    target_commitish: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn current_version_label() -> String {
    match (BUILD_NUMBER, BUILD_SHA) {
        (Some(num), Some(sha)) if !num.is_empty() && !sha.is_empty() => {
            format!("v{CURRENT_VERSION} (#{num} · {sha})")
        }
        (Some(num), _) if !num.is_empty() => format!("v{CURRENT_VERSION} (#{num})"),
        _ => format!("v{CURRENT_VERSION}"),
    }
}

pub fn spawn_update_check(
    rt: &Handle,
    proxy_url: String,
    ctx: egui::Context,
) -> Receiver<Result<ReleaseInfo, String>> {
    let (tx, rx) = mpsc::channel();
    rt.spawn(async move {
        let res = fetch_latest_release(&proxy_url).await;
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

async fn fetch_latest_release(proxy_url: &str) -> Result<ReleaseInfo, String> {
    let client = build_http_client(proxy_url)?;
    let url = if cfg!(target_os = "android") {
        format!("{REPO_API_BASE}/tags/android-latest")
    } else {
        format!("{REPO_API_BASE}/latest")
    };
    let resp = client
        .get(&url)
        .header("User-Agent", format!("My-Rust-TV/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("请求 GitHub 失败: {e}"))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| format!("读取更新信息失败: {e}"))?;
    if !status.is_success() {
        return Err(format!("GitHub API 返回状态 {status}"));
    }
    let rel: GhRelease =
        serde_json::from_str(&body).map_err(|e| format!("解析 Release JSON 失败: {e}"))?;
    Ok(evaluate_release(rel, cfg!(target_os = "android")))
}

fn evaluate_release(rel: GhRelease, is_android: bool) -> ReleaseInfo {
    let title = if rel.name.trim().is_empty() {
        rel.tag_name.clone()
    } else {
        rel.name.trim().to_string()
    };
    let page_url = if rel.html_url.trim().is_empty() {
        REPO_RELEASES_PAGE.to_string()
    } else {
        rel.html_url
    };
    let apk_url = rel
        .assets
        .iter()
        .find(|a| a.name == ANDROID_APK_ASSET || a.name.ends_with(".apk"))
        .map(|a| a.browser_download_url.clone());
    let download_url = if is_android {
        apk_url.unwrap_or_else(|| page_url.clone())
    } else {
        page_url.clone()
    };

    let has_update = if is_android && rel.tag_name == "android-latest" {
        is_newer_rolling(&title, &rel.target_commitish, BUILD_NUMBER, BUILD_SHA)
    } else {
        is_newer_semver(CURRENT_VERSION, &rel.tag_name)
    };

    let published_at = rel
        .published_at
        .get(..19)
        .unwrap_or(&rel.published_at)
        .replace('T', " ");

    ReleaseInfo {
        title,
        tag_name: rel.tag_name,
        published_at,
        download_url,
        page_url,
        has_update,
    }
}

fn extract_build_number(title: &str) -> Option<u64> {
    let after_hash = title.split('#').nth(1)?;
    let digits: String = after_hash
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn is_newer_rolling(
    remote_title: &str,
    remote_commit: &str,
    local_build: Option<&str>,
    local_sha: Option<&str>,
) -> bool {
    if let (Some(remote_num), Some(local_num)) = (
        extract_build_number(remote_title),
        local_build.and_then(|s| s.parse::<u64>().ok()),
    ) {
        if remote_num != local_num {
            return remote_num > local_num;
        }
    }
    if let Some(local_sha) = local_sha.filter(|s| !s.is_empty()) {
        if !remote_title.contains(local_sha) && !remote_commit.starts_with(local_sha) {
            return true;
        }
    }
    false
}

fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches(['v', 'V']).split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer_semver(local: &str, remote: &str) -> bool {
    match (parse_semver(local), parse_semver(remote)) {
        (Some(l), Some(r)) => r > l,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_semver("0.1.0", "v0.1.1"));
        assert!(is_newer_semver("0.1.0", "v0.2.0"));
        assert!(is_newer_semver("0.1.0", "V1.0.1"));
        assert!(is_newer_semver("V0.1.0", "v0.1.1"));
        assert!(!is_newer_semver("0.1.0", "v0.1.0"));
        assert!(!is_newer_semver("1.0.1", "V1.0.1"));
        assert!(!is_newer_semver("0.2.0", "v0.1.9"));
    }

    #[test]
    fn test_rolling_build_comparison() {
        assert!(is_newer_rolling(
            "Android Latest (#15 · abc1234)",
            "main",
            Some("14"),
            Some("def5678")
        ));
        assert!(!is_newer_rolling(
            "Android Latest (#15 · abc1234)",
            "main",
            Some("15"),
            Some("abc1234")
        ));
        assert!(!is_newer_rolling(
            "Android Latest (#15 · abc1234)",
            "main",
            Some("16"),
            Some("fff0000")
        ));
    }
}
