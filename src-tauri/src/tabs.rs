use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl,
};
use tauri::webview::{DownloadEvent, NewWindowResponse};
use url::Url;
use uuid::Uuid;

use crate::history::HistoryVault;
use crate::scripts::build_init_script;

pub const TOP_CHROME_HEIGHT: f64 = 76.0;
pub const RIGHT_SIDEBAR_WIDTH: f64 = 360.0;
pub const IDLE_DISCARD_SECS: u64 = 300; // 5 minutes
pub const NEWTAB_URL: &str = "serna://newtab";

pub fn is_newtab_url(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty() || t.eq_ignore_ascii_case("about:blank") || t.eq_ignore_ascii_case(NEWTAB_URL)
}

/// Strictly validates a local filesystem path or `file://` URI pointing to an existing `.pdf` file.
/// Returns `(file_url, display_filename)` so WebView2's built-in Chromium PDF viewer can render it
/// without ever permitting arbitrary local `.html`/`.js`/`.svg` execution.
pub fn normalize_local_pdf_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return None;
    }

    let path = if trimmed.to_ascii_lowercase().starts_with("file://") {
        let parsed = Url::parse(trimmed).ok()?;
        parsed.to_file_path().ok()?
    } else {
        std::path::PathBuf::from(trimmed)
    };

    let is_pdf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf || !path.is_file() {
        return None;
    }

    let canonical = std::fs::canonicalize(&path).unwrap_or(path);
    #[cfg(target_os = "windows")]
    let clean_path = {
        let s = canonical.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            std::path::PathBuf::from(stripped)
        } else {
            canonical
        }
    };
    #[cfg(not(target_os = "windows"))]
    let clean_path = canonical;

    let file_name = clean_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Document.pdf")
        .to_string();

    let file_url = Url::from_file_path(&clean_path).ok()?.to_string();
    Some((file_url, file_name))
}

const ALLOWED_EXTERNAL_SCHEMES: &[&str] = &["magnet", "mailto", "tel"];
const MAX_EXTERNAL_URI_BYTES: usize = 32_768;

/// Returns `true` when `raw` is a well-formed, control-character-free URI
/// whose scheme is in the safe external protocol allowlist (`magnet`, `mailto`, `tel`).
/// Dangerous or internal schemes (`javascript`, `data`, `file`, `vbscript`, `ms-msdt`, `blob`, `about`, etc.)
/// are always rejected.
pub fn is_allowed_external_scheme(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_EXTERNAL_URI_BYTES {
        return false;
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    let scheme = parsed.scheme();
    if !ALLOWED_EXTERNAL_SCHEMES.contains(&scheme) {
        return false;
    }
    let rest = &trimmed[scheme.len()..];
    rest.strip_prefix(':').is_some_and(|body| !body.trim().is_empty())
}

/// Safely hands an allowlisted external URI (such as `magnet:`, `mailto:`, `tel:`)
/// to the operating system's default protocol handler without invoking a command shell
/// (avoiding `cmd /C start` `&` truncation and command-injection risks).
pub fn open_external_protocol(raw_url: &str) -> Result<(), String> {
    let trimmed = raw_url.trim();
    if !is_allowed_external_scheme(trimmed) {
        return Err("Blocked disallowed or malformed external protocol URI".to_string());
    }
    open_external_protocol_os(trimmed)
}

#[cfg(target_os = "windows")]
fn open_external_protocol_os(uri: &str) -> Result<(), String> {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    const SW_SHOWNORMAL: i32 = 1;
    let operation: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();

    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    if result > 32 {
        Ok(())
    } else {
        Err(format!(
            "Failed to open external protocol via ShellExecuteW (code={})",
            result
        ))
    }
}

#[cfg(target_os = "macos")]
fn open_external_protocol_os(uri: &str) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(uri)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to open external protocol: {}", e))
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn open_external_protocol_os(uri: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(uri)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to open external protocol: {}", e))
}

const PROXY_BROWSER_ARGS: &str =
    r#"--proxy-server="socks5://127.0.0.1:10808" --host-resolver-rules="MAP * ~NOTFOUND , EXCLUDE 127.0.0.1" --force-webrtc-ip-handling-policy=disable_non_proxied_udp"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabInfo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub favicon: Option<String>,
    pub active: bool,
    pub sleeping: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedStream {
    pub tab_id: String,
    pub url: String,
    pub kind: String,
    pub referer: String,
    pub cookie: String,
    pub page_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageContentSnapshot {
    pub tab_id: String,
    pub title: String,
    pub url: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedTab {
    url: String,
    title: String,
    active: bool,
}

fn session_file_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("com.serna.browser").join("session.json")
}

/// Returns true when a popup should be allowed natively by WebView2 so `window.opener`
/// stays intact (e.g. "Sign in with Google", OAuth, 3D-Secure payment, or `about:blank` popup).
fn should_allow_native_popup(url_str: &str, has_popup_size: bool) -> bool {
    let lower = url_str.trim().to_ascii_lowercase();
    if lower == "about:blank" || has_popup_size {
        return true;
    }
    let Ok(parsed) = Url::parse(&lower) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("");
    let path = parsed.path();
    let oauth_hosts = [
        "accounts.google.com",
        "appleid.apple.com",
        "login.microsoftonline.com",
        "login.live.com",
        "auth0.com",
        "okta.com",
        "paypal.com",
        "checkout.stripe.com",
        "js.stripe.com",
    ];
    if oauth_hosts.iter().any(|h| host == *h || host.ends_with(&format!(".{}", h))) {
        return true;
    }
    path.contains("/oauth")
        || path.contains("/authorize")
        || path.contains("/3ds")
        || path.contains("/acs")
}

struct TabEntry {
    info: TabInfo,
    last_active: Instant,
    playing_media: bool,
    dirty_form: bool,
}

struct TabManagerInner {
    tabs: Vec<TabEntry>,
    active_tab_id: Option<String>,
    sidebar_open: bool,
    fullscreen: bool,
    adblock_enabled: bool,
    search_engine: String,
    streams: Vec<DetectedStream>,
    snapshots: HashMap<String, PageContentSnapshot>,
}

const VALID_SEARCH_ENGINES: &[&str] = &["duckduckgo", "google", "brave", "startpage", "bing"];
const VALID_WALLPAPER_MODES: &[&str] = &["default", "none", "custom"];
const MAX_CUSTOM_WALLPAPER_CHARS: usize = 5_500_000; // ~4 MB decoded WebP cap

#[derive(Debug, Clone, Serialize)]
pub struct WallpaperConfig {
    pub mode: String,
    pub custom_data_url: Option<String>,
}

fn serna_config_dir() -> std::path::PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    home.join(".serna")
}

fn settings_file_path() -> std::path::PathBuf {
    serna_config_dir().join("settings.json")
}

fn custom_wallpaper_path() -> std::path::PathBuf {
    serna_config_dir().join("wallpaper.dataurl")
}

fn load_saved_setting_str(key: &str) -> Option<String> {
    let raw = std::fs::read_to_string(settings_file_path()).ok()?;
    let val = serde_json::from_str::<serde_json::Value>(&raw).ok()?;
    val.get(key)?.as_str().map(|s| s.trim().to_ascii_lowercase())
}

fn persist_setting_str(key: &str, value: &str) {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut obj = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&s).ok())
        .unwrap_or_default();
    obj.insert(key.to_string(), serde_json::Value::String(value.to_string()));
    if let Ok(json) = serde_json::to_string_pretty(&obj) {
        let _ = std::fs::write(path, json);
    }
}

fn load_saved_search_engine() -> String {
    if let Some(eng) = load_saved_setting_str("search_engine") {
        if VALID_SEARCH_ENGINES.contains(&eng.as_str()) {
            return eng;
        }
    }
    "duckduckgo".to_string()
}

fn persist_search_engine(engine: &str) {
    persist_setting_str("search_engine", engine);
}

pub fn load_wallpaper_config() -> WallpaperConfig {
    let custom_data_url = std::fs::read_to_string(custom_wallpaper_path())
        .ok()
        .filter(|s| s.starts_with("data:image/webp;base64,") && s.len() <= MAX_CUSTOM_WALLPAPER_CHARS);

    let saved_mode = load_saved_setting_str("wallpaper_mode")
        .filter(|m| VALID_WALLPAPER_MODES.contains(&m.as_str()))
        .unwrap_or_else(|| "default".to_string());

    let mode = if saved_mode == "custom" && custom_data_url.is_none() {
        "default".to_string()
    } else {
        saved_mode
    };

    WallpaperConfig {
        mode,
        custom_data_url,
    }
}

pub fn save_wallpaper_mode(mode: &str) -> Result<WallpaperConfig, String> {
    let normalized = mode.trim().to_ascii_lowercase();
    if !VALID_WALLPAPER_MODES.contains(&normalized.as_str()) {
        return Err(format!("Unsupported wallpaper mode: {}", mode));
    }
    persist_setting_str("wallpaper_mode", &normalized);
    Ok(load_wallpaper_config())
}

pub fn save_custom_wallpaper_data(data_url: &str) -> Result<WallpaperConfig, String> {
    let trimmed = data_url.trim();
    if !trimmed.starts_with("data:image/webp;base64,") {
        return Err("Custom wallpaper must be an optimized WebP data URL".to_string());
    }
    if trimmed.len() > MAX_CUSTOM_WALLPAPER_CHARS {
        return Err("Custom wallpaper exceeds 4 MB limit".to_string());
    }
    let dir = serna_config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(custom_wallpaper_path(), trimmed).map_err(|e| e.to_string())?;
    persist_setting_str("wallpaper_mode", "custom");
    Ok(load_wallpaper_config())
}

