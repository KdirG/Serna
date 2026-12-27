use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl,
};
use tauri::webview::NewWindowResponse;
use url::Url;
use uuid::Uuid;

use crate::scripts::build_init_script;

pub const TOP_CHROME_HEIGHT: f64 = 80.0;
pub const RIGHT_SIDEBAR_WIDTH: f64 = 360.0;
pub const IDLE_DISCARD_SECS: u64 = 300; // 5 minutes

const PROXY_BROWSER_ARGS: &str =
    r#"--proxy-server="socks5://127.0.0.1:10808" --host-resolver-rules="MAP * ~NOTFOUND , EXCLUDE 127.0.0.1""#;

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

struct TabEntry {
    info: TabInfo,
    last_active: Instant,
}

struct TabManagerInner {
    tabs: Vec<TabEntry>,
    active_tab_id: Option<String>,
    sidebar_open: bool,
    streams: Vec<DetectedStream>,
    snapshots: HashMap<String, PageContentSnapshot>,
}

#[derive(Clone)]
pub struct TabManager {
    inner: Arc<Mutex<TabManagerInner>>,
    bridge_token: Arc<String>,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new(Uuid::new_v4().simple().to_string())
    }
}

impl TabManager {
    pub fn new(bridge_token: String) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TabManagerInner {
                tabs: Vec::new(),
                active_tab_id: None,
                sidebar_open: false,
                streams: Vec::new(),
                snapshots: HashMap::new(),
            })),
            bridge_token: Arc::new(bridge_token),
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
        let mut guard = self.inner.lock().unwrap();
        guard.snapshots.insert(snapshot.tab_id.clone(), snapshot);
    }

    pub fn get_active_content(&self) -> serde_json::Value {
        let guard = self.inner.lock().unwrap();
        if let Some(active_id) = &guard.active_tab_id {
            if let Some(snap) = guard.snapshots.get(active_id) {
                return serde_json::json!(snap);
            }
            if let Some(tab) = guard.tabs.iter().find(|t| &t.info.id == active_id) {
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

    pub fn is_sidebar_open(&self) -> bool {
        self.inner.lock().unwrap().sidebar_open
    }

    pub fn normalize_url(raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:blank") {
            return "https://duckduckgo.com/?kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1".to_string();
        }
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return trimmed.to_string();
        }
        if !trimmed.contains(' ') && trimmed.contains('.') {
            return format!("https://{}", trimmed);
        }
        let encoded = trimmed.replace(' ', "+");
        format!(
            "https://duckduckgo.com/?q={}&kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1",
            encoded
        )
    }

    fn get_main_window(app: &AppHandle) -> Option<tauri::Window> {
        app.get_window("main")
            .or_else(|| app.get_webview_window("main").map(|w| w.as_ref().window().clone()))
    }

    fn compute_bounds(app: &AppHandle, sidebar_open: bool) -> (LogicalPosition<f64>, LogicalSize<f64>) {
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

        let sidebar_w = if sidebar_open { RIGHT_SIDEBAR_WIDTH } else { 0.0 };
        let width = (win_w - sidebar_w).max(200.0);
        let height = (win_h - TOP_CHROME_HEIGHT).max(200.0);

        (
            LogicalPosition::new(0.0, TOP_CHROME_HEIGHT),
            LogicalSize::new(width, height),
        )
    }

    fn spawn_child_webview(&self, app: &AppHandle, tab_id: &str, url_str: &str) -> Result<(), String> {
        let window = Self::get_main_window(app)
            .ok_or_else(|| "Main window not found".to_string())?;

        let parsed = Url::parse(url_str)
            .or_else(|_| Url::parse("https://duckduckgo.com"))
            .map_err(|e| e.to_string())?;

        let sidebar_open = self.is_sidebar_open();
        let (pos, size) = Self::compute_bounds(app, sidebar_open);

        let init_js = build_init_script(tab_id, &self.bridge_token);
        let tab_label = tab_id.to_string();

        // Clones for on_new_window
        let tm_popup = self.clone();
        let app_popup = app.clone();

        // Clones for on_document_title_changed
        let tm_title = self.clone();
        let app_title = app.clone();
        let tab_id_title = tab_label.clone();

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
            .on_new_window(move |new_url, _features| {
                let target = new_url.to_string();
                let lower = target.to_lowercase();
                // Block blank / javascript ad pop-unders cleanly
                if lower == "about:blank" || lower.starts_with("javascript:") || lower.is_empty() {
                    return NewWindowResponse::Deny;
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

        window
            .add_child(builder, pos, size)
            .map_err(|e| format!("Failed to add child webview: {}", e))?;

        Ok(())
    }

    pub fn create_tab(&self, app: &AppHandle, raw_url: Option<String>) -> Result<TabInfo, String> {
        let url_str = Self::normalize_url(&raw_url.unwrap_or_default());
        let tab_id = format!("tab-{}", Uuid::new_v4().simple());
        let favicon = Url::parse(&url_str)
            .ok()
            .and_then(|u| u.host_str().map(|h| format!("https://www.google.com/s2/favicons?domain={}&sz=32", h)));

        // Hide currently active tab webview before creating the new one
        if let Some(prev_id) = self.active_tab_id() {
            if let Some(prev_wv) = app.get_webview(&prev_id) {
                let _ = prev_wv.hide();
            }
        }

        self.spawn_child_webview(app, &tab_id, &url_str)?;

        let info = TabInfo {
            id: tab_id.clone(),
            title: url_str.clone(),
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

        if let Some(prev_id) = prev_active {
            if prev_id != tab_id {
                if let Some(prev_wv) = app.get_webview(&prev_id) {
                    let _ = prev_wv.hide();
                }
            }
        }

        // Recreate webview seamlessly if tab was discarded/sleeping
        if was_sleeping || app.get_webview(tab_id).is_none() {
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

        self.resize_active_webview(app, self.is_sidebar_open())?;
        if let Some(wv) = app.get_webview(tab_id) {
            let _ = wv.show();
            let _ = wv.set_focus();
        }

        self.emit_tabs_updated(app);
        Ok(())
    }

    pub fn close_tab(&self, app: &AppHandle, tab_id: &str) -> Result<(), String> {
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

    pub fn navigate_tab(&self, app: &AppHandle, tab_id: Option<String>, raw_url: &str) -> Result<(), String> {
        let Some(target_id) = tab_id.or_else(|| self.active_tab_id()) else {
            self.create_tab(app, Some(raw_url.to_string()))?;
            return Ok(());
        };

        let url_str = Self::normalize_url(raw_url);
        let parsed = Url::parse(&url_str).map_err(|e| e.to_string())?;

        if let Some(wv) = app.get_webview(&target_id) {
            wv.navigate(parsed).map_err(|e| e.to_string())?;
        } else {
            self.spawn_child_webview(app, &target_id, &url_str)?;
        }

        let favicon = Url::parse(&url_str)
            .ok()
            .and_then(|u| u.host_str().map(|h| format!("https://www.google.com/s2/favicons?domain={}&sz=32", h)));

        self.update_tab_url(app, &target_id, url_str, favicon);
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
        {
            let mut guard = self.inner.lock().unwrap();
            guard.sidebar_open = sidebar_open;
        }
        let (pos, size) = Self::compute_bounds(app, sidebar_open);
        if let Some(active_id) = self.active_tab_id() {
            if let Some(wv) = app.get_webview(&active_id) {
                let _ = wv.set_position(pos);
                let _ = wv.set_size(size);
            }
        }
        Ok(())
    }

    pub fn update_tab_url(&self, app: &AppHandle, tab_id: &str, url: String, favicon: Option<String>) {
        let changed = {
            let mut guard = self.inner.lock().unwrap();
            if let Some(entry) = guard.tabs.iter_mut().find(|t| t.info.id == tab_id) {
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

    pub fn emit_tabs_updated(&self, app: &AppHandle) {
        let tabs = self.list_tabs();
        let _ = app.emit("tabs-updated", tabs);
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
                        if !entry.info.sleeping
                            && now.duration_since(entry.last_active) >= Duration::from_secs(IDLE_DISCARD_SECS)
                        {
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
