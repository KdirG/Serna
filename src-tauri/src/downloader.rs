use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;
use uuid::Uuid;

use crate::tabs::TabManager;

const MAX_CONCURRENT_DOWNLOADS: usize = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadJobRequest {
    pub url: String,
    pub format: String,            // "mp4" | "mp3"
    pub quality: Option<String>,   // "best" | "1080p" | "720p" | "480p" | "360p"
    pub referer: Option<String>,
    pub cookie: Option<String>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgressEvent {
    pub id: String,
    pub url: String,
    pub title: String,
    pub format: String,
    pub quality: String,
    pub progress: f64,
    pub status: String, // "queued" | "starting" | "downloading" | "processing" | "paused" | "completed" | "cancelled" | "error"
    pub message: String,
    pub output_dir: String,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedDownload {
    meta: DownloadProgressEvent,
    referer: Option<String>,
}

struct DownloadEntry {
    meta: DownloadProgressEvent,
    referer: Option<String>,
    cookie: Option<String>,
    child: Option<CommandChild>,
    /// Distinguishes user-requested pause/cancel from unexpected process termination
    control_signal: Option<String>, // Some("paused") | Some("cancelled") | None
    started_at: SystemTime,
    tried_stream_fallback: bool,
}

struct DownloadManagerInner {
    entries: HashMap<String, DownloadEntry>,
    order: Vec<String>,
    queue: VecDeque<String>,
    active_count: usize,
    download_dir: PathBuf,
}

#[derive(Clone)]
pub struct DownloadManager {
    inner: Arc<Mutex<DownloadManagerInner>>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadManager {
    pub fn new() -> Self {
        let download_dir = load_saved_download_dir().unwrap_or_else(default_download_dir);
        let _ = std::fs::create_dir_all(&download_dir);
        let mut entries = HashMap::new();
        let mut order = Vec::new();
        for mut item in load_persisted_downloads() {
            // Any download that was in-flight when the app exited becomes resumable ("paused")
            if matches!(
                item.meta.status.as_str(),
                "queued" | "starting" | "downloading" | "processing"
            ) {
                item.meta.status = "paused".to_string();
                item.meta.message = "Interrupted on exit — click Resume to continue".to_string();
            }
            let id = item.meta.id.clone();
            order.push(id.clone());
            entries.insert(
                id,
                DownloadEntry {
                    meta: item.meta,
                    referer: item.referer,
                    cookie: None, // Never persist session cookies to disk
                    child: None,
                    control_signal: None,
                    started_at: SystemTime::now(),
                    tried_stream_fallback: false,
                },
            );
        }
        Self {
            inner: Arc::new(Mutex::new(DownloadManagerInner {
                entries,
                order,
                queue: VecDeque::new(),
                active_count: 0,
                download_dir,
            })),
        }
    }

    pub fn persist(&self) {
        let snapshot: Vec<PersistedDownload> = {
            let guard = self.inner.lock().unwrap();
            guard
                .order
                .iter()
                .take(100)
                .filter_map(|id| {
                    guard.entries.get(id).map(|e| PersistedDownload {
                        meta: e.meta.clone(),
                        referer: e.referer.clone(),
                    })
                })
                .collect()
        };
        save_persisted_downloads(&snapshot);
    }

    pub fn get_download_dir(&self) -> String {
        self.inner
            .lock()
            .unwrap()
            .download_dir
            .to_string_lossy()
            .to_string()
    }

    pub fn unique_download_path(&self, suggested: &std::path::Path) -> PathBuf {
        let dir = self.inner.lock().unwrap().download_dir.clone();
        let _ = std::fs::create_dir_all(&dir);
        let raw_name = suggested
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download.bin");
        let safe_name: String = raw_name
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                c if c.is_control() => '_',
                other => other,
            })
            .collect();
        let safe_name = if safe_name.trim().is_empty() {
            "download.bin".to_string()
        } else {
            safe_name
        };

        let candidate = dir.join(&safe_name);
        if !candidate.exists() {
            return candidate;
        }
        let stem = PathBuf::from(&safe_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("download")
            .to_string();
        let ext = PathBuf::from(&safe_name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e))
            .unwrap_or_default();
        for idx in 1..1000u32 {
            let next = dir.join(format!("{} ({}){}", stem, idx, ext));
            if !next.exists() {
                return next;
            }
        }
        dir.join(format!("{}-{}{}", stem, Uuid::new_v4().simple(), ext))
    }

    pub fn record_browser_download_started(
        &self,
        app: &AppHandle,
        url: String,
        dest_path: &std::path::Path,
    ) -> String {
        let id = format!("web-{}", Uuid::new_v4().simple());
        let title = dest_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("File")
            .to_string();
        let ext = dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("file")
            .to_ascii_lowercase();
        let output_dir = dest_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| self.get_download_dir());

        let meta = DownloadProgressEvent {
            id: id.clone(),
            url,
            title,
            format: ext,
            quality: "web".to_string(),
            progress: 15.0,
            status: "downloading".to_string(),
            message: "Downloading via browser...".to_string(),
            output_dir,
            file_path: Some(dest_path.to_string_lossy().to_string()),
        };

        {
            let mut guard = self.inner.lock().unwrap();
            guard.order.insert(0, id.clone());
            guard.entries.insert(
                id.clone(),
                DownloadEntry {
                    meta: meta.clone(),
                    referer: None,
                    cookie: None,
                    child: None,
                    control_signal: None,
                    started_at: SystemTime::now(),
                    tried_stream_fallback: false,
                },
            );
        }
        self.persist();
        let _ = app.emit("download-progress", &meta);
        let _ = app.emit("downloads-updated", self.list_downloads());
        let _ = app.emit("browser-download-started", &id);
        id
    }

    pub fn record_browser_download_finished(
        &self,
        app: &AppHandle,
        url: &str,
        path: Option<PathBuf>,
        success: bool,
    ) {
        let updated = {
            let mut guard = self.inner.lock().unwrap();
            let target_id = guard.order.iter().find(|id| {
                guard.entries.get(*id).is_some_and(|e| {
                    e.meta.id.starts_with("web-")
                        && e.meta.status == "downloading"
                        && (e.meta.url == url
                            || path.as_ref().is_some_and(|p| {
                                e.meta.file_path.as_deref() == Some(p.to_string_lossy().as_ref())
                            }))
                })
            }).cloned();

            let Some(id) = target_id else {
                return;
            };
            let Some(entry) = guard.entries.get_mut(&id) else {
                return;
            };
            if success {
                entry.meta.status = "completed".to_string();
                entry.meta.progress = 100.0;
                entry.meta.message = "Download complete".to_string();
                if let Some(p) = path {
                    entry.meta.file_path = Some(p.to_string_lossy().to_string());
                }
            } else {
                entry.meta.status = "error".to_string();
                entry.meta.message = "Browser download failed or was cancelled".to_string();
            }
            entry.meta.clone()
        };

        self.persist();
        let _ = app.emit("download-progress", &updated);
        let _ = app.emit("downloads-updated", self.list_downloads());
    }

    pub fn set_download_dir(&self, path: PathBuf) -> Result<String, String> {
        std::fs::create_dir_all(&path).map_err(|e| format!("Cannot create folder: {}", e))?;
        save_download_dir(&path);
        let s = path.to_string_lossy().to_string();
        self.inner.lock().unwrap().download_dir = path;
        Ok(s)
    }

    pub fn delete_download(&self, app: &AppHandle, id: &str) -> Result<Vec<DownloadProgressEvent>, String> {
        let (file_path, list) = {
            let mut guard = self.inner.lock().unwrap();
            let inner = &mut *guard;
            inner.queue.retain(|qid| qid != id);
            let fp = if let Some(mut entry) = inner.entries.remove(id) {
                if let Some(child) = entry.child.take() {
                    kill_process_tree(child);
                    inner.active_count = inner.active_count.saturating_sub(1);
                }
                entry.meta.file_path.clone()
            } else {
                None
            };
            inner.order.retain(|oid| oid != id);
            let list: Vec<DownloadProgressEvent> = inner
                .order
                .iter()
                .filter_map(|oid| inner.entries.get(oid).map(|e| e.meta.clone()))
                .collect();
            (fp, list)
        };

        if let Some(path_str) = file_path {
            let p = PathBuf::from(&path_str);
            if p.exists() {
                std::fs::remove_file(&p)
                    .map_err(|e| format!("Failed to delete file {}: {}", path_str, e))?;
            }
        }

        let _ = app.emit("downloads-updated", list.clone());
        self.persist();
        self.pump_queue(app);
        Ok(list)
    }

    pub fn clear_finished(&self, app: &AppHandle) -> Vec<DownloadProgressEvent> {
        let list = {
            let mut guard = self.inner.lock().unwrap();
            let inner = &mut *guard;
            let finished_ids: Vec<String> = inner
                .entries
                .iter()
                .filter(|(_, e)| {
                    matches!(e.meta.status.as_str(), "completed" | "cancelled" | "error")
                })
                .map(|(id, _)| id.clone())
                .collect();

            for id in &finished_ids {
                inner.entries.remove(id);
                inner.queue.retain(|qid| qid != id);
                inner.order.retain(|oid| oid != id);
            }

            inner
                .order
                .iter()
                .filter_map(|oid| inner.entries.get(oid).map(|e| e.meta.clone()))
                .collect::<Vec<_>>()
        };

        let _ = app.emit("downloads-updated", list.clone());
        self.persist();
        list
    }

    pub fn list_downloads(&self) -> Vec<DownloadProgressEvent> {
        let guard = self.inner.lock().unwrap();
        guard
            .order
            .iter()
            .filter_map(|id| guard.entries.get(id).map(|e| e.meta.clone()))
            .collect()
    }

    pub fn enqueue(&self, app: &AppHandle, req: DownloadJobRequest) -> Result<String, String> {
        let mut validated_url = validate_download_url(&req.url)?;
        let mut validated_referer = req
            .referer
            .as_deref()
            .and_then(|r| validate_download_url(r).ok());
        let mut sanitized_cookie = req.cookie.as_deref().and_then(sanitize_header_value);
        let mut used_sniffed_directly = false;

        // For non-native streaming pages (e.g. embedded HLS/MP4 players), prefer an already-captured
        // stream from the active tab immediately instead of wasting a failing yt-dlp [generic] attempt.
        if !is_direct_media_url(&validated_url) && !is_native_yt_dlp_host(&validated_url) {
            if let Some(stream) = app
                .try_state::<TabManager>()
                .and_then(|tm| tm.latest_stream_for_active_tab())
                .filter(|s| s.url != validated_url)
            {
                if let Ok(stream_url) = validate_download_url(&stream.url) {
                    validated_url = stream_url;
                    if validated_referer.is_none() && !stream.referer.is_empty() {
                        validated_referer = validate_download_url(&stream.referer).ok();
                    }
                    if sanitized_cookie.is_none() && !stream.cookie.is_empty() {
                        sanitized_cookie = sanitize_header_value(&stream.cookie);
                    }
                    used_sniffed_directly = true;
                }
            }
        }

        let id = format!("dl-{}", Uuid::new_v4().simple());
        let fmt = if req.format.eq_ignore_ascii_case("mp3") {
            "mp3".to_string()
        } else {
            "mp4".to_string()
        };
        let quality = req
            .quality
            .filter(|q| !q.trim().is_empty())
            .unwrap_or_else(|| "best".to_string());
        let output_dir = self.get_download_dir();
        let title = req
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| validated_url.clone());

        let meta = DownloadProgressEvent {
            id: id.clone(),
            url: validated_url,
            title,
            format: fmt,
            quality,
            progress: 0.0,
            status: "queued".to_string(),
            message: "Queued for download...".to_string(),
            output_dir,
            file_path: None,
        };

        {
            let mut guard = self.inner.lock().unwrap();
            guard.order.insert(0, id.clone());
            guard.entries.insert(
                id.clone(),
                DownloadEntry {
                    meta: meta.clone(),
                    referer: validated_referer,
                    cookie: sanitized_cookie,
                    child: None,
                    control_signal: None,
                    started_at: SystemTime::now(),
                    tried_stream_fallback: used_sniffed_directly,
                },
            );
            guard.queue.push_back(id.clone());
        }

        let _ = app.emit("download-progress", meta);
        self.persist();
        self.pump_queue(app);
        Ok(id)
    }

    pub fn pause(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let updated = {
            let mut guard = self.inner.lock().unwrap();
            let inner = &mut *guard;
            // Remove from waiting queue if it hasn't started yet
            inner.queue.retain(|qid| qid != id);

            let entry = inner
                .entries
                .get_mut(id)
                .ok_or_else(|| format!("Download not found: {}", id))?;

            if matches!(entry.meta.status.as_str(), "completed" | "cancelled") {
                return Ok(());
            }

            entry.control_signal = Some("paused".to_string());
            if let Some(child) = entry.child.take() {
                kill_process_tree(child);
                inner.active_count = inner.active_count.saturating_sub(1);
            }
            entry.meta.status = "paused".to_string();
            entry.meta.message = "Paused (click Resume to continue from .part)".to_string();
            entry.meta.clone()
        };

        let _ = app.emit("download-progress", updated);
        self.pump_queue(app);
        Ok(())
    }

    pub fn resume(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let updated = {
            let mut guard = self.inner.lock().unwrap();
            let entry = guard
                .entries
                .get_mut(id)
                .ok_or_else(|| format!("Download not found: {}", id))?;

            if !matches!(entry.meta.status.as_str(), "paused" | "error") {
                return Ok(());
            }

            entry.control_signal = None;
            entry.tried_stream_fallback = false;
            entry.meta.status = "queued".to_string();
            entry.meta.message = "Re-queued to resume...".to_string();
            let meta = entry.meta.clone();
            if !guard.queue.iter().any(|qid| qid == id) {
                guard.queue.push_front(id.to_string());
            }
            meta
        };

        let _ = app.emit("download-progress", updated);
        self.pump_queue(app);
        Ok(())
    }

    pub fn cancel(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let updated = {
            let mut guard = self.inner.lock().unwrap();
            let inner = &mut *guard;
            inner.queue.retain(|qid| qid != id);

            let entry = inner
                .entries
                .get_mut(id)
                .ok_or_else(|| format!("Download not found: {}", id))?;

            entry.control_signal = Some("cancelled".to_string());
            if let Some(child) = entry.child.take() {
                kill_process_tree(child);
                inner.active_count = inner.active_count.saturating_sub(1);
            }
            entry.meta.status = "cancelled".to_string();
            entry.meta.message = "Cancelled by user".to_string();
            entry.meta.clone()
        };

        let _ = app.emit("download-progress", updated);
        self.pump_queue(app);
        Ok(())
    }

    pub fn kill_all(&self) {
        let mut guard = self.inner.lock().unwrap();
        guard.queue.clear();
        for entry in guard.entries.values_mut() {
            entry.control_signal = Some("cancelled".to_string());
            if let Some(child) = entry.child.take() {
                kill_process_tree(child);
            }
        }
        guard.active_count = 0;
    }

    fn pump_queue(&self, app: &AppHandle) {
        loop {
            let next_id = {
                let mut guard = self.inner.lock().unwrap();
                if guard.active_count >= MAX_CONCURRENT_DOWNLOADS {
                    None
                } else {
                    guard.queue.pop_front()
                }
            };

            let Some(id) = next_id else {
                break;
            };

            self.spawn_job(app, &id);
        }
    }

    fn spawn_job(&self, app: &AppHandle, id: &str) {
        let job_info = {
            let mut guard = self.inner.lock().unwrap();
            let inner = &mut *guard;
            let Some(entry) = inner.entries.get_mut(id) else {
                return;
            };
            entry.control_signal = None;
            entry.started_at = SystemTime::now();
            entry.meta.status = "starting".to_string();
            entry.meta.message = format!("Starting yt-dlp ({} / {})...", entry.meta.format.to_uppercase(), entry.meta.quality);
            inner.active_count += 1;
            (
                entry.meta.clone(),
                entry.referer.clone(),
                entry.cookie.clone(),
            )
        };

        let (meta, referer, cookie) = job_info;
        let _ = app.emit("download-progress", meta.clone());

        let validated_url = match validate_download_url(&meta.url) {
            Ok(u) => u,
            Err(e) => {
                self.mark_spawn_error(app, id, e);
                return;
            }
        };

        let output_dir = PathBuf::from(&meta.output_dir);
        let _ = std::fs::create_dir_all(&output_dir);
        let output_template = output_dir
            .join("%(title).120s.%(ext)s")
            .to_string_lossy()
            .to_string();

        let args = build_yt_dlp_args(
            &validated_url,
            &meta.format,
            &meta.quality,
            &output_template,
            resolve_ffmpeg_dir().as_deref(),
            referer.as_deref(),
            cookie.as_deref(),
        );

        let sidecar = match app.shell().sidecar("yt-dlp") {
            Ok(cmd) => cmd
                .env("PYTHONUTF8", "1")
                .env("PYTHONIOENCODING", "utf-8")
                .args(args),
            Err(e) => {
                self.mark_spawn_error(app, id, format!("Failed to locate yt-dlp sidecar: {}", e));
                return;
            }
        };

        let (mut rx, child) = match sidecar.spawn() {
            Ok(pair) => pair,
            Err(e) => {
                self.mark_spawn_error(app, id, format!("Failed to spawn yt-dlp: {}", e));
                return;
            }
        };

        {
            let mut guard = self.inner.lock().unwrap();
            if let Some(entry) = guard.entries.get_mut(id) {
                // If user paused/cancelled while spawning, kill immediately
                if entry.control_signal.is_some() {
                    kill_process_tree(child);
                    guard.active_count = guard.active_count.saturating_sub(1);
                    return;
                }
                entry.child = Some(child);
            }
        }

        let dm = self.clone();
        let app_clone = app.clone();
        let id_clone = id.to_string();

        tauri::async_runtime::spawn(async move {
            let mut last_error = String::new();

            while let Some(event) = rx.recv().await {
                match event {
                    CommandEvent::Stdout(bytes) => {
                        let line = String::from_utf8_lossy(&bytes).trim().to_string();
                        if line.is_empty() {
                            continue;
                        }
                        if !line.starts_with("[download]") || !line.contains('%') {
                            eprintln!("[yt-dlp] {}", line);
                        }
                        if let Some(dest) = line.strip_prefix("[download] Destination:") {
                            let path_clean = dest.trim().to_string();
                            if !path_clean.is_empty() {
                                let mut guard = dm.inner.lock().unwrap();
                                if let Some(e) = guard.entries.get_mut(&id_clone) {
                                    e.meta.file_path = Some(path_clean);
                                }
                            }
                            continue;
                        }
                        if let Some(dest) = line.strip_prefix("[ExtractAudio] Destination:") {
                            let path_clean = dest.trim().to_string();
                            if !path_clean.is_empty() {
                                let mut guard = dm.inner.lock().unwrap();
                                if let Some(e) = guard.entries.get_mut(&id_clone) {
                                    e.meta.file_path = Some(path_clean);
                                }
                            }
                            continue;
                        }
                        if let Some(rest) = line.strip_prefix("[Merger] Merging formats into ") {
                            let path_clean = rest.trim().trim_matches('"').to_string();
                            if !path_clean.is_empty() {
                                let mut guard = dm.inner.lock().unwrap();
                                if let Some(e) = guard.entries.get_mut(&id_clone) {
                                    e.meta.file_path = Some(path_clean);
                                }
                            }
                        }
                        if let Some(rest) = line.strip_prefix("[download] ") {
                            if let Some(already) = rest.strip_suffix(" has already been downloaded") {
                                let path_clean = already.trim().to_string();
                                if !path_clean.is_empty() {
                                    let mut guard = dm.inner.lock().unwrap();
                                    if let Some(e) = guard.entries.get_mut(&id_clone) {
                                        e.meta.file_path = Some(path_clean);
                                    }
                                }
                            }
                        }
                        if let Some(pct) = parse_percent(&line) {
                            let emit_meta = {
                                let mut guard = dm.inner.lock().unwrap();
                                guard.entries.get_mut(&id_clone).and_then(|e| {
                                    if e.control_signal.is_some() {
                                        return None;
                                    }
                                    e.meta.progress = pct;
                                    e.meta.status = "downloading".to_string();
                                    e.meta.message = line.clone();
                                    Some(e.meta.clone())
                                })
                            };
                            if let Some(m) = emit_meta {
                                let _ = app_clone.emit("download-progress", m);
                            }
                        } else if line.contains("[Merger]") || line.contains("[ExtractAudio]") {
                            let emit_meta = {
                                let mut guard = dm.inner.lock().unwrap();
                                guard.entries.get_mut(&id_clone).and_then(|e| {
                                    if e.control_signal.is_some() {
                                        return None;
                                    }
                                    e.meta.progress = 98.0;
                                    e.meta.status = "processing".to_string();
                                    e.meta.message = line.clone();
                                    Some(e.meta.clone())
                                })
                            };
                            if let Some(m) = emit_meta {
                                let _ = app_clone.emit("download-progress", m);
                            }
                        }
                    }
                    CommandEvent::Stderr(bytes) => {
                        let line = String::from_utf8_lossy(&bytes).trim().to_string();
                        if !line.is_empty() {
                            eprintln!("[yt-dlp stderr] {}", line);
                            last_error = line;
                        }
                    }
                    CommandEvent::Terminated(payload) => {
                        let mut fallback_triggered = false;
                        let emit_meta = {
                            let mut guard = dm.inner.lock().unwrap();
                            let inner = &mut *guard;
                            if let Some(entry) = inner.entries.get_mut(&id_clone) {
                                // Only decrement active_count if child wasn't already taken by pause()/cancel()
                                if entry.child.take().is_some() {
                                    inner.active_count = inner.active_count.saturating_sub(1);
                                }
                                if entry.control_signal.is_some() {
                                    // Pause/cancel already updated status & emitted event
                                    None
                                } else {
                                    let ok = payload.code.unwrap_or(-1) == 0;
                                    // Verify captured file_path; if Windows OEM mojibake broke the path,
                                    // locate the newest non-temp file written to output_dir since started_at.
                                    let mut valid_path = entry
                                        .meta
                                        .file_path
                                        .as_deref()
                                        .and_then(|p| {
                                            std::fs::metadata(p)
                                                .ok()
                                                .filter(|m| m.len() > 0)
                                                .map(|_| p.to_string())
                                        });
                                    if valid_path.is_none() && ok {
                                        valid_path = find_recent_output_file(
                                            &entry.meta.output_dir,
                                            entry.started_at,
                                        );
                                        if let Some(ref found) = valid_path {
                                            entry.meta.file_path = Some(found.clone());
                                        }
                                    }

                                    if ok && valid_path.is_some() {
                                        entry.meta.progress = 100.0;
                                        entry.meta.status = "completed".to_string();
                                        entry.meta.message = format!(
                                            "Saved: {}",
                                            valid_path.as_deref().unwrap_or(&entry.meta.output_dir)
                                        );
                                        Some(entry.meta.clone())
                                    } else if !entry.tried_stream_fallback {
                                        // Fallback for Shorts / unsupported page URLs: retry with latest sniffed stream
                                        let sniffed = app_clone
                                            .try_state::<TabManager>()
                                            .and_then(|tm| tm.latest_stream_for_active_tab())
                                            .filter(|s| s.url != entry.meta.url);
                                        if let Some(stream) = sniffed {
                                            entry.tried_stream_fallback = true;
                                            entry.meta.url = stream.url;
                                            if !stream.referer.is_empty() {
                                                entry.referer = Some(stream.referer);
                                            }
                                            if !stream.cookie.is_empty() {
                                                entry.cookie = Some(stream.cookie);
                                            }
                                            entry.meta.status = "queued".to_string();
                                            entry.meta.message =
                                                "Page extractor found 0 videos — retrying with sniffed stream..."
                                                    .to_string();
                                            inner.queue.push_front(id_clone.clone());
                                            fallback_triggered = true;
                                            Some(entry.meta.clone())
                                        } else {
                                            entry.meta.status = "error".to_string();
                                            entry.meta.message = format_yt_dlp_error(&last_error);
                                            Some(entry.meta.clone())
                                        }
                                    } else {
                                        entry.meta.status = "error".to_string();
                                        entry.meta.message = if !last_error.is_empty() {
                                            format_yt_dlp_error(&last_error)
                                        } else {
                                            "Download finished but output file is missing or 0 bytes".to_string()
                                        };
                                        Some(entry.meta.clone())
                                    }
                                }
                            } else {
                                None
                            }
                        };

                        if let Some(m) = emit_meta {
                            let _ = app_clone.emit("download-progress", m);
                            dm.persist();
                        }
                        if fallback_triggered || true {
                            dm.pump_queue(&app_clone);
                        }
                    }
                    _ => {}
                }
            }
        });
    }

    fn mark_spawn_error(&self, app: &AppHandle, id: &str, msg: String) {
        let emit_meta = {
            let mut guard = self.inner.lock().unwrap();
            guard.active_count = guard.active_count.saturating_sub(1);
            guard.entries.get_mut(id).map(|e| {
                e.meta.status = "error".to_string();
                e.meta.message = msg;
                e.meta.clone()
            })
        };
        if let Some(m) = emit_meta {
            let _ = app.emit("download-progress", m);
        }
        self.pump_queue(app);
    }
}