#[derive(Clone)]
pub struct TabManager {
    inner: Arc<Mutex<TabManagerInner>>,
    history_vault: HistoryVault,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new(HistoryVault::new())
    }
}

impl TabManager {
    pub fn new(history_vault: HistoryVault) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TabManagerInner {
                tabs: Vec::new(),
                active_tab_id: None,
                sidebar_open: false,
                fullscreen: false,
                adblock_enabled: true,
                search_engine: load_saved_search_engine(),
                streams: Vec::new(),
                snapshots: HashMap::new(),
            })),
            history_vault,
        }
    }

    pub fn list_tabs(&self) -> Vec<TabInfo> {
        let guard = self.inner.lock().unwrap();
        guard.tabs.iter().map(|t| t.info.clone()).collect()
    }

    pub fn list_streams(&self) -> Vec<DetectedStream> {
        let guard = self.inner.lock().unwrap();
        guard.streams.clone()
    }

    pub fn latest_stream_for_active_tab(&self) -> Option<DetectedStream> {
        let guard = self.inner.lock().unwrap();
        let active_id = guard.active_tab_id.as_deref();
        if let Some(aid) = active_id {
            if let Some(s) = guard.streams.iter().find(|s| s.tab_id == aid) {
                return Some(s.clone());
            }
        }
        guard.streams.first().cloned()
    }

    pub fn clear_streams(&self, app: &AppHandle) {
        {
            let mut guard = self.inner.lock().unwrap();
            guard.streams.clear();
        }
        let _ = app.emit("streams-updated", Vec::<DetectedStream>::new());
    }

    pub fn record_stream(&self, app: &AppHandle, stream: DetectedStream) {
        let updated = {
            let mut guard = self.inner.lock().unwrap();
            if !guard.streams.iter().any(|s| s.url == stream.url) {
                guard.streams.insert(0, stream.clone());
                if guard.streams.len() > 50 {
                    guard.streams.truncate(50);
                }
            }
            guard.streams.clone()
        };
        let _ = app.emit("stream-detected", stream);
        let _ = app.emit("streams-updated", updated);
    }

    pub fn record_snapshot(&self, snapshot: PageContentSnapshot) {
        if self.history_vault.is_sensitive_url(&snapshot.url) {
            self.clear_snapshot(&snapshot.tab_id);
            return;
        }
        let mut guard = self.inner.lock().unwrap();
        guard.snapshots.insert(snapshot.tab_id.clone(), snapshot);
    }

    pub fn clear_snapshot(&self, tab_id: &str) {
        let mut guard = self.inner.lock().unwrap();
        guard.snapshots.remove(tab_id);
    }

    pub fn get_active_content(&self) -> serde_json::Value {
        let guard = self.inner.lock().unwrap();
        if let Some(active_id) = &guard.active_tab_id {
            let active_tab = guard.tabs.iter().find(|t| &t.info.id == active_id);
            let active_url = active_tab.map(|t| t.info.url.as_str()).unwrap_or("");
            let snap = guard.snapshots.get(active_id);

            let check_url = if !active_url.is_empty() {
                active_url
            } else {
                snap.map(|s| s.url.as_str()).unwrap_or("")
            };

            if !check_url.is_empty() && self.history_vault.is_sensitive_url(check_url) {
                return serde_json::json!({
                    "tab_id": active_id,
                    "title": active_tab.map(|t| t.info.title.as_str()).unwrap_or(""),
                    "url": check_url,
                    "text": "",
                    "redacted": true,
                    "reason": "sensitive or excluded site content is hidden from MCP"
                });
            }

            if let Some(snap) = snap {
                if self.history_vault.is_sensitive_url(&snap.url) {
                    return serde_json::json!({
                        "tab_id": snap.tab_id,
                        "title": snap.title,
                        "url": snap.url,
                        "text": "",
                        "redacted": true,
                        "reason": "sensitive or excluded site content is hidden from MCP"
                    });
                }
                return serde_json::json!(snap);
            }
            if let Some(tab) = active_tab {
                return serde_json::json!({
                    "tab_id": tab.info.id,
                    "title": tab.info.title,
                    "url": tab.info.url,
                    "text": ""
                });
            }
        }
        serde_json::json!({ "error": "no active tab" })
    }

    pub fn active_tab_id(&self) -> Option<String> {
        self.inner.lock().unwrap().active_tab_id.clone()
    }

    pub fn tab_title(&self, tab_id: &str) -> Option<String> {
        self.inner
            .lock()
            .unwrap()
            .tabs
            .iter()
            .find(|t| t.info.id == tab_id)
            .map(|t| t.info.title.clone())
    }

    pub fn tab_url(&self, tab_id: &str) -> Option<String> {
        self.inner
            .lock()
            .unwrap()
            .tabs
            .iter()
            .find(|t| t.info.id == tab_id)
            .map(|t| t.info.url.clone())
    }

    pub fn is_sidebar_open(&self) -> bool {
        self.inner.lock().unwrap().sidebar_open
    }

    pub fn is_fullscreen(&self) -> bool {
        self.inner.lock().unwrap().fullscreen
    }

    /// Toggles native window fullscreen and expands the active child WebView to `(0, 0, win_w, win_h)`
    /// so the 80px top chrome and 360px sidebar are completely hidden during HTML5 video fullscreen.
    pub fn set_html_fullscreen(&self, app: &AppHandle, fullscreen: bool) {
        let sidebar_open = {
            let mut guard = self.inner.lock().unwrap();
            if guard.fullscreen == fullscreen {
                return;
            }
            guard.fullscreen = fullscreen;
            guard.sidebar_open
        };

        if let Some(window) = Self::get_main_window(app) {
            let _ = window.set_fullscreen(fullscreen);
        }
        let _ = app.emit("fullscreen-changed", fullscreen);
        let _ = self.resize_active_webview(app, sidebar_open);
    }

    pub fn is_adblock_enabled(&self) -> bool {
        self.inner.lock().unwrap().adblock_enabled
    }

    /// Updates the host-side AdBlock flag and pushes ONLY a boolean flag (`true`/`false`)
    /// to every open tab WebView — never any secret token. New tabs omit `@requires-adblock`
    /// userscripts completely when disabled.
    pub fn set_adblock_enabled(&self, app: &AppHandle, enabled: bool) {
        let tab_ids: Vec<String> = {
            let mut guard = self.inner.lock().unwrap();
            if guard.adblock_enabled == enabled {
                return;
            }
            guard.adblock_enabled = enabled;
            guard
                .tabs
                .iter()
                .filter(|t| !t.info.sleeping && !is_newtab_url(&t.info.url))
                .map(|t| t.info.id.clone())
                .collect()
        };

        let js = if enabled {
            let adblock_bundle = crate::userscripts::build_adblock_only_userscripts_bundle();
            if adblock_bundle.is_empty() {
                "window.__SERNA_ADBLOCK_ENABLED__ = true;".to_string()
            } else {
                format!(
                    "window.__SERNA_ADBLOCK_ENABLED__ = true; if (!window.__SERNA_ADBLOCK_SCRIPTS_LOADED__) {{ window.__SERNA_ADBLOCK_SCRIPTS_LOADED__ = true; {} }}",
                    adblock_bundle
                )
            }
        } else {
            "window.__SERNA_ADBLOCK_ENABLED__ = false;".to_string()
        };
        for id in tab_ids {
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.eval(&js);
            }
        }
    }

    /// Re-applies the current host AdBlock boolean to a specific tab after page reload/navigation,
    /// since WebView2's `initialization_script` is fixed at WebView creation time.
    pub fn sync_tab_adblock_flag(&self, app: &AppHandle, tab_id: &str) {
        let enabled = self.is_adblock_enabled();
        if let Some(wv) = app.get_webview(tab_id) {
            if enabled {
                let adblock_bundle = crate::userscripts::build_adblock_only_userscripts_bundle();
                if adblock_bundle.is_empty() {
                    let _ = wv.eval("window.__SERNA_ADBLOCK_ENABLED__ = true;");
                } else {
                    let js = format!(
                        "window.__SERNA_ADBLOCK_ENABLED__ = true; if (!window.__SERNA_ADBLOCK_SCRIPTS_LOADED__) {{ window.__SERNA_ADBLOCK_SCRIPTS_LOADED__ = true; {} }}",
                        adblock_bundle
                    );
                    let _ = wv.eval(&js);
                }
            } else {
                let _ = wv.eval("window.__SERNA_ADBLOCK_ENABLED__ = false;");
            }
        }
    }

    pub fn first_party_favicon(raw_url: &str) -> Option<String> {
        let parsed = Url::parse(raw_url).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let host = parsed.host_str()?;
        match parsed.port() {
            Some(port) => Some(format!("{}://{}:{}/favicon.ico", parsed.scheme(), host, port)),
            None => Some(format!("{}://{}/favicon.ico", parsed.scheme(), host)),
        }
    }

    pub fn get_search_engine(&self) -> String {
        self.inner.lock().unwrap().search_engine.clone()
    }

    pub fn set_search_engine(&self, engine: &str) -> Result<String, String> {
        let normalized = engine.trim().to_ascii_lowercase();
        if !VALID_SEARCH_ENGINES.contains(&normalized.as_str()) {
            return Err(format!("Unsupported search engine: {}", engine));
        }
        self.inner.lock().unwrap().search_engine = normalized.clone();
        persist_search_engine(&normalized);
        Ok(normalized)
    }

    #[allow(dead_code)]
    pub fn normalize_url(raw: &str) -> String {
        Self::normalize_url_with_engine(raw, "duckduckgo")
    }

    pub fn normalize_url_with_engine(raw: &str, engine: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:blank") {
            return match engine {
                "google" => "https://www.google.com/".to_string(),
                "brave" => "https://search.brave.com/".to_string(),
                "startpage" => "https://www.startpage.com/".to_string(),
                "bing" => "https://www.bing.com/".to_string(),
                _ => "https://duckduckgo.com/?kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1".to_string(),
            };
        }
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return trimmed.to_string();
        }
        if !trimmed.contains(' ') && trimmed.contains('.') {
            return format!("https://{}", trimmed);
        }
        match engine {
            "google" => {
                let mut u = Url::parse("https://www.google.com/search").expect("valid base url");
                u.query_pairs_mut().append_pair("q", trimmed);
                u.to_string()
            }
            "brave" => {
                let mut u = Url::parse("https://search.brave.com/search").expect("valid base url");
                u.query_pairs_mut().append_pair("q", trimmed);
                u.to_string()
            }
            "startpage" => {
                let mut u = Url::parse("https://www.startpage.com/do/search").expect("valid base url");
                u.query_pairs_mut().append_pair("q", trimmed);
                u.to_string()
            }
            "bing" => {
                let mut u = Url::parse("https://www.bing.com/search").expect("valid base url");
                u.query_pairs_mut().append_pair("q", trimmed);
                u.to_string()
            }
            _ => {
                let mut search_url = Url::parse("https://duckduckgo.com/").expect("valid base url");
                search_url
                    .query_pairs_mut()
                    .append_pair("q", trimmed)
                    .append_pair("kak", "-1")
                    .append_pair("kax", "-1")
                    .append_pair("kaq", "-1")
                    .append_pair("kap", "-1")
                    .append_pair("kao", "-1")
                    .append_pair("kau", "-1");
                search_url.to_string()
            }
        }
    }

    fn get_main_window(app: &AppHandle) -> Option<tauri::Window> {
        app.get_window("main")
            .or_else(|| app.get_webview_window("main").map(|w| w.as_ref().window().clone()))
    }

    fn compute_bounds(
        app: &AppHandle,
        sidebar_open: bool,
        fullscreen: bool,
    ) -> (LogicalPosition<f64>, LogicalSize<f64>) {
        let (win_w, win_h) = if let Some(window) = Self::get_main_window(app) {
            let scale = window.scale_factor().unwrap_or(1.0);
            if let Ok(phys) = window.inner_size() {
                let logical: LogicalSize<f64> = phys.to_logical(scale);
                (logical.width, logical.height)
            } else {
                (1400.0, 900.0)
            }
        } else {
            (1400.0, 900.0)
        };

        compute_bounds_for_size(win_w, win_h, sidebar_open, fullscreen)
    }

    fn spawn_child_webview(&self, app: &AppHandle, tab_id: &str, url_str: &str) -> Result<(), String> {
        let window = Self::get_main_window(app)
            .ok_or_else(|| "Main window not found".to_string())?;

        let parsed = Url::parse(url_str)
            .or_else(|_| Url::parse("https://duckduckgo.com"))
            .map_err(|e| e.to_string())?;

        let sidebar_open = self.is_sidebar_open();
        let (pos, size) = Self::compute_bounds(app, sidebar_open, self.is_fullscreen());

        let init_js = build_init_script(self.is_adblock_enabled());
        let tab_label = tab_id.to_string();

        // Clones for on_new_window
        let tm_popup = self.clone();
        let app_popup = app.clone();

        // Clones for on_document_title_changed
        let tm_title = self.clone();
        let app_title = app.clone();
        let tab_id_title = tab_label.clone();

        // Clone for on_download (bridges native WebView2 file downloads into Serna's DownloadManager)
        let app_dl = app.clone();

        let tabs_data_dir = app
            .path()
            .app_local_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("serna-browser"))
            .join("tabs-webview");
        let _ = std::fs::create_dir_all(&tabs_data_dir);

        let builder = WebviewBuilder::new(&tab_label, WebviewUrl::External(parsed))
            .data_directory(tabs_data_dir)
            .additional_browser_args(PROXY_BROWSER_ARGS)
            .initialization_script(&init_js)
            .on_download(move |_wv, event| {
                if let Some(dm) = app_dl.try_state::<crate::downloader::DownloadManager>() {
                    match event {
                        DownloadEvent::Requested { url, destination } => {
                            let dest = dm.unique_download_path(destination.as_path());
                            *destination = dest.clone();
                            dm.record_browser_download_started(&app_dl, url.to_string(), &dest);
                        }
                        DownloadEvent::Finished { url, path, success } => {
                            dm.record_browser_download_finished(&app_dl, url.as_str(), path, success);
                        }
                        _ => {}
                    }
                }
                true
            })
            .on_new_window(move |new_url, features| {
                let target = new_url.to_string();
                let lower = target.trim().to_ascii_lowercase();
                if lower.is_empty()
                    || lower.starts_with("javascript:")
                    || lower.starts_with("data:")
                    || lower.starts_with("file:")
                    || lower.starts_with("vbscript:")
                    || lower.starts_with("ms-msdt:")
                {
                    return NewWindowResponse::Deny;
                }
                if is_allowed_external_scheme(&target) {
                    tauri::async_runtime::spawn_blocking(move || {
                        if let Err(e) = open_external_protocol(&target) {
                            eprintln!("[serna] failed to open external protocol: {}", e);
                        }
                    });
                    return NewWindowResponse::Deny;
                }
                // Preserve native WebView2 popup (and `window.opener`) for OAuth, payments, `about:blank`, and sized JS popups
                if should_allow_native_popup(&target, features.size().is_some()) {
                    return NewWindowResponse::Allow;
                }
                let tm = tm_popup.clone();
                let handle = app_popup.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = tm.create_tab(&handle, Some(target));
                });
                NewWindowResponse::Deny
            })
            .on_document_title_changed(move |_webview, title| {
                if !title.trim().is_empty() {
                    tm_title.update_tab_title(&app_title, &tab_id_title, title);
                }
            });

        let webview = window
            .add_child(builder, pos, size)
            .map_err(|e| format!("Failed to add child webview: {}", e))?;

        self.attach_native_message_receiver(app, &webview, &tab_label);

        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn attach_native_message_receiver(
        &self,
        app: &AppHandle,
        webview: &tauri::Webview,
        bound_tab_id: &str,
    ) {
        use webview2_com::{
            take_pwstr, ContainsFullScreenElementChangedEventHandler,
            WebMessageReceivedEventHandler, WebResourceResponseReceivedEventHandler,
            WebResourceResponseViewGetContentCompletedHandler,
        };
        use windows_core::{Interface, BOOL, HSTRING, PWSTR};

        let app_msg = app.clone();
        let tm_msg = self.clone();
        let hv_msg = self.history_vault.clone();
        let tab_id_owned = bound_tab_id.to_string();

        let app_fs = app.clone();
        let tm_fs = self.clone();
        let tab_id_fs = bound_tab_id.to_string();

        let app_net = app.clone();
        let tm_net = self.clone();
        let tab_id_net = bound_tab_id.to_string();

        let _ = webview.with_webview(move |platform_wv| unsafe {
            let controller = platform_wv.controller();
            if let Ok(core_wv) = controller.CoreWebView2() {
                let mut reg_token = 0i64;
                let handler = WebMessageReceivedEventHandler::create(Box::new(move |_sender, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        if args.TryGetWebMessageAsString(&mut raw).is_ok() {
                            let msg = take_pwstr(raw);
                            handle_untrusted_webview_message(
                                &app_msg,
                                &tm_msg,
                                &hv_msg,
                                &tab_id_owned,
                                &msg,
                            );
                        }
                    }
                    Ok(())
                }));
                let _ = core_wv.add_WebMessageReceived(&handler, &mut reg_token);

                // Native HTML5 video fullscreen handler (works across same-origin & cross-origin iframes)
                let mut fs_token = 0i64;
                let fs_handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(
                    move |sender, _args| {
                        if let Some(wv) = sender {
                            let mut is_fs = BOOL(0);
                            if wv.ContainsFullScreenElement(&mut is_fs).is_ok() {
                                let entering = is_fs.as_bool();
                                if entering || tm_fs.active_tab_id().as_deref() == Some(tab_id_fs.as_str()) {
                                    tm_fs.set_html_fullscreen(&app_fs, entering);
                                }
                            }
                        }
                        Ok(())
                    },
                ));
                let _ = core_wv.add_ContainsFullScreenElementChanged(&fs_handler, &mut fs_token);

                // Native network-level stream sniffer (captures cross-origin iframes, extensionless HLS/DASH,
                // and disguised playlists like .txt/.png/text/plain whose body starts with #EXTM3U or <MPD)
                if let Ok(core_wv2) = core_wv.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2>() {
                    let mut net_token = 0i64;
                    let net_handler = WebResourceResponseReceivedEventHandler::create(Box::new(
                        move |_sender, args| {
                            if let Some(args) = args {
                                if let (Ok(req), Ok(resp)) = (args.Request(), args.Response()) {
                                    let mut status_code = 0i32;
                                    let _ = resp.StatusCode(&mut status_code);
                                    if status_code != 200 && status_code != 206 {
                                        return Ok(());
                                    }

                                    let mut uri_raw = PWSTR::null();
                                    if req.Uri(&mut uri_raw).is_ok() {
                                        let uri = take_pwstr(uri_raw);
                                        let mut content_type = String::new();
                                        let mut content_length: u64 = 0;
                                        let mut content_range = String::new();
                                        if let Ok(resp_headers) = resp.Headers() {
                                            let mut ct_raw = PWSTR::null();
                                            let ct_name = HSTRING::from("Content-Type");
                                            if resp_headers.GetHeader(&ct_name, &mut ct_raw).is_ok() {
                                                content_type = take_pwstr(ct_raw);
                                            }
                                            let mut cl_raw = PWSTR::null();
                                            let cl_name = HSTRING::from("Content-Length");
                                            if resp_headers.GetHeader(&cl_name, &mut cl_raw).is_ok() {
                                                content_length = take_pwstr(cl_raw).trim().parse::<u64>().unwrap_or(0);
                                            }
                                            let mut cr_raw = PWSTR::null();
                                            let cr_name = HSTRING::from("Content-Range");
                                            if resp_headers.GetHeader(&cr_name, &mut cr_raw).is_ok() {
                                                content_range = take_pwstr(cr_raw);
                                            }
                                        }

                                        let mut referer = String::new();
                                        let mut cookie = String::new();
                                        if let Ok(req_headers) = req.Headers() {
                                            let mut ref_raw = PWSTR::null();
                                            let ref_name = HSTRING::from("Referer");
                                            if req_headers.GetHeader(&ref_name, &mut ref_raw).is_ok() {
                                                referer = take_pwstr(ref_raw);
                                            }
                                            if referer.is_empty() {
                                                let mut orig_raw = PWSTR::null();
                                                let orig_name = HSTRING::from("Origin");
                                                if req_headers.GetHeader(&orig_name, &mut orig_raw).is_ok() {
                                                    referer = take_pwstr(orig_raw);
                                                }
                                            }
                                            let mut ck_raw = PWSTR::null();
                                            let ck_name = HSTRING::from("Cookie");
                                            if req_headers.GetHeader(&ck_name, &mut ck_raw).is_ok() {
                                                cookie = take_pwstr(ck_raw);
                                            }
                                        }
                                        if referer.is_empty() {
                                            if let Some(t_url) = tm_net.tab_url(&tab_id_net) {
                                                if is_valid_http_url(&t_url) {
                                                    referer = t_url;
                                                }
                                            }
                                        }

                                        let classified = classify_network_media_stream(&uri, &content_type)
                                            .or_else(|| classify_ranged_octet_video(&uri, &content_type, &content_range));
                                        if let Some(kind) = classified {
                                            let page_title = tm_net
                                                .tab_title(&tab_id_net)
                                                .unwrap_or_default();
                                            eprintln!("[sniffer] detected {} (header/url) -> {}", kind, uri);
                                            tm_net.record_stream(
                                                &app_net,
                                                DetectedStream {
                                                    tab_id: tab_id_net.clone(),
                                                    url: uri,
                                                    kind,
                                                    referer,
                                                    cookie: truncate_chars(&cookie, MAX_COOKIE_CHARS),
                                                    page_title: truncate_chars(&page_title, MAX_TITLE_CHARS),
                                                },
                                            );
                                        } else if should_sniff_response_body(&uri, &content_type, content_length) {
                                            // Inspect first 256 bytes of disguised/extensionless responses for #EXTM3U or <MPD
                                            let app_b = app_net.clone();
                                            let tm_b = tm_net.clone();
                                            let tab_b = tab_id_net.clone();
                                            let uri_b = uri;
                                            let ref_b = referer;
                                            let ck_b = cookie;
                                            let content_handler = WebResourceResponseViewGetContentCompletedHandler::create(
                                                Box::new(move |res, stream| {
                                                    if res.is_ok() {
                                                        if let Some(stream) = stream {
                                                            let mut buf = [0u8; 256];
                                                            let mut read_bytes = 0u32;
                                                            let hr = stream.Read(
                                                                buf.as_mut_ptr() as *mut core::ffi::c_void,
                                                                buf.len() as u32,
                                                                Some(&mut read_bytes),
                                                            );
                                                            if hr.is_ok() && read_bytes > 0 {
                                                                if let Some(kind) = sniff_manifest_magic(&buf[..read_bytes as usize]) {
                                                                    let page_title = tm_b.tab_title(&tab_b).unwrap_or_default();
                                                                    eprintln!("[sniffer] detected {} (body magic) -> {}", kind, uri_b);
                                                                    tm_b.record_stream(
                                                                        &app_b,
                                                                        DetectedStream {
                                                                            tab_id: tab_b.clone(),
                                                                            url: uri_b.clone(),
                                                                            kind,
                                                                            referer: ref_b.clone(),
                                                                            cookie: truncate_chars(&ck_b, MAX_COOKIE_CHARS),
                                                                            page_title: truncate_chars(&page_title, MAX_TITLE_CHARS),
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                    Ok(())
                                                }),
                                            );
                                            let _ = resp.GetContent(&content_handler);
                                        }
                                    }
                                }
                            }
                            Ok(())
                        },
                    ));
                    let _ = core_wv2.add_WebResourceResponseReceived(&net_handler, &mut net_token);
                }
            }
        });
    }

    #[cfg(not(target_os = "windows"))]
    fn attach_native_message_receiver(
        &self,
        _app: &AppHandle,
        _webview: &tauri::Webview,
        _bound_tab_id: &str,
    ) {
    }

    pub fn create_tab(&self, app: &AppHandle, raw_url: Option<String>) -> Result<TabInfo, String> {
        let raw_str = raw_url.unwrap_or_default();
        if is_allowed_external_scheme(&raw_str) {
            open_external_protocol(&raw_str)?;
            let guard = self.inner.lock().unwrap();
            if let Some(existing) = guard
                .tabs
                .iter()
                .find(|t| t.info.active)
                .or_else(|| guard.tabs.last())
            {
                return Ok(existing.info.clone());
            }
            return Err("Opened external protocol in default OS application".to_string());
        }
        let is_blank_newtab = is_newtab_url(&raw_str);
        let tab_id = format!("tab-{}", Uuid::new_v4().simple());

        // Hide currently active tab webview before creating/activating the new one
        if let Some(prev_id) = self.active_tab_id() {
            if let Some(prev_wv) = app.get_webview(&prev_id) {
                let _ = prev_wv.hide();
            }
        }

        let (url_str, title, favicon) = if is_blank_newtab {
            // Do NOT spawn a WebView2 HWND so the Svelte start/new-tab screen is shown cleanly
            (NEWTAB_URL.to_string(), "New Tab".to_string(), None)
        } else if let Some((pdf_url, pdf_name)) = normalize_local_pdf_url(&raw_str) {
            self.spawn_child_webview(app, &tab_id, &pdf_url)?;
            (pdf_url, pdf_name, None)
        } else {
            let engine = self.get_search_engine();
            let normalized = Self::normalize_url_with_engine(&raw_str, &engine);
            let fav = Self::first_party_favicon(&normalized);
            self.spawn_child_webview(app, &tab_id, &normalized)?;
            (normalized.clone(), normalized, fav)
        };

        let info = TabInfo {
            id: tab_id.clone(),
            title,
            url: url_str,
            favicon,
            active: true,
            sleeping: false,
        };

        {
            let mut guard = self.inner.lock().unwrap();
            for entry in &mut guard.tabs {
                entry.info.active = false;
            }
            guard.tabs.push(TabEntry {
                info: info.clone(),
                last_active: Instant::now(),
                playing_media: false,
                dirty_form: false,
            });
            guard.active_tab_id = Some(tab_id);
        }

        self.emit_tabs_updated(app);
        Ok(info)
    }

    pub fn switch_tab(&self, app: &AppHandle, tab_id: &str) -> Result<(), String> {
        let (prev_active, target_url, was_sleeping) = {
            let guard = self.inner.lock().unwrap();
            let prev = guard.active_tab_id.clone();
            let entry = guard
                .tabs
                .iter()
                .find(|t| t.info.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {}", tab_id))?;
            (prev, entry.info.url.clone(), entry.info.sleeping)
        };

        if self.is_fullscreen() && prev_active.as_deref() != Some(tab_id) {
            self.set_html_fullscreen(app, false);
        }

        if let Some(prev_id) = prev_active {
            if prev_id != tab_id {
                if let Some(prev_wv) = app.get_webview(&prev_id) {
                    let _ = prev_wv.hide();
                }
            }
        }

        let target_is_newtab = is_newtab_url(&target_url);

        // Recreate webview seamlessly if tab was discarded/sleeping (skip for serna://newtab)
        if !target_is_newtab && (was_sleeping || app.get_webview(tab_id).is_none()) {
            self.spawn_child_webview(app, tab_id, &target_url)?;
        }

        {
            let mut guard = self.inner.lock().unwrap();
            for entry in &mut guard.tabs {
                if entry.info.id == tab_id {
                    entry.info.active = true;
                    entry.info.sleeping = false;
                    entry.last_active = Instant::now();
                } else {
                    entry.info.active = false;
                }
            }
            guard.active_tab_id = Some(tab_id.to_string());
        }

        if !target_is_newtab {
            self.resize_active_webview(app, self.is_sidebar_open())?;
            if let Some(wv) = app.get_webview(tab_id) {
                let _ = wv.show();
                let _ = wv.set_focus();
            }
        }

        self.emit_tabs_updated(app);
        Ok(())
    }

    pub fn close_tab(&self, app: &AppHandle, tab_id: &str) -> Result<(), String> {
        if self.is_fullscreen() && self.active_tab_id().as_deref() == Some(tab_id) {
            self.set_html_fullscreen(app, false);
        }
        if let Some(wv) = app.get_webview(tab_id) {
            let _ = wv.hide();
            if let Err(e) = wv.close() {
                eprintln!("[serna] wv.close() error for {}: {}", tab_id, e);
            }
        }

        let next_to_activate: Option<String> = {
            let mut guard = self.inner.lock().unwrap();
            let pos = guard.tabs.iter().position(|t| t.info.id == tab_id);
            if let Some(idx) = pos {
                guard.tabs.remove(idx);
                guard.snapshots.remove(tab_id);
            }
            if guard.active_tab_id.as_deref() == Some(tab_id) {
                guard.active_tab_id = None;
                let pick = pos
                    .and_then(|i| {
                        if guard.tabs.is_empty() {
                            None
                        } else {
                            let target = i.min(guard.tabs.len() - 1);
                            Some(guard.tabs[target].info.id.clone())
                        }
                    })
                    .or_else(|| guard.tabs.last().map(|t| t.info.id.clone()));
                pick
            } else {
                None
            }
        };

        if let Some(next_id) = next_to_activate {
            self.switch_tab(app, &next_id)?;
        } else {
            let is_empty = self.inner.lock().unwrap().tabs.is_empty();
            if is_empty {
                // Always keep at least one tab open (fresh start page)
                self.create_tab(app, None)?;
            } else {
                self.emit_tabs_updated(app);
            }
        }

        Ok(())
    }

    pub fn next_tab(&self, app: &AppHandle) -> Result<(), String> {
        let next_id = {
            let guard = self.inner.lock().unwrap();
            if guard.tabs.len() <= 1 {
                return Ok(());
            }
            let cur_idx = guard
                .tabs
                .iter()
                .position(|t| Some(&t.info.id) == guard.active_tab_id.as_ref())
                .unwrap_or(0);
            let next_idx = (cur_idx + 1) % guard.tabs.len();
            guard.tabs[next_idx].info.id.clone()
        };
        self.switch_tab(app, &next_id)
    }

    pub fn prev_tab(&self, app: &AppHandle) -> Result<(), String> {
        let prev_id = {
            let guard = self.inner.lock().unwrap();
            if guard.tabs.len() <= 1 {
                return Ok(());
            }
            let cur_idx = guard
                .tabs
                .iter()
                .position(|t| Some(&t.info.id) == guard.active_tab_id.as_ref())
                .unwrap_or(0);
            let len = guard.tabs.len();
            let prev_idx = (cur_idx + len - 1) % len;
            guard.tabs[prev_idx].info.id.clone()
        };
        self.switch_tab(app, &prev_id)
    }

    pub fn navigate_tab(&self, app: &AppHandle, tab_id: Option<String>, raw_url: &str) -> Result<(), String> {
        if is_allowed_external_scheme(raw_url) {
            return open_external_protocol(raw_url);
        }

        let Some(target_id) = tab_id.or_else(|| self.active_tab_id()) else {
            self.create_tab(app, Some(raw_url.to_string()))?;
            return Ok(());
        };

        if is_newtab_url(raw_url) {
            if let Some(wv) = app.get_webview(&target_id) {
                let _ = wv.hide();
                let _ = wv.close();
            }
            self.clear_snapshot(&target_id);
            self.update_tab_url(app, &target_id, NEWTAB_URL.to_string(), None);
            self.update_tab_title(app, &target_id, "New Tab".to_string());
            return Ok(());
        }

        let (url_str, local_title) = if let Some((pdf_url, pdf_name)) = normalize_local_pdf_url(raw_url) {
            (pdf_url, Some(pdf_name))
        } else {
            let engine = self.get_search_engine();
            (Self::normalize_url_with_engine(raw_url, &engine), None)
        };
        let parsed = Url::parse(&url_str).map_err(|e| e.to_string())?;

        if let Some(wv) = app.get_webview(&target_id) {
            wv.navigate(parsed).map_err(|e| e.to_string())?;
        } else {
            self.spawn_child_webview(app, &target_id, &url_str)?;
        }

        let favicon = if local_title.is_some() {
            None
        } else {
            Self::first_party_favicon(&url_str)
        };
        self.update_tab_url(app, &target_id, url_str, favicon);
        if let Some(title) = local_title {
            self.update_tab_title(app, &target_id, title);
        }
        Ok(())
    }

    pub fn go_back(&self, app: &AppHandle) -> Result<(), String> {
        if let Some(id) = self.active_tab_id() {
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.eval("window.history.back();");
            }
        }
        Ok(())
    }

    pub fn go_forward(&self, app: &AppHandle) -> Result<(), String> {
        if let Some(id) = self.active_tab_id() {
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.eval("window.history.forward();");
            }
        }
        Ok(())
    }

    pub fn reload_active_tab(&self, app: &AppHandle) -> Result<(), String> {
        if let Some(id) = self.active_tab_id() {
            if let Some(wv) = app.get_webview(&id) {
                let _ = wv.eval("window.location.reload();");
            }
        }
        Ok(())
    }

    pub fn resize_active_webview(&self, app: &AppHandle, sidebar_open: bool) -> Result<(), String> {
        let fullscreen = {
            let mut guard = self.inner.lock().unwrap();
            guard.sidebar_open = sidebar_open;
            guard.fullscreen
        };
        let (pos, size) = Self::compute_bounds(app, sidebar_open, fullscreen);
        if let Some(active_id) = self.active_tab_id() {
            if let Some(wv) = app.get_webview(&active_id) {
                let _ = wv.set_position(pos);
                let _ = wv.set_size(size);
            }
        }
        Ok(())
    }

    pub fn update_tab_url(&self, app: &AppHandle, tab_id: &str, url: String, favicon: Option<String>) {
        if self.history_vault.is_sensitive_url(&url) {
            self.clear_snapshot(tab_id);
        }
        let changed = {
            let mut guard = self.inner.lock().unwrap();
            if let Some(entry) = guard.tabs.iter_mut().find(|t| t.info.id == tab_id) {
                if entry.info.url != url {
                    entry.playing_media = false;
                    entry.dirty_form = false;
                }
                entry.info.url = url;
                if favicon.is_some() {
                    entry.info.favicon = favicon;
                }
                true
            } else {
                false
            }
        };
        if changed {
            self.emit_tabs_updated(app);
        }
    }

    pub fn update_tab_title(&self, app: &AppHandle, tab_id: &str, title: String) {
        let changed = {
            let mut guard = self.inner.lock().unwrap();
            if let Some(entry) = guard.tabs.iter_mut().find(|t| t.info.id == tab_id) {
                entry.info.title = title;
                true
            } else {
                false
            }
        };
        if changed {
            self.emit_tabs_updated(app);
        }
    }

    pub fn update_tab_activity(&self, tab_id: &str, playing_media: bool, dirty_form: bool) {
        let mut guard = self.inner.lock().unwrap();
        if let Some(entry) = guard.tabs.iter_mut().find(|t| t.info.id == tab_id) {
            entry.playing_media = playing_media;
            entry.dirty_form = dirty_form;
            if playing_media || dirty_form {
                entry.last_active = Instant::now();
            }
        }
    }

    pub fn save_session(&self) {
        let tabs: Vec<PersistedTab> = {
            let guard = self.inner.lock().unwrap();
            guard
                .tabs
                .iter()
                .filter(|t| is_valid_http_url(&t.info.url))
                .map(|t| PersistedTab {
                    url: t.info.url.clone(),
                    title: t.info.title.clone(),
                    active: t.info.active,
                })
                .collect()
        };
        let path = session_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&tabs) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }

    /// Restores the previous session's tabs (active tab live, background tabs sleeping for zero startup overhead).
    /// Falls back to opening a single start tab if no saved session exists.
    pub fn restore_or_create_initial_tab(&self, app: &AppHandle) -> Result<(), String> {
        let path = session_file_path();
        let saved: Vec<PersistedTab> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let valid: Vec<PersistedTab> = saved
            .into_iter()
            .filter(|t| is_valid_http_url(&t.url))
            .take(50)
            .collect();

        if valid.is_empty() {
            let _ = self.create_tab(app, None)?;
            return Ok(());
        }

        let active_idx = valid
            .iter()
            .position(|t| t.active)
            .unwrap_or(valid.len() - 1);

        let mut active_id_to_spawn = String::new();
        let mut active_url_to_spawn = String::new();

        {
            let mut guard = self.inner.lock().unwrap();
            for (idx, item) in valid.into_iter().enumerate() {
                let tab_id = format!("tab-{}", Uuid::new_v4().simple());
                let is_active = idx == active_idx;
                let favicon = Self::first_party_favicon(&item.url);
                if is_active {
                    active_id_to_spawn = tab_id.clone();
                    active_url_to_spawn = item.url.clone();
                }
                guard.tabs.push(TabEntry {
                    info: TabInfo {
                        id: tab_id,
                        title: if item.title.is_empty() {
                            item.url.clone()
                        } else {
                            item.title
                        },
                        url: item.url,
                        favicon,
                        active: is_active,
                        sleeping: !is_active,
                    },
                    last_active: Instant::now(),
                    playing_media: false,
                    dirty_form: false,
                });
            }
            guard.active_tab_id = Some(active_id_to_spawn.clone());
        }

        if let Err(e) = self.spawn_child_webview(app, &active_id_to_spawn, &active_url_to_spawn) {
            eprintln!("[serna] failed to restore active tab webview: {}", e);
        }
        self.emit_tabs_updated(app);
        Ok(())
    }

    pub fn emit_tabs_updated(&self, app: &AppHandle) {
        let tabs = self.list_tabs();
        let _ = app.emit("tabs-updated", tabs);
        self.save_session();
    }

    /// Background Tokio task that discards (closes) WebViews inactive for >5 minutes
    /// while preserving their url, title, and favicon in Rust state.
    pub fn start_ram_saver_task(&self, app: AppHandle) {
        let tm = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            loop {
                interval.tick().await;
                let to_discard: Vec<String> = {
                    let mut guard = tm.inner.lock().unwrap();
                    let active_id = guard.active_tab_id.clone();
                    let now = Instant::now();
                    let mut ids = Vec::new();
                    for entry in &mut guard.tabs {
                        if Some(&entry.info.id) == active_id.as_ref() {
                            entry.last_active = now;
                            continue;
                        }
                        if should_discard_tab(
                            entry,
                            active_id.as_deref(),
                            now,
                            Duration::from_secs(IDLE_DISCARD_SECS),
                        ) {
                            entry.info.sleeping = true;
                            ids.push(entry.info.id.clone());
                        }
                    }
                    ids
                };

                if !to_discard.is_empty() {
                    for id in &to_discard {
                        if let Some(wv) = app.get_webview(id) {
                            let _ = wv.close();
                        }
                    }
                    tm.emit_tabs_updated(&app);
                }
            }
        });
    }
}

