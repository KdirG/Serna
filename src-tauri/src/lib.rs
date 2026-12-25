mod bridge;
mod downloader;
mod scripts;
mod tabs;

use std::sync::Mutex;

use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_shell::process::CommandChild;
use tauri_plugin_shell::ShellExt;

use crate::downloader::DownloadManager;
use crate::tabs::{DetectedStream, TabInfo, TabManager};

struct ManagedDaemon(Mutex<Option<CommandChild>>);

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
        "reload" => {
            state.reload_active_tab(&app)?;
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let tab_manager = TabManager::new();
    let download_manager = DownloadManager::new();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .manage(tab_manager.clone())
        .manage(download_manager.clone())
        .manage(ManagedDaemon(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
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
            downloader::download_media,
            downloader::enqueue_downloads,
            downloader::pause_download,
            downloader::resume_download,
            downloader::cancel_download,
            downloader::list_downloads,
            downloader::get_download_folder,
            downloader::pick_download_folder,
            downloader::open_download_folder,
            downloader::delete_downloaded_file
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // 1. Spawn Go network & MCP sidecar daemon (`serna-daemon`)
            match handle.shell().sidecar("serna-daemon") {
                Ok(cmd) => match cmd.spawn() {
                    Ok((_rx, child)) => {
                        if let Some(managed) = handle.try_state::<ManagedDaemon>() {
                            *managed.0.lock().unwrap() = Some(child);
                        }
                    }
                    Err(e) => {
                        eprintln!("[serna] failed to spawn serna-daemon sidecar: {}", e);
                    }
                },
                Err(e) => {
                    eprintln!("[serna] failed to resolve serna-daemon sidecar: {}", e);
                }
            }

            // 2. Start local Rust HTTP bridge for Go MCP server & WebView IPC
            bridge::start_bridge(handle.clone(), tab_manager.clone());

            // 3. Start 5-minute idle tab RAM saver background task
            tab_manager.start_ram_saver_task(handle.clone());

            // 4. Listen to main window resize events to keep active WebView bounds aligned
            let main_win = handle
                .get_window("main")
                .or_else(|| handle.get_webview_window("main").map(|w| w.as_ref().window().clone()));
            if let Some(main_win) = main_win {
                let resize_handle = handle.clone();
                let resize_tm = tab_manager.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::Resized(_) = event {
                        let open = resize_tm.is_sidebar_open();
                        let _ = resize_tm.resize_active_webview(&resize_handle, open);
                    }
                });
            }

            // 5. Open initial default tab
            if let Err(e) = tab_manager.create_tab(&handle, None) {
                eprintln!("[serna] failed to create initial tab: {}", e);
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Serna Browser");

    app.run(|app_handle, event| {
        if let RunEvent::Exit | RunEvent::ExitRequested { .. } = event {
            if let Some(dm) = app_handle.try_state::<DownloadManager>() {
                dm.kill_all();
            }
            if let Some(managed) = app_handle.try_state::<ManagedDaemon>() {
                if let Some(child) = managed.0.lock().unwrap().take() {
                    let _ = child.kill();
                }
            }
        }
    });
}