fn find_recent_output_file(output_dir: &str, started_at: SystemTime) -> Option<String> {
    let entries = std::fs::read_dir(output_dir).ok()?;
    let mut best: Option<(SystemTime, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        if name.ends_with(".part") || name.ends_with(".ytdl") || name.ends_with(".temp") {
            continue;
        }
        let meta = entry.metadata().ok()?;
        if meta.len() == 0 {
            continue;
        }
        let modified = meta.modified().ok()?;
        // Allow 2-second clock/FS tolerance
        let threshold = started_at
            .checked_sub(std::time::Duration::from_secs(2))
            .unwrap_or(started_at);
        if modified >= threshold {
            if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                best = Some((modified, path.to_string_lossy().to_string()));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Terminates a sidecar process AND all of its child processes (e.g., PyInstaller yt-dlp worker + ffmpeg)
/// so pausing, cancelling, or exiting never leaves orphan processes in Windows Task Manager.
fn kill_process_tree(child: CommandChild) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let pid = child.pid();
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    let _ = child.kill();
}

fn is_direct_media_url(raw_url: &str) -> bool {
    let lower = raw_url.to_ascii_lowercase();
    let path = lower.split('?').next().unwrap_or(&lower);
    path.ends_with(".m3u8")
        || path.ends_with(".mpd")
        || path.ends_with(".mp4")
        || path.ends_with(".webm")
        || lower.contains(".m3u8?")
        || lower.contains(".mpd?")
}

fn is_native_yt_dlp_host(raw_url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let h = host.to_ascii_lowercase();
    const NATIVE_HOSTS: &[&str] = &[
        "youtube.com",
        "youtu.be",
        "twitch.tv",
        "vimeo.com",
        "tiktok.com",
        "instagram.com",
        "x.com",
        "twitter.com",
        "dailymotion.com",
        "soundcloud.com",
        "reddit.com",
        "facebook.com",
        "fb.watch",
        "kick.com",
        "bilibili.com",
    ];
    NATIVE_HOSTS
        .iter()
        .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
}

fn format_yt_dlp_error(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "No video extracted for this page URL — play the video and use Detected Media".to_string();
    }
    if trimmed.contains("Socks5Error(4") || trimmed.contains("Host unreachable") {
        return "Host unreachable via local proxy — if this site is ISP-blocked, enable DPI Shield (or play the video and download from Detected Media).".to_string();
    }
    if trimmed.contains("Unsupported URL:") {
        return "Page URL is not directly supported by yt-dlp — start playing the video so Serna captures the stream under Detected Media.".to_string();
    }
    trimmed.to_string()
}

fn validate_download_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Download URL cannot be empty".to_string());
    }
    if trimmed.starts_with('-') {
        return Err("Invalid download URL: leading '-' is not allowed".to_string());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid download URL: control characters are not allowed".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "Invalid download URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Only http:// and https:// URLs are allowed for download".to_string());
    }
    Ok(parsed.to_string())
}