/// Classifies a network HTTP/HTTPS response into a downloadable media stream kind
/// (`m3u8`, `mpd`, `mp4`, `webm`) by inspecting BOTH URL patterns and response `Content-Type`.
/// Captures cross-origin iframe players and extensionless HLS/DASH playlists while ignoring
/// individual segments (`.ts`, `.m4s`), subtitles, images, scripts, and styles.
pub fn classify_network_media_stream(raw_url: &str, content_type: &str) -> Option<String> {
    if !is_valid_http_url(raw_url) {
        return None;
    }
    let lower_url = raw_url.to_ascii_lowercase();
    let path_only = lower_url
        .split('?')
        .next()
        .unwrap_or(&lower_url)
        .split('#')
        .next()
        .unwrap_or(&lower_url);

    // Ignore static assets & individual HLS/DASH media segments
    const IGNORED_EXTS: &[&str] = &[
        ".jpg", ".jpeg", ".png", ".webp", ".gif", ".svg", ".ico", ".css", ".js", ".mjs",
        ".woff", ".woff2", ".ttf", ".ts", ".m4s", ".m4a", ".vtt", ".srt", ".key",
    ];
    if IGNORED_EXTS.iter().any(|ext| path_only.ends_with(ext)) {
        return None;
    }

    let ct = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    // 1. Authoritative Content-Type detection (catches extensionless / obfuscated player URLs)
    if ct == "application/vnd.apple.mpegurl"
        || ct == "application/x-mpegurl"
        || ct == "audio/mpegurl"
        || ct == "audio/x-mpegurl"
    {
        return Some("m3u8".to_string());
    }
    if ct == "application/dash+xml" {
        return Some("mpd".to_string());
    }
    if ct == "video/mp4" {
        return Some("mp4".to_string());
    }
    if ct == "video/webm" {
        return Some("webm".to_string());
    }
    if ct.starts_with("video/") && ct != "video/mp2t" {
        return Some("mp4".to_string());
    }

    // 2. URL extension / query fallback (some CDNs serve .m3u8/.mpd as text/plain or octet-stream)
    if path_only.ends_with(".m3u8")
        || lower_url.contains(".m3u8?")
        || lower_url.contains("mpegurl")
        || lower_url.contains("format=m3u8")
        || lower_url.contains("type=m3u8")
    {
        return Some("m3u8".to_string());
    }
    if path_only.ends_with(".mpd") || lower_url.contains(".mpd?") {
        return Some("mpd".to_string());
    }
    if path_only.ends_with(".mp4") || lower_url.contains(".mp4?") {
        return Some("mp4".to_string());
    }
    if path_only.ends_with(".webm") || lower_url.contains(".webm?") {
        return Some("webm".to_string());
    }

    None
}

