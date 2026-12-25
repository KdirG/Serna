use serde::Deserialize;
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::tabs::{DetectedStream, PageContentSnapshot, TabManager};

const BRIDGE_ADDR: &str = "127.0.0.1:10811";

#[derive(Deserialize)]
struct OpenTabReq {
    url: Option<String>,
}

#[derive(Deserialize)]
struct NavigateReq {
    url: String,
    tab_id: Option<String>,
}

#[derive(Deserialize)]
struct ShortcutReq {
    action: String,
    tab_id: Option<String>,
}

#[derive(Deserialize)]
struct UrlUpdateReq {
    tab_id: String,
    url: String,
    title: Option<String>,
}

/// Starts a lightweight localhost-only HTTP bridge on 127.0.0.1:10811 used by:
/// 1) The Go MCP server (`serna-daemon`) to forward tab tools (`list_tabs`, `get_active_tab_content`, `open_tab`, `navigate`)
/// 2) Injected WebView initialization scripts to report detected streams, keyboard shortcuts, and page snapshots.
pub fn start_bridge(app: AppHandle, tab_manager: TabManager) {
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(BRIDGE_ADDR).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[bridge] failed to bind {}: {}", BRIDGE_ADDR, e);
                return;
            }
        };

        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let app_c = app.clone();
            let tm_c = tab_manager.clone();
            tauri::async_runtime::spawn(async move {
                handle_conn(stream, app_c, tm_c).await;
            });
        }
    });
}

async fn read_http_request(stream: &mut TcpStream) -> Option<String> {
    let mut data = Vec::with_capacity(8192);
    let mut tmp = [0u8; 8192];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = match tokio::time::timeout(
            std::time::Duration::from_secs(3),
            stream.read(&mut tmp),
        )
        .await
        {
            Ok(Ok(n)) if n > 0 => n,
            _ => break,
        };
        data.extend_from_slice(&tmp[..n]);

        if header_end.is_none() {
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let headers_str = String::from_utf8_lossy(&data[..pos]);
                for line in headers_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
            }
        }

        if let Some(hend) = header_end {
            if data.len() >= hend + content_length {
                break;
            }
        }
        if data.len() > 2 * 1024 * 1024 {
            break;
        }
    }

    if data.is_empty() {
        None
    } else {
        Some(String::from_utf8_lossy(&data).into_owned())
    }
}

async fn handle_conn(mut stream: TcpStream, app: AppHandle, tm: TabManager) {
    let Some(raw) = read_http_request(&mut stream).await else {
        return;
    };

    let mut lines = raw.lines();
    let req_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path = parts[1].split('?').next().unwrap_or(parts[1]);

    if method == "OPTIONS" {
        let _ = write_response(&mut stream, 204, "").await;
        return;
    }

    let body = raw
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or("")
        .trim();

    let (status, resp_body) = match (method, path) {
        ("GET", "/tabs") => {
            let tabs = tm.list_tabs();
            (200, serde_json::to_string(&tabs).unwrap_or_else(|_| "[]".to_string()))
        }
        ("GET", "/streams") => {
            let streams = tm.list_streams();
            (200, serde_json::to_string(&streams).unwrap_or_else(|_| "[]".to_string()))
        }
        ("GET", "/tabs/active/content") => {
            let content = tm.get_active_content();
            (200, content.to_string())
        }
        ("POST", "/tabs/open") => {
            let req: OpenTabReq = serde_json::from_str(body).unwrap_or(OpenTabReq { url: None });
            match tm.create_tab(&app, req.url) {
                Ok(tab) => (200, serde_json::to_string(&tab).unwrap_or_else(|_| "{}".to_string())),
                Err(e) => (500, serde_json::json!({ "error": e }).to_string()),
            }
        }
        ("POST", "/tabs/navigate") => {
            match serde_json::from_str::<NavigateReq>(body) {
                Ok(req) => match tm.navigate_tab(&app, req.tab_id, &req.url) {
                    Ok(()) => (200, serde_json::json!({ "ok": true }).to_string()),
                    Err(e) => (500, serde_json::json!({ "error": e }).to_string()),
                },
                Err(e) => (400, serde_json::json!({ "error": e.to_string() }).to_string()),
            }
        }
        ("POST", "/ipc/stream") => {
            if let Ok(detected) = serde_json::from_str::<DetectedStream>(body) {
                tm.record_stream(&app, detected);
                (200, r#"{"ok":true}"#.to_string())
            } else {
                (400, r#"{"error":"invalid stream payload"}"#.to_string())
            }
        }
        ("POST", "/ipc/shortcut") => {
            if let Ok(sc) = serde_json::from_str::<ShortcutReq>(body) {
                match sc.action.as_str() {
                    "new-tab" => {
                        let _ = tm.create_tab(&app, None);
                    }
                    "close-tab" => {
                        if let Some(id) = sc.tab_id.or_else(|| tm.active_tab_id()) {
                            let _ = tm.close_tab(&app, &id);
                        }
                    }
                    "next-tab" => {
                        let _ = tm.next_tab(&app);
                    }
                    "reload" => {
                        let _ = tm.reload_active_tab(&app);
                    }
                    _ => {}
                }
                (200, r#"{"ok":true}"#.to_string())
            } else {
                (400, r#"{"error":"invalid shortcut payload"}"#.to_string())
            }
        }
        ("POST", "/ipc/url") => {
            if let Ok(req) = serde_json::from_str::<UrlUpdateReq>(body) {
                let favicon = url::Url::parse(&req.url).ok().and_then(|u| {
                    u.host_str()
                        .map(|h| format!("https://www.google.com/s2/favicons?domain={}&sz=32", h))
                });
                tm.update_tab_url(&app, &req.tab_id, req.url, favicon);
                if let Some(title) = req.title {
                    if !title.trim().is_empty() {
                        tm.update_tab_title(&app, &req.tab_id, title);
                    }
                }
                (200, r#"{"ok":true}"#.to_string())
            } else {
                (400, r#"{"error":"invalid url payload"}"#.to_string())
            }
        }
        ("POST", "/ipc/content") => {
            if let Ok(snap) = serde_json::from_str::<PageContentSnapshot>(body) {
                tm.record_snapshot(snap);
                (200, r#"{"ok":true}"#.to_string())
            } else {
                (400, r#"{"error":"invalid snapshot payload"}"#.to_string())
            }
        }
        _ => (404, r#"{"error":"not found"}"#.to_string()),
    };

    let _ = write_response(&mut stream, status, &resp_body).await;
}

async fn write_response(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let response = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        body.len(),
        body
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}
