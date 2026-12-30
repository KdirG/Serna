mod bookmarks;
mod bridge;
mod downloader;
mod history;
mod scripts;
mod tabs;
mod updater;
mod userscripts;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_shell::process::{CommandChild, CommandEvent};
use tauri_plugin_shell::ShellExt;

use crate::bookmarks::BookmarkStore;
use crate::downloader::DownloadManager;
use crate::history::{HistorySearchHit, HistoryStatus, HistoryVault};
use crate::tabs::{
    load_wallpaper_config, save_custom_wallpaper_data, save_wallpaper_mode, DetectedStream,
    TabInfo, TabManager, WallpaperConfig,
};

struct ManagedDaemon {
    child: Mutex<Option<CommandChild>>,
    exiting: AtomicBool,
}

#[tauri::command]
fn get_search_engine(tabs: State<'_, TabManager>) -> String {
    tabs.get_search_engine()
}

#[tauri::command]
fn set_search_engine(tabs: State<'_, TabManager>, engine: String) -> Result<String, String> {
    tabs.set_search_engine(&engine)
}

#[tauri::command]
fn get_wallpaper_config() -> WallpaperConfig {
    load_wallpaper_config()
}

#[tauri::command]
fn set_wallpaper_mode(mode: String) -> Result<WallpaperConfig, String> {
    save_wallpaper_mode(&mode)
}

#[tauri::command]
fn save_custom_wallpaper(data_url: String) -> Result<WallpaperConfig, String> {
    save_custom_wallpaper_data(&data_url)
}

#[tauri::command]
async fn pick_local_pdf(app: AppHandle, tabs: State<'_, TabManager>) -> Result<Option<String>, String> {
    let selected = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
        #[cfg(target_os = "windows")]
        use std::os::windows::process::CommandExt;

        let ps_script = "Add-Type -AssemblyName System.Windows.Forms; \
            $f = New-Object System.Windows.Forms.OpenFileDialog; \
            $f.Title = 'Open Local PDF in Serna Browser'; \
            $f.Filter = 'PDF Files (*.pdf)|*.pdf'; \
            if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }";

        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-Command", ps_script]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

        let output = cmd
            .output()
            .map_err(|e| format!("Failed to open PDF picker: {}", e))?;
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if chosen.is_empty() {
            Ok(None)
        } else {
            Ok(Some(chosen))
        }
    })
    .await
    .map_err(|e| format!("PDF picker task failed: {}", e))??;

    if let Some(ref path) = selected {
        tabs.create_tab(&app, Some(path.clone()))?;
    }
    Ok(selected)
}

#[tauri::command]
fn clear_browsing_data(app: AppHandle) -> Result<(), String> {
    let mut cleared = false;
    for (_, wv) in app.webviews() {
        if wv.clear_all_browsing_data().is_ok() {
            cleared = true;
            break;
        }
    }
    if !cleared {
        if let Some(main_wv) = app.get_webview_window("main") {
            main_wv
                .clear_all_browsing_data()
                .map_err(|e| format!("Failed to clear browsing data: {}", e))?;
        }
    }
    Ok(())
}

#[tauri::command]
fn restart_daemon(managed: State<'_, Arc<ManagedDaemon>>) -> Result<(), String> {
    if let Some(child) = managed.child.lock().unwrap().take() {
        let _ = child.kill();
    }
    Ok(())
}

#[cfg(target_os = "windows")]
struct SingleInstanceGuard(usize);

#[cfg(target_os = "windows")]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        extern "system" {
            fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
        }
        if self.0 != 0 {
            unsafe {
                CloseHandle(self.0 as *mut core::ffi::c_void);
            }
        }
    }
}

/// Acquires a per-user Windows named mutex so launching a second Serna Browser instance
/// exits cleanly instead of colliding on local ports 10808–10811.
#[cfg(target_os = "windows")]
fn acquire_single_instance_lock() -> Option<SingleInstanceGuard> {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *mut core::ffi::c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> *mut core::ffi::c_void;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
    }
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = "Local\\com.serna.browser.single_instance\0"
        .encode_utf16()
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    let last_err = unsafe { GetLastError() };
    if last_err == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }
    Some(SingleInstanceGuard(handle as usize))
}