/// Detects progressive video streams disguised as `application/octet-stream` using `206 Partial Content`
/// with a `Content-Range` total size >= 2 MB (e.g. `bytes 0-1048575/524288000`).
pub fn classify_ranged_octet_video(raw_url: &str, content_type: &str, content_range: &str) -> Option<String> {
    if !is_valid_http_url(raw_url) || content_range.is_empty() {
        return None;
    }
    let ct = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if ct != "application/octet-stream" && ct != "binary/octet-stream" && !ct.is_empty() {
        return None;
    }
    let total_bytes = content_range
        .rsplit('/')
        .next()
        .and_then(|s| s.trim().parse::<u64>().ok())?;
    if total_bytes >= 2 * 1024 * 1024 {
        return Some("mp4".to_string());
    }
    None
}

/// Returns true when a response is small and plausibly a disguised HLS/DASH manifest
/// (e.g. `.txt`, `.png`, extensionless, `text/plain`, `application/octet-stream`, or disguised `text/html`)
/// whose first bytes should be inspected for `#EXTM3U` or `<MPD`.
pub fn should_sniff_response_body(raw_url: &str, content_type: &str, content_length: u64) -> bool {
    if !is_valid_http_url(raw_url) || content_length > 1_048_576 {
        return false;
    }
    let lower_url = raw_url.to_ascii_lowercase();
    let path_only = lower_url
        .split('?')
        .next()
        .unwrap_or(&lower_url)
        .split('#')
        .next()
        .unwrap_or(&lower_url);

    const NEVER_SNIFF_EXTS: &[&str] = &[
        ".js", ".mjs", ".css", ".woff", ".woff2", ".ttf", ".otf", ".svg", ".ico",
        ".ts", ".m4s", ".vtt", ".srt", ".webp", ".gif", ".json",
    ];
    if NEVER_SNIFF_EXTS.iter().any(|ext| path_only.ends_with(ext)) {
        return false;
    }

    let ct = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    if ct.starts_with("text/css")
        || ct.starts_with("application/javascript")
        || ct.starts_with("text/javascript")
        || ct.starts_with("application/json")
        || ct.starts_with("font/")
        || ct.starts_with("audio/")
        || ct == "video/mp2t"
    {
        return false;
    }

    // Disguised playlists commonly use text/plain, octet-stream, xml, or empty Content-Type
    if ct.is_empty()
        || ct == "text/plain"
        || ct == "application/octet-stream"
        || ct == "binary/octet-stream"
        || ct == "application/xml"
        || ct == "text/xml"
    {
        return true;
    }

    // Some Cloudflare/proxy CDNs serve #EXTM3U playlists with Content-Type: text/html
    if ct == "text/html"
        && content_length <= 262_144
        && !path_only.ends_with(".html")
        && !path_only.ends_with(".htm")
    {
        return true;
    }

    // Some streaming sites even disguise #EXTM3U as image/png or image/jpeg under player/CDN paths
    if ct.starts_with("image/")
        && (lower_url.contains("hls")
            || lower_url.contains("m3u")
            || lower_url.contains("master")
            || lower_url.contains("playlist")
            || lower_url.contains("stream")
            || lower_url.contains("index")
            || lower_url.contains("manifest")
            || lower_url.contains("video")
            || lower_url.contains("play")
            || lower_url.contains("vod")
            || lower_url.contains("embed")
            || lower_url.contains("cdn")
            || lower_url.contains("edge")
            || lower_url.contains("chunk")
            || lower_url.contains("media"))
    {
        return true;
    }

    false
}