fn sanitize_header_value(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| c != '\r' && c != '\n' && c != '\0')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn build_yt_dlp_args(
    validated_url: &str,
    format: &str,
    quality: &str,
    output_template: &str,
    ffmpeg_dir: Option<&str>,
    referer: Option<&str>,
    cookie: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--no-quiet".to_string(),
        "--continue".to_string(),
        "--playlist-items".to_string(),
        "1".to_string(),
        "--windows-filenames".to_string(),
        "--user-agent".to_string(),
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36 Edg/134.0.0.0".to_string(),
        "--proxy".to_string(),
        "socks5h://127.0.0.1:10808".to_string(),
    ];

    if let Some(ff_dir) = ffmpeg_dir {
        args.push("--ffmpeg-location".to_string());
        args.push(ff_dir.to_string());
    }

    if let Some(r) = referer.and_then(|v| validate_download_url(v).ok()) {
        args.push("--add-header".to_string());
        args.push(format!("Referer:{}", r));
        if let Ok(parsed_ref) = url::Url::parse(&r) {
            if let Some(host) = parsed_ref.host_str() {
                let origin = match parsed_ref.port() {
                    Some(p) => format!("{}://{}:{}", parsed_ref.scheme(), host, p),
                    None => format!("{}://{}", parsed_ref.scheme(), host),
                };
                args.push("--add-header".to_string());
                args.push(format!("Origin:{}", origin));
            }
        }
    }

    if let Some(c) = cookie.and_then(sanitize_header_value) {
        args.push("--add-header".to_string());
        args.push(format!("Cookie:{}", c));
    }

    if format == "mp3" {
        args.extend([
            "-x".to_string(),
            "--audio-format".to_string(),
            "mp3".to_string(),
            "--audio-quality".to_string(),
            "0".to_string(),
        ]);
    } else {
        let fmt_expr = quality_to_format_expr(quality);
        args.extend([
            "-f".to_string(),
            fmt_expr.to_string(),
            "--merge-output-format".to_string(),
            "mp4".to_string(),
        ]);
    }

    args.push("-o".to_string());
    args.push(output_template.to_string());
    // End of options delimiter prevents any URL from ever being parsed as a yt-dlp flag
    args.push("--".to_string());
    args.push(validated_url.to_string());
    args
}