#[cfg(not(target_os = "windows"))]
struct SingleInstanceGuard;

#[cfg(not(target_os = "windows"))]
fn acquire_single_instance_lock() -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

fn spawn_daemon_supervisor(
    handle: AppHandle,
    managed: Arc<ManagedDaemon>,
    bridge_token: String,
    mcp_token: String,
) {
    tauri::async_runtime::spawn(async move {
        let mut backoff_secs = 1u64;
        loop {
            if managed.exiting.load(Ordering::SeqCst) {
                break;
            }
            let started_at = Instant::now();
            match handle.shell().sidecar("serna-daemon") {
                Ok(cmd) => match cmd
                    .env("SERNA_BRIDGE_TOKEN", &bridge_token)
                    .env("SERNA_MCP_TOKEN", &mcp_token)
                    .spawn()
                {
                    Ok((mut rx, child)) => {
                        *managed.child.lock().unwrap() = Some(child);
                        while let Some(event) = rx.recv().await {
                            if let CommandEvent::Terminated(payload) = event {
                                eprintln!(
                                    "[serna] serna-daemon exited (code={:?}); restarting if active...",
                                    payload.code
                                );
                                break;
                            }
                        }
                        *managed.child.lock().unwrap() = None;
                    }
                    Err(e) => {
                        eprintln!("[serna] failed to spawn serna-daemon sidecar: {}", e);
                    }
                },
                Err(e) => {
                    eprintln!("[serna] failed to resolve serna-daemon sidecar: {}", e);
                }
            }

            if managed.exiting.load(Ordering::SeqCst) {
                break;
            }
            if started_at.elapsed() >= Duration::from_secs(30) {
                backoff_secs = 1;
            }
            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(5);
        }
    });
}

struct SessionSecrets {
    control_token: String,
    mcp_token: String,
}

fn generate_secret_hex() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