/// Inspects the leading bytes of an HTTP response body to detect HLS (`#EXTM3U`) or DASH (`<MPD`).
pub fn sniff_manifest_magic(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with("#EXTM3U") {
        return Some("m3u8".to_string());
    }
    if trimmed.starts_with("<MPD") || (trimmed.starts_with("<?xml") && trimmed.contains("<MPD")) {
        return Some("mpd".to_string());
    }
    None
}

fn compute_bounds_for_size(
    win_w: f64,
    win_h: f64,
    sidebar_open: bool,
    fullscreen: bool,
) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    if fullscreen {
        return (
            LogicalPosition::new(0.0, 0.0),
            LogicalSize::new(win_w.max(200.0), win_h.max(200.0)),
        );
    }
    let sidebar_w = if sidebar_open { RIGHT_SIDEBAR_WIDTH } else { 0.0 };
    let width = (win_w - sidebar_w).max(200.0);
    let height = (win_h - TOP_CHROME_HEIGHT).max(200.0);

    (
        LogicalPosition::new(0.0, TOP_CHROME_HEIGHT),
        LogicalSize::new(width, height),
    )
}

const MAX_WEBVIEW_MSG_BYTES: usize = 65_536;
const MAX_URL_BYTES: usize = 2048;
const MAX_TITLE_CHARS: usize = 256;
const MAX_TEXT_CHARS: usize = 16_000;
const MAX_COOKIE_CHARS: usize = 4096;

