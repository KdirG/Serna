use serde::Deserialize;
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::history::HistoryVault;
use crate::tabs::TabManager;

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

/// Starts a private localhost-only daemon-to-Rust RPC bridge on 127.0.0.1:10811.
/// ONLY `serna-daemon` receives `session_token` via OS process environment; no web page
/// or WebView ever receives this token. Rejects any Origin header, enforces Host header,
/// requires X-Serna-Token header (constant-time), and emits zero CORS headers.
pub fn start_bridge(
    app: AppHandle,
    tab_manager: TabManager,
    history_vault: HistoryVault,
    session_token: String,
) {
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
            let hv_c = history_vault.clone();
            let tok_c = session_token.clone();
            tauri::async_runtime::spawn(async move {
                handle_conn(stream, app_c, tm_c, hv_c, tok_c).await;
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

async fn handle_conn(
    mut stream: TcpStream,
    app: AppHandle,
    tm: TabManager,
    hv: HistoryVault,
    expected_token: String,
) {
    let Some(raw) = read_http_request(&mut stream).await else {
        return;
    };

    let (head_part, body_part) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let mut lines = head_part.lines();
    let req_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let full_target = parts[1];
    let (path, query_str) = full_target.split_once('?').unwrap_or((full_target, ""));

    let mut host_header: Option<String> = None;
    let mut origin_header: Option<String> = None;
    let mut header_token: Option<String> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("host") {
                host_header = Some(val.to_ascii_lowercase());
            } else if key.eq_ignore_ascii_case("origin") && !val.is_empty() {
                origin_header = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("x-serna-token") && !val.is_empty() {
                header_token = Some(val.to_string());
            } else if key.eq_ignore_ascii_case("authorization") && header_token.is_none() {
                if let Some(bearer) = val
                    .strip_prefix("Bearer ")
                    .or_else(|| val.strip_prefix("bearer "))
                {
                    header_token = Some(bearer.trim().to_string());
                }
            }
        }
    }

    // 1. Strict Host header validation (anti-DNS-rebinding)
    let valid_host = matches!(
        host_header.as_deref(),
        Some("127.0.0.1:10811") | Some("localhost:10811")
    );
    if !valid_host {
        let _ = write_response(&mut stream, 403, r#"{"error":"forbidden host"}"#).await;
        return;
    }

    // 2. Reject ALL browser requests carrying an Origin header or CORS preflight
    if origin_header.is_some() || method == "OPTIONS" {
        let _ = write_response(&mut stream, 403, r#"{"error":"forbidden origin"}"#).await;
        return;
    }

    // 3. Mandatory header-only constant-time token auth (no query-string tokens)
    if !header_token
        .as_deref()
        .map(|t| constant_time_eq(t.as_bytes(), expected_token.as_bytes()))
        .unwrap_or(false)
    {
        let _ = write_response(&mut stream, 401, r#"{"error":"unauthorized"}"#).await;
        return;
    }

    let body = body_part.trim();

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
        ("GET", "/history/search") => {
            let q = query_param(query_str, "q").unwrap_or_default();
            let limit = query_param(query_str, "limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(10);
            match hv.search_for_mcp(&q, limit) {
                Ok(hits) => (
                    200,
                    serde_json::to_string(&hits).unwrap_or_else(|_| "[]".to_string()),
                ),
                Err(e) => (403, serde_json::json!({ "error": e }).to_string()),
            }
        }
        ("POST", "/tabs/open") => {
            let req: OpenTabReq = serde_json::from_str(body).unwrap_or(OpenTabReq { url: None });
            match tm.create_tab(&app, req.url) {
                Ok(tab) => (200, serde_json::to_string(&tab).unwrap_or_else(|_| "{}".to_string())),
                Err(e) => (500, serde_json::json!({ "error": e }).to_string()),
            }
        }
        ("POST", "/tabs/navigate") => match serde_json::from_str::<NavigateReq>(body) {
            Ok(req) => match tm.navigate_tab(&app, req.tab_id, &req.url) {
                Ok(()) => (200, serde_json::json!({ "ok": true }).to_string()),
                Err(e) => (500, serde_json::json!({ "error": e }).to_string()),
            },
            Err(e) => (400, serde_json::json!({ "error": e.to_string() }).to_string()),
        },
        _ => (404, r#"{"error":"not found"}"# .to_string()),
    };

    let _ = write_response(&mut stream, status, &resp_body).await;
}

fn query_param(query: &str, key: &str) -> Option<String> {
    if query.is_empty() {
        return None;
    }
    let dummy = format!("http://localhost/?{}", query);
    let parsed = url::Url::parse(&dummy).ok()?;
    for (k, v) in parsed.query_pairs() {
        if k == key {
            return Some(v.into_owned());
        }
    }
    None
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn write_response(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    let response = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        body.len(),
        body
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}