fn quality_to_format_expr(quality: &str) -> &'static str {
    match quality {
        "1080p" => "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/best[height<=1080][ext=mp4]/best[height<=1080]",
        "720p" => "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/best[height<=720][ext=mp4]/best[height<=720]",
        "480p" => "bestvideo[height<=480][ext=mp4]+bestaudio[ext=m4a]/best[height<=480][ext=mp4]/best[height<=480]",
        "360p" => "bestvideo[height<=360][ext=mp4]+bestaudio[ext=m4a]/best[height<=360][ext=mp4]/best[height<=360]",
        _ => "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best",
    }
}

fn default_download_dir() -> PathBuf {
    let base = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("Downloads").join("SernaBrowser");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn downloads_state_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("com.serna.browser");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("downloads.json")
}

fn load_persisted_downloads() -> Vec<PersistedDownload> {
    std::fs::read_to_string(downloads_state_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save_persisted_downloads(items: &[PersistedDownload]) {
    let path = downloads_state_path();
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn settings_file_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("com.serna.browser");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("download_dir.txt")
}

fn load_saved_download_dir() -> Option<PathBuf> {
    let content = std::fs::read_to_string(settings_file_path()).ok()?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn save_download_dir(path: &PathBuf) {
    let _ = std::fs::write(settings_file_path(), path.to_string_lossy().as_bytes());
}

fn resolve_ffmpeg_dir() -> Option<String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if parent.join("ffmpeg.exe").exists()
                || parent.join("ffmpeg-x86_64-pc-windows-msvc.exe").exists()
            {
                return Some(parent.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn parse_percent(line: &str) -> Option<f64> {
    if !line.contains("[download]") || !line.contains('%') {
        return None;
    }
    for token in line.split_whitespace() {
        if let Some(num_str) = token.strip_suffix('%') {
            if let Ok(val) = num_str.parse::<f64>() {
                return Some(val.clamp(0.0, 100.0));
            }
        }
    }
    None
}

#[tauri::command]
pub async fn download_media(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    url: String,
    format: String,
    quality: Option<String>,
    referer: Option<String>,
    cookie: Option<String>,
    title: Option<String>,
) -> Result<String, String> {
    dm.enqueue(
        &app,
        DownloadJobRequest {
            url,
            format,
            quality,
            referer,
            cookie,
            title,
        },
    )
}

#[tauri::command]
pub async fn enqueue_downloads(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    jobs: Vec<DownloadJobRequest>,
) -> Result<Vec<String>, String> {
    let mut ids = Vec::with_capacity(jobs.len());
    for job in jobs {
        ids.push(dm.enqueue(&app, job)?);
    }
    Ok(ids)
}

#[tauri::command]
pub async fn update_yt_dlp(app: AppHandle) -> Result<String, String> {
    let cmd = app
        .shell()
        .sidecar("yt-dlp")
        .map_err(|e| format!("Failed to locate yt-dlp sidecar: {}", e))?
        .args(["-U", "--proxy", "socks5h://127.0.0.1:10808"]);
    let output = cmd
        .output()
        .await
        .map_err(|e| format!("Failed to run yt-dlp -U: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if output.status.success() {
        Ok(if stdout.is_empty() {
            "yt-dlp is up to date".to_string()
        } else {
            stdout
        })
    } else {
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

#[tauri::command]
pub async fn clear_finished_downloads(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
) -> Result<Vec<DownloadProgressEvent>, String> {
    Ok(dm.clear_finished(&app))
}

#[tauri::command]
pub async fn pause_download(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    id: String,
) -> Result<(), String> {
    dm.pause(&app, &id)
}

#[tauri::command]
pub async fn resume_download(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    id: String,
) -> Result<(), String> {
    dm.resume(&app, &id)
}

#[tauri::command]
pub async fn cancel_download(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    id: String,
) -> Result<(), String> {
    dm.cancel(&app, &id)
}

#[tauri::command]
pub fn list_downloads(dm: State<'_, DownloadManager>) -> Vec<DownloadProgressEvent> {
    dm.list_downloads()
}

#[tauri::command]
pub fn get_download_folder(dm: State<'_, DownloadManager>) -> String {
    dm.get_download_dir()
}

#[tauri::command]
pub async fn pick_download_folder(dm: State<'_, DownloadManager>) -> Result<Option<String>, String> {
    let current = dm.get_download_dir();
    let dm_clone = dm.inner().clone();

    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        use std::os::windows::process::CommandExt;

        let ps_script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $f = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $f.Description = 'Select Serna Browser Download Folder'; \
             $f.SelectedPath = '{}'; \
             $f.ShowNewFolderButton = $true; \
             if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $f.SelectedPath }}",
            current.replace('\'', "''")
        );

        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", &ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW

        let output = cmd
            .output()
            .map_err(|e| format!("Failed to open folder dialog: {}", e))?;

        let selected = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if selected.is_empty() {
            return Ok(None);
        }
        let saved = dm_clone.set_download_dir(PathBuf::from(selected))?;
        Ok(Some(saved))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn open_download_folder(dm: State<'_, DownloadManager>, file_path: Option<String>) -> Result<(), String> {
    if let Some(fp) = file_path {
        let p = PathBuf::from(&fp);
        if p.exists() {
            std::process::Command::new("explorer.exe")
                .arg(format!("/select,{}", fp))
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    let dir = dm.get_download_dir();
    let _ = std::fs::create_dir_all(&dir);
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn delete_downloaded_file(
    app: AppHandle,
    dm: State<'_, DownloadManager>,
    id: String,
) -> Result<Vec<DownloadProgressEvent>, String> {
    dm.delete_download(&app, &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_download_url_blocks_flags_and_non_http() {
        assert!(validate_download_url("--exec calc.exe").is_err());
        assert!(validate_download_url("-o evil.mp4").is_err());
        assert!(validate_download_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_download_url("javascript:alert(1)").is_err());
        assert!(validate_download_url("https://example.com/v.mp4\r\nX-Evil: 1").is_err());
        assert!(validate_download_url("https://example.com/watch?v=123").is_ok());
        assert!(validate_download_url("http://example.org/stream.m3u8").is_ok());
    }

    #[test]
    fn test_build_yt_dlp_args_adds_double_dash_before_url() {
        let args = build_yt_dlp_args(
            "https://example.com/video.m3u8",
            "mp4",
            "best",
            "C:\\out\\%(title)s.%(ext)s",
            None,
            Some("https://example.com/page"),
            Some("sid=123\r\nEvil: injected"),
        );
        let len = args.len();
        assert!(len >= 2);
        assert_eq!(args[len - 2], "--");
        assert_eq!(args[len - 1], "https://example.com/video.m3u8");
        assert!(!args.iter().any(|a| a.contains('\r') || a.contains('\n')));
    }

    #[test]
    fn test_native_host_detection_and_error_formatting() {
        assert!(is_native_yt_dlp_host("https://www.youtube.com/watch?v=abc"));
        assert!(is_native_yt_dlp_host("https://youtu.be/abc"));
        assert!(!is_native_yt_dlp_host("https://www.setfilmizle.ltd/bolum/the-sopranos-5-sezon-4-bolum/"));
        assert!(format_yt_dlp_error("Socks5Error(4, 'Host unreachable')").contains("DPI Shield"));
        assert!(format_yt_dlp_error("ERROR: Unsupported URL: https://example.com").contains("Detected Media"));
    }
}