#[derive(Deserialize)]
struct UntrustedWebviewEnvelope {
    #[serde(default)]
    __serna_msg: bool,
    kind: String,
    data: serde_json::Value,
}

#[derive(Deserialize)]
struct UntrustedStreamPayload {
    url: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    referer: String,
    #[serde(default)]
    cookie: String,
    #[serde(default)]
    page_title: String,
}

#[derive(Deserialize)]
struct UntrustedShortcutPayload {
    action: String,
}

#[derive(Deserialize)]
struct UntrustedUrlPayload {
    url: String,
    #[serde(default)]
    title: String,
}

#[derive(Deserialize)]
struct UntrustedContentPayload {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    has_password_field: bool,
}

#[derive(Deserialize)]
struct UntrustedActivityPayload {
    #[serde(default)]
    playing_media: bool,
    #[serde(default)]
    dirty_form: bool,
}

fn should_discard_tab(
    entry: &TabEntry,
    active_tab_id: Option<&str>,
    now: Instant,
    idle_limit: Duration,
) -> bool {
    if active_tab_id == Some(entry.info.id.as_str()) {
        return false;
    }
    if is_newtab_url(&entry.info.url) || entry.info.sleeping || entry.playing_media || entry.dirty_form {
        return false;
    }
    now.duration_since(entry.last_active) >= idle_limit
}