fn write_mcp_token_file(token: &str) {
    let base = std::env::var("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("com.serna.browser");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("mcp.token"), token.as_bytes());
}

#[tauri::command]
fn get_control_token(secrets: State<'_, SessionSecrets>) -> String {
    secrets.control_token.clone()
}

#[tauri::command]
fn get_mcp_token(secrets: State<'_, SessionSecrets>) -> String {
    secrets.mcp_token.clone()
}

#[tauri::command]
async fn create_tab(app: AppHandle, state: State<'_, TabManager>, url: Option<String>) -> Result<TabInfo, String> {
    state.create_tab(&app, url)
}

#[tauri::command]
async fn switch_tab(app: AppHandle, state: State<'_, TabManager>, tab_id: String) -> Result<(), String> {
    state.switch_tab(&app, &tab_id)
}

#[tauri::command]
async fn close_tab(app: AppHandle, state: State<'_, TabManager>, tab_id: String) -> Result<(), String> {
    state.close_tab(&app, &tab_id)
}

#[tauri::command]
async fn navigate_tab(
    app: AppHandle,
    state: State<'_, TabManager>,
    url: String,
    tab_id: Option<String>,
) -> Result<(), String> {
    state.navigate_tab(&app, tab_id, &url)
}

#[tauri::command]
fn list_tabs(state: State<'_, TabManager>) -> Vec<TabInfo> {
    state.list_tabs()
}

#[tauri::command]
fn list_streams(state: State<'_, TabManager>) -> Vec<DetectedStream> {
    state.list_streams()
}

#[tauri::command]
fn clear_streams(app: AppHandle, state: State<'_, TabManager>) {
    state.clear_streams(&app);
}

#[tauri::command]
fn report_detected_stream(app: AppHandle, state: State<'_, TabManager>, stream: DetectedStream) {
    state.record_stream(&app, stream);
}

#[tauri::command]
fn handle_webview_shortcut(app: AppHandle, state: State<'_, TabManager>, action: String) -> Result<(), String> {
    match action.as_str() {
        "new-tab" => {
            let _ = state.create_tab(&app, None)?;
        }
        "close-tab" => {
            if let Some(id) = state.active_tab_id() {
                state.close_tab(&app, &id)?;
            }
        }
        "next-tab" => {
            state.next_tab(&app)?;
        }
        "prev-tab" => {
            state.prev_tab(&app)?;
        }
        "reload" => {
            state.reload_active_tab(&app)?;
        }
        "toggle-history" => {
            let _ = app.emit("shortcut-toggle-history", ());
        }
        _ => {}
    }
    Ok(())
}

#[tauri::command]
fn go_back(app: AppHandle, state: State<'_, TabManager>) -> Result<(), String> {
    state.go_back(&app)
}

#[tauri::command]
fn go_forward(app: AppHandle, state: State<'_, TabManager>) -> Result<(), String> {
    state.go_forward(&app)
}

#[tauri::command]
fn reload_tab(app: AppHandle, state: State<'_, TabManager>) -> Result<(), String> {
    state.reload_active_tab(&app)
}

#[tauri::command]
fn resize_active_webview(
    app: AppHandle,
    state: State<'_, TabManager>,
    sidebar_open: bool,
) -> Result<(), String> {
    state.resize_active_webview(&app, sidebar_open)
}

#[tauri::command]
fn sync_adblock_state(app: AppHandle, state: State<'_, TabManager>, enabled: bool) {
    state.set_adblock_enabled(&app, enabled);
}

#[tauri::command]
fn history_status(state: State<'_, HistoryVault>) -> HistoryStatus {
    state.status()
}

#[tauri::command]
fn history_set_enabled(state: State<'_, HistoryVault>, enabled: bool) -> Result<HistoryStatus, String> {
    state.set_enabled(enabled)
}

#[tauri::command]
fn history_set_mcp_access(state: State<'_, HistoryVault>, allowed: bool) -> Result<HistoryStatus, String> {
    state.set_mcp_access(allowed)
}

#[tauri::command]
fn history_lock(state: State<'_, HistoryVault>) -> Result<HistoryStatus, String> {
    state.lock()
}

#[tauri::command]
fn history_unlock(state: State<'_, HistoryVault>) -> Result<HistoryStatus, String> {
    state.unlock()
}

#[tauri::command]
fn history_search(
    state: State<'_, HistoryVault>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<HistorySearchHit>, String> {
    state.search(&query, limit.unwrap_or(25))
}

#[tauri::command]
fn history_exclude_domain(state: State<'_, HistoryVault>, domain: String) -> Result<HistoryStatus, String> {
    state.add_excluded_domain(&domain)
}

#[tauri::command]
fn history_remove_excluded_domain(state: State<'_, HistoryVault>, domain: String) -> Result<HistoryStatus, String> {
    state.remove_excluded_domain(&domain)
}

#[tauri::command]
fn history_clear_all(state: State<'_, HistoryVault>) -> Result<HistoryStatus, String> {
    state.clear_all()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let Some(_single_instance_guard) = acquire_single_instance_lock() else {
        eprintln!("[serna] Another Serna Browser instance is already running; exiting.");
        return;
    };

    let bridge_token = generate_secret_hex();
    let mcp_token = generate_secret_hex();
    write_mcp_token_file(&mcp_token);

    let history_vault = HistoryVault::new();
    let tab_manager = TabManager::new(history_vault.clone());
    let download_manager = DownloadManager::new();
    let bookmark_store = BookmarkStore::new();
    let managed_daemon = Arc::new(ManagedDaemon {
        child: Mutex::new(None),
        exiting: AtomicBool::new(false),
    });
    let daemon_for_setup = managed_daemon.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(tab_manager.clone())
        .manage(download_manager.clone())
        .manage(history_vault.clone())
        .manage(bookmark_store)
        .manage(SessionSecrets {
            control_token: bridge_token.clone(),
            mcp_token: mcp_token.clone(),
        })
        .manage(managed_daemon)
        .invoke_handler(tauri::generate_handler![
            get_control_token,
            get_mcp_token,
            get_search_engine,
            set_search_engine,
            get_wallpaper_config,
            set_wallpaper_mode,
            save_custom_wallpaper,
            pick_local_pdf,
            clear_browsing_data,
            restart_daemon,
            updater::check_for_update,
            updater::install_update,
            create_tab,
            switch_tab,
            close_tab,
            navigate_tab,
            list_tabs,
            list_streams,
            clear_streams,
            report_detected_stream,
            handle_webview_shortcut,
            go_back,
            go_forward,
            reload_tab,
            resize_active_webview,
            sync_adblock_state,
            history_status,
            history_set_enabled,
            history_set_mcp_access,
            history_lock,
            history_unlock,
            history_search,
            history_exclude_domain,
            history_remove_excluded_domain,
            history_clear_all,
            bookmarks::list_bookmarks,
            bookmarks::toggle_bookmark,
            bookmarks::remove_bookmark,
            downloader::download_media,
            downloader::enqueue_downloads,
            downloader::pause_download,
            downloader::resume_download,
            downloader::cancel_download,
            downloader::list_downloads,
            downloader::get_download_folder,
            downloader::pick_download_folder,
            downloader::open_download_folder,
            downloader::delete_downloaded_file,
            downloader::clear_finished_downloads,
            downloader::update_yt_dlp,
            userscripts::list_userscripts,
            userscripts::open_userscripts_folder
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // 0. Ensure ~/.serna/scripts/ exists and seed default userscripts on first run
            userscripts::ensure_default_scripts();

            // 1. Start supervised Go network & MCP sidecar daemon (`serna-daemon`) with auto-restart
            spawn_daemon_supervisor(
                handle.clone(),
                daemon_for_setup.clone(),
                bridge_token.clone(),
                mcp_token.clone(),
            );

            // 2. Start token-authenticated local Rust HTTP bridge for Go MCP server
            bridge::start_bridge(
                handle.clone(),
                tab_manager.clone(),
                history_vault.clone(),
                bridge_token.clone(),
            );

            // 3. Start 5-minute idle tab RAM saver & 2-minute encrypted history auto-flush tasks
            tab_manager.start_ram_saver_task(handle.clone());
            history_vault.start_auto_flush_task();

            // 4. Listen to main window resize events to keep active WebView bounds aligned
            let main_win = handle
                .get_window("main")
                .or_else(|| handle.get_webview_window("main").map(|w| w.as_ref().window().clone()));
            if let Some(main_win) = main_win {
                let resize_handle = handle.clone();
                let resize_tm = tab_manager.clone();
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Resized(_) => {
                        let open = resize_tm.is_sidebar_open();
                        let _ = resize_tm.resize_active_webview(&resize_handle, open);
                    }
                    WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                        for path in paths {
                            let is_pdf = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
                            if is_pdf {
                                if let Some(p_str) = path.to_str() {
                                    let _ = resize_tm.create_tab(&resize_handle, Some(p_str.to_string()));
                                }
                            }
                        }
                    }
                    _ => {}
                });
            }

            // 5. Restore previous session tabs (or open initial default tab)
            if let Err(e) = tab_manager.restore_or_create_initial_tab(&handle) {
                eprintln!("[serna] failed to restore/create initial tab: {}", e);
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Serna Browser");

    app.run(|app_handle, event| {
        if let RunEvent::Exit | RunEvent::ExitRequested { .. } = event {
            if let Some(tm) = app_handle.try_state::<TabManager>() {
                tm.save_session();
            }
            if let Some(hv) = app_handle.try_state::<HistoryVault>() {
                let _ = hv.flush_if_dirty();
            }
            if let Some(dm) = app_handle.try_state::<DownloadManager>() {
                dm.kill_all();
                dm.persist();
            }
            if let Some(managed) = app_handle.try_state::<Arc<ManagedDaemon>>() {
                managed.exiting.store(true, Ordering::SeqCst);
                if let Some(child) = managed.child.lock().unwrap().take() {
                    let _ = child.kill();
                }
            }
        }
    });
}