fn is_valid_http_url(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_URL_BYTES {
        return false;
    }
    Url::parse(raw)
        .map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .unwrap_or(false)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

/// Handles messages arriving from WebView2's native `window.chrome.webview.postMessage` channel.
/// Treats EVERY incoming message as completely untrusted page input:
/// - `bound_tab_id` comes strictly from the Rust closure bound to that WebView (never from JS).
/// - Strict size limits, URL scheme validation, and action allowlists are enforced.
/// - Zero privileged browser operations (navigate, open URL, history search, AdBlock/DPI toggle) exist here.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn handle_untrusted_webview_message(
    app: &AppHandle,
    tm: &TabManager,
    hv: &HistoryVault,
    bound_tab_id: &str,
    raw_msg: &str,
) {
    if raw_msg.len() > MAX_WEBVIEW_MSG_BYTES {
        return;
    }
    let Ok(env) = serde_json::from_str::<UntrustedWebviewEnvelope>(raw_msg) else {
        return;
    };
    if !env.__serna_msg {
        return;
    }

    match env.kind.as_str() {
        "stream" => {
            let Ok(p) = serde_json::from_value::<UntrustedStreamPayload>(env.data) else {
                return;
            };
            if !is_valid_http_url(&p.url) {
                return;
            }
            let kind = match p.kind.to_ascii_lowercase().as_str() {
                "m3u8" | "mpd" | "mp4" | "webm" => p.kind.to_ascii_lowercase(),
                _ => "stream".to_string(),
            };
            let referer = if is_valid_http_url(&p.referer) {
                p.referer
            } else {
                String::new()
            };
            tm.record_stream(
                app,
                DetectedStream {
                    tab_id: bound_tab_id.to_string(),
                    url: p.url,
                    kind,
                    referer,
                    cookie: truncate_chars(&p.cookie, MAX_COOKIE_CHARS),
                    page_title: truncate_chars(&p.page_title, MAX_TITLE_CHARS),
                },
            );
        }
        "shortcut" => {
            // Only the currently focused/active tab may trigger keyboard shortcuts
            if tm.active_tab_id().as_deref() != Some(bound_tab_id) {
                return;
            }
            let Ok(p) = serde_json::from_value::<UntrustedShortcutPayload>(env.data) else {
                return;
            };
            match p.action.as_str() {
                "new-tab" => {
                    let _ = tm.create_tab(app, None);
                }
                "close-tab" => {
                    let _ = tm.close_tab(app, bound_tab_id);
                }
                "next-tab" => {
                    let _ = tm.next_tab(app);
                }
                "prev-tab" => {
                    let _ = tm.prev_tab(app);
                }
                "reload" => {
                    let _ = tm.reload_active_tab(app);
                }
                "toggle-history" => {
                    let _ = app.emit("shortcut-toggle-history", ());
                }
                _ => {}
            }
        }
        "url" => {
            let Ok(p) = serde_json::from_value::<UntrustedUrlPayload>(env.data) else {
                return;
            };
            if !is_valid_http_url(&p.url) {
                return;
            }
            let favicon = TabManager::first_party_favicon(&p.url);
            tm.update_tab_url(app, bound_tab_id, p.url, favicon);
            tm.sync_tab_adblock_flag(app, bound_tab_id);
            let title = truncate_chars(p.title.trim(), MAX_TITLE_CHARS);
            if !title.is_empty() {
                tm.update_tab_title(app, bound_tab_id, title);
            }
        }
        "content" => {
            let Ok(p) = serde_json::from_value::<UntrustedContentPayload>(env.data) else {
                return;
            };
            if !is_valid_http_url(&p.url) {
                return;
            }
            if p.has_password_field || hv.is_sensitive_url(&p.url) {
                tm.clear_snapshot(bound_tab_id);
                return;
            }
            let title = truncate_chars(p.title.trim(), MAX_TITLE_CHARS);
            let text = truncate_chars(&p.text, MAX_TEXT_CHARS);
            hv.record_page(&p.url, &title, &text, false);
            tm.record_snapshot(PageContentSnapshot {
                tab_id: bound_tab_id.to_string(),
                title,
                url: p.url,
                text,
            });
        }
        "activity" => {
            let Ok(p) = serde_json::from_value::<UntrustedActivityPayload>(env.data) else {
                return;
            };
            tm.update_tab_activity(bound_tab_id, p.playing_media, p.dirty_form);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_network_stream_classifier_handles_content_types_and_ignores_segments() {
        // Extensionless HLS playlist served from cross-origin embed player
        assert_eq!(
            classify_network_media_stream(
                "https://cdn.player.example/stream/9f8a7b6c?token=xyz",
                "application/vnd.apple.mpegurl; charset=utf-8"
            ),
            Some("m3u8".to_string())
        );
        // Extensionless DASH manifest
        assert_eq!(
            classify_network_media_stream(
                "https://cdn.player.example/manifest",
                "application/dash+xml"
            ),
            Some("mpd".to_string())
        );
        // HLS served as text/plain
        assert_eq!(
            classify_network_media_stream(
                "https://edge.cdn.example/hls/master.m3u8?e=123",
                "text/plain"
            ),
            Some("m3u8".to_string())
        );
        // Direct MP4 video
        assert_eq!(
            classify_network_media_stream("https://cdn.example/v/1080", "video/mp4"),
            Some("mp4".to_string())
        );
        // Segments & static assets must be ignored
        assert_eq!(
            classify_network_media_stream("https://edge.cdn.example/seg001.ts", "video/mp2t"),
            None
        );
        assert_eq!(
            classify_network_media_stream("https://edge.cdn.example/chunk.m4s", "video/iso.segment"),
            None
        );
        assert_eq!(
            classify_network_media_stream("https://edge.cdn.example/poster.jpg", "image/jpeg"),
            None
        );

        // Disguised #EXTM3U / <MPD body sniffing
        assert!(should_sniff_response_body(
            "https://cdn.player.example/hls/master.txt?k=1",
            "text/plain",
            4096
        ));
        assert!(should_sniff_response_body(
            "https://cdn.player.example/hls/playlist.png",
            "image/png",
            2048
        ));
        assert!(!should_sniff_response_body(
            "https://cdn.player.example/app.js",
            "application/javascript",
            4096
        ));
        assert_eq!(
            sniff_manifest_magic(b"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-STREAM-INF:BANDWIDTH=1000000"),
            Some("m3u8".to_string())
        );
        assert_eq!(
            sniff_manifest_magic(b"<?xml version=\"1.0\"?><MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\">"),
            Some("mpd".to_string())
        );
        assert_eq!(sniff_manifest_magic(b"<html><body>hello</body></html>"), None);
    }

    #[test]
    fn test_fullscreen_bounds_cover_top_chrome_and_sidebar() {
        let (pos_norm, size_norm) = compute_bounds_for_size(1920.0, 1080.0, true, false);
        assert_eq!(pos_norm.x, 0.0);
        assert_eq!(pos_norm.y, TOP_CHROME_HEIGHT);
        assert_eq!(size_norm.width, 1920.0 - RIGHT_SIDEBAR_WIDTH);
        assert_eq!(size_norm.height, 1080.0 - TOP_CHROME_HEIGHT);

        let (pos_fs, size_fs) = compute_bounds_for_size(1920.0, 1080.0, true, true);
        assert_eq!(pos_fs.x, 0.0);
        assert_eq!(pos_fs.y, 0.0);
        assert_eq!(size_fs.width, 1920.0);
        assert_eq!(size_fs.height, 1080.0);
    }

    #[test]
    fn test_oauth_and_blank_popups_are_allowed_natively() {
        assert!(should_allow_native_popup("about:blank", false));
        assert!(should_allow_native_popup("https://accounts.google.com/o/oauth2/v2/auth", false));
        assert!(should_allow_native_popup("https://example.com/pay", true));
        assert!(!should_allow_native_popup("https://example.com/article", false));
    }

    #[test]
    fn test_proxy_args_block_webrtc_non_proxied_udp_leaks() {
        assert!(PROXY_BROWSER_ARGS.contains("--force-webrtc-ip-handling-policy=disable_non_proxied_udp"));
        assert!(PROXY_BROWSER_ARGS.contains("MAP * ~NOTFOUND"));
    }

    #[test]
    fn test_hibernation_skips_playing_media_and_dirty_forms() {
        let now = Instant::now();
        let old = now - Duration::from_secs(600);
        let limit = Duration::from_secs(IDLE_DISCARD_SECS);

        let make_entry = |id: &str, playing: bool, dirty: bool| TabEntry {
            info: TabInfo {
                id: id.to_string(),
                title: id.to_string(),
                url: "https://example.com".to_string(),
                favicon: None,
                active: false,
                sleeping: false,
            },
            last_active: old,
            playing_media: playing,
            dirty_form: dirty,
        };

        let idle_tab = make_entry("tab-idle", false, false);
        let media_tab = make_entry("tab-music", true, false);
        let form_tab = make_entry("tab-form", false, true);

        assert!(should_discard_tab(&idle_tab, Some("tab-active"), now, limit));
        assert!(!should_discard_tab(&media_tab, Some("tab-active"), now, limit));
        assert!(!should_discard_tab(&form_tab, Some("tab-active"), now, limit));
        assert!(!should_discard_tab(&idle_tab, Some("tab-idle"), now, limit));
    }

    #[test]
    fn test_normalize_url_encodes_special_search_chars() {
        let out = TabManager::normalize_url("C# & .NET 100%");
        let parsed = Url::parse(&out).expect("valid search url");
        let q = parsed
            .query_pairs()
            .find(|(k, _)| k == "q")
            .map(|(_, v)| v.into_owned());
        assert_eq!(q.as_deref(), Some("C# & .NET 100%"));
        assert!(out.contains("C%23"));
        assert!(out.contains("%26"));
    }

    #[test]
    fn test_first_party_favicon_never_leaks_to_google() {
        let fav = TabManager::first_party_favicon("https://example.org/docs/page").unwrap();
        assert_eq!(fav, "https://example.org/favicon.ico");
        assert!(!fav.contains("google.com"));
        assert!(TabManager::first_party_favicon("javascript:alert(1)").is_none());
    }

    #[test]
    fn test_is_valid_http_url_rejects_dangerous_schemes() {
        assert!(is_valid_http_url("https://example.com/video.m3u8"));
        assert!(is_valid_http_url("http://example.org/watch"));
        assert!(!is_valid_http_url("javascript:alert(1)"));
        assert!(!is_valid_http_url("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_valid_http_url("data:text/html,<h1>x</h1>"));
        assert!(!is_valid_http_url(""));
        assert!(!is_valid_http_url(&format!("https://example.com/{}", "a".repeat(3000))));
    }

    #[test]
    fn test_init_script_contains_zero_secrets_or_bridge_urls() {
        // Ensure any legacy v0/v1 YouTube script on the machine is migrated first
        crate::userscripts::ensure_default_scripts();

        let js_on = build_init_script(true);
        assert!(!js_on.contains("10811"), "init script must not reference bridge port 10811");
        assert!(!js_on.contains("10809"), "init script must not reference control port 10809");
        assert!(!js_on.contains("BRIDGE_TOKEN"), "init script must not contain any secret token");
        assert!(!js_on.contains("?token="), "init script must not pass tokens in URLs");
        assert!(js_on.contains("window.chrome.webview.postMessage"));
        assert!(js_on.contains("window.__SERNA_ADBLOCK_ENABLED__ = true;"));

        let js_off = build_init_script(false);
        assert!(js_off.contains("window.__SERNA_ADBLOCK_ENABLED__ = false;"));
    }

    #[test]
    fn test_get_active_content_redacts_sensitive_and_excluded_sites() {
        let tmp_dir = std::env::temp_dir().join(format!("serna-mcp-redact-{}", uuid::Uuid::new_v4()));
        let hv = HistoryVault::with_dir(tmp_dir.clone());
        hv.add_excluded_domain("intranet.corp.test").unwrap();
        let tm = TabManager::new(hv);

        // Register a mock active tab
        {
            let mut guard = tm.inner.lock().unwrap();
            guard.active_tab_id = Some("tab-1".to_string());
            guard.tabs.push(TabEntry {
                info: TabInfo {
                    id: "tab-1".to_string(),
                    title: "Garanti BBVA".to_string(),
                    url: "https://sub.garantibbva.com.tr/hesap".to_string(),
                    favicon: None,
                    active: true,
                    sleeping: false,
                },
                last_active: Instant::now(),
                playing_media: false,
                dirty_form: false,
            });
        }

        // Attempt to record banking snapshot -> must be ignored & redacted
        tm.record_snapshot(PageContentSnapshot {
            tab_id: "tab-1".to_string(),
            title: "Garanti BBVA".to_string(),
            url: "https://sub.garantibbva.com.tr/hesap".to_string(),
            text: "Bakiye: 999999 TL".to_string(),
        });
        let bank_res = tm.get_active_content();
        assert_eq!(bank_res["text"], "");
        assert_eq!(bank_res["redacted"], true);

        // Webmail must also be redacted
        {
            let mut guard = tm.inner.lock().unwrap();
            guard.tabs[0].info.url = "https://mail.google.com/mail/u/0/#inbox".to_string();
        }
        tm.record_snapshot(PageContentSnapshot {
            tab_id: "tab-1".to_string(),
            title: "Inbox".to_string(),
            url: "https://mail.google.com/mail/u/0/#inbox".to_string(),
            text: "Private email body".to_string(),
        });
        let mail_res = tm.get_active_content();
        assert_eq!(mail_res["text"], "");
        assert_eq!(mail_res["redacted"], true);

        // User-excluded domain must also be redacted
        {
            let mut guard = tm.inner.lock().unwrap();
            guard.tabs[0].info.url = "https://intranet.corp.test/hr".to_string();
        }
        let ex_res = tm.get_active_content();
        assert_eq!(ex_res["text"], "");
        assert_eq!(ex_res["redacted"], true);

        // Normal public docs page must succeed
        {
            let mut guard = tm.inner.lock().unwrap();
            guard.tabs[0].info.url = "https://doc.rust-lang.org/book/".to_string();
        }
        tm.record_snapshot(PageContentSnapshot {
            tab_id: "tab-1".to_string(),
            title: "The Rust Book".to_string(),
            url: "https://doc.rust-lang.org/book/".to_string(),
            text: "Ownership is Rust's most unique feature.".to_string(),
        });
        let ok_res = tm.get_active_content();
        assert_eq!(ok_res["text"], "Ownership is Rust's most unique feature.");
        assert!(ok_res.get("redacted").is_none());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_extended_network_stream_sniffing_rules() {
        assert_eq!(
            classify_network_media_stream("https://cdn.example.com/v/123", "video/quicktime"),
            Some("mp4".to_string())
        );
        assert_eq!(
            classify_network_media_stream("https://cdn.example.com/seg.ts", "video/mp2t"),
            None
        );
        assert_eq!(
            classify_ranged_octet_video(
                "https://cdn.example.com/raw/stream",
                "application/octet-stream",
                "bytes 0-1048575/524288000"
            ),
            Some("mp4".to_string())
        );
        assert_eq!(
            classify_ranged_octet_video(
                "https://cdn.example.com/raw/tiny",
                "application/octet-stream",
                "bytes 0-1023/4096"
            ),
            None
        );
        assert!(should_sniff_response_body(
            "https://cdn.example.com/v2/manifest987",
            "text/html; charset=utf-8",
            4096
        ));
        assert!(!should_sniff_response_body(
            "https://example.com/index.html",
            "text/html; charset=utf-8",
            4096
        ));
        assert!(should_sniff_response_body(
            "https://edge.example.com/play/a8f92c.png",
            "image/png",
            2048
        ));
    }

    #[test]
    fn test_is_allowed_external_scheme_accepts_safe_protocols() {
        assert!(is_allowed_external_scheme(
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Ubuntu&tr=udp://tracker.example.org:6969"
        ));
        assert!(is_allowed_external_scheme(
            "  MAGNET:?xt=urn:btih:abcdef1234567890&tr=udp://tracker.example.org:6969  "
        ));
        assert!(is_allowed_external_scheme("mailto:user@example.com?subject=Hi"));
        assert!(is_allowed_external_scheme("tel:+905551234567"));
    }

    #[test]
    fn test_is_allowed_external_scheme_rejects_dangerous_and_malformed_uris() {
        assert!(!is_allowed_external_scheme("javascript:alert(1)"));
        assert!(!is_allowed_external_scheme("file:///C:/Windows/System32/cmd.exe"));
        assert!(!is_allowed_external_scheme("data:text/html,<script>alert(1)</script>"));
        assert!(!is_allowed_external_scheme("ms-msdt:/id PCWDiagnostic"));
        assert!(!is_allowed_external_scheme("vbscript:msgbox(1)"));
        assert!(!is_allowed_external_scheme("blob:https://example.com/1234"));
        assert!(!is_allowed_external_scheme("about:blank"));
        assert!(!is_allowed_external_scheme("https://example.com"));
        assert!(!is_allowed_external_scheme("http://example.com"));
        assert!(!is_allowed_external_scheme("serna://newtab"));
        assert!(!is_allowed_external_scheme("example.com"));
        assert!(!is_allowed_external_scheme("magnet:"));
        assert!(!is_allowed_external_scheme(""));
        assert!(!is_allowed_external_scheme("magnet:?xt=urn:btih:abc\r\n&tr=udp://x"));
        assert!(!is_allowed_external_scheme("magnet:?xt=urn:btih:abc\0"));
        assert!(open_external_protocol("javascript:alert(1)").is_err());
        assert!(open_external_protocol("ms-msdt:/id PCWDiagnostic").is_err());
    }

    #[test]
    fn test_normalize_url_preserves_domains_and_search_queries() {
        assert_eq!(TabManager::normalize_url("example.com"), "https://example.com");
        assert_eq!(
            TabManager::normalize_url("https://example.com/path?a=1&b=2"),
            "https://example.com/path?a=1&b=2"
        );
        let search = TabManager::normalize_url("rust programming");
        assert!(search.starts_with("https://duckduckgo.com/?q=rust+programming"));

        assert_eq!(
            TabManager::normalize_url_with_engine("rust lang", "google"),
            "https://www.google.com/search?q=rust+lang"
        );
        assert_eq!(
            TabManager::normalize_url_with_engine("rust lang", "brave"),
            "https://search.brave.com/search?q=rust+lang"
        );
        assert_eq!(
            TabManager::normalize_url_with_engine("rust lang", "startpage"),
            "https://www.startpage.com/do/search?q=rust+lang"
        );
        assert_eq!(
            TabManager::normalize_url_with_engine("rust lang", "bing"),
            "https://www.bing.com/search?q=rust+lang"
        );
    }

    #[test]
    fn test_local_pdf_validator_allows_only_existing_pdfs() {
        let dir = std::env::temp_dir().join(format!("serna-pdf-test-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let pdf_path = dir.join("sample.pdf");
        let html_path = dir.join("evil.html");
        std::fs::write(&pdf_path, b"%PDF-1.4\n").unwrap();
        std::fs::write(&html_path, b"<script>alert(1)</script>").unwrap();

        let ok = normalize_local_pdf_url(pdf_path.to_str().unwrap());
        assert!(ok.is_some());
        let (url, name) = ok.unwrap();
        assert!(url.starts_with("file:///"));
        assert_eq!(name, "sample.pdf");

        assert!(normalize_local_pdf_url(html_path.to_str().unwrap()).is_none());
        assert!(normalize_local_pdf_url("https://example.com/a.pdf").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
