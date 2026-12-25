# Project: Serna Browser (Chromium/WebView2 Based, Zero-Restart DPI & AdBlock Shield, Stream Sniffer & MCP Browser)

## 1. Architecture Overview
- **Product Name:** Serna Browser (`serna-browser`)
- **Engine & Shell:** Tauri v2 (Rust) utilizing Windows Edge WebView2 (Chromium Blink/V8 engine).
- **UI Layer (Chrome/Toolbar/Sidebars):** SvelteKit (TypeScript) + Tailwind CSS.
- **Core Network & MCP Daemon (Sidecar):** Go (`sidecar-go/`), compiled as `src-tauri/binaries/serna-daemon-x86_64-pc-windows-msvc.exe`.
- **Media Engine:** Bundled `yt-dlp` and `ffmpeg` sidecars in `src-tauri/binaries/`.

## 2. Critical Technical Rules (Zero-Deviation)

### Rule A: Tauri v2 Strict Compliance
- NEVER use Tauri v1 APIs (`tauri::api`, `@tauri-apps/api/tauri`).
- ALWAYS use Tauri v2 (`@tauri-apps/api/core`, `tauri_plugin_shell::ShellExt`, `tauri::webview::WebviewBuilder`).
- Enable `"unstable"` feature on `tauri` in `src-tauri/Cargo.toml` to support `window.add_child(...)` multi-webview tabbing.

### Rule B: Always-On Smart Go Proxy (DPI Shield + Toggleable Network AdBlocker)
- WebView2 cannot dynamically alter `--proxy-server` on an active `CoreWebView2Environment`.
- **Solution:** All child tab WebViews MUST be initialized once with `--proxy-server="socks5://127.0.0.1:10808"` and `--host-resolver-rules="MAP * ~NOTFOUND , EXCLUDE 127.0.0.1"`.
- The Go daemon (`serna-daemon`) runs continuously (~15MB RAM) and exposes a local HTTP control API on `127.0.0.1:10809`:
  - `GET /status` -> returns `{"dpi_enabled": bool, "adblock_enabled": bool}`
  - `POST /toggle-dpi` -> flips `dpiEnabled` atomically.
  - `POST /toggle-adblock` -> flips `adblockEnabled` atomically.
- **Network AdBlocker (Sinkhole):** Go daemon loads an embedded/cached blocklist (e.g., StevenBlack hosts / OISD domains) into an in-memory `map[string]struct{}` on startup. When `adblockEnabled == true`, SOCKS5 connection requests matching blocked domains (or their subdomains) are immediately rejected before leaving the machine. When `adblockEnabled == false`, all domains pass through normally (solving anti-adblock site lockouts instantly).
- **DPI Shield Mode:** When `dpiEnabled == true`, Go daemon fragments outbound TLS `ClientHello` packets (SNI split with `TCP_NODELAY`) and resolves DNS over HTTPS (Cloudflare `1.1.1.1/dns-query`). When `false`, acts as a zero-overhead pass-through.

### Rule C: Multi-Webview Tab Management, RAM Saver & WebView2 Quirks
- **Layout & Airspace Rule:** Main SvelteKit window renders ONLY the top browser chrome (`height: 84px`) and collapsible right sidebar (`width: 360px` when open). Because WebView2 renders as a native HWND above HTML elements, NEVER render floating dropdowns over the WebView area; instead, resize the active WebView (`set_bounds`) dynamically whenever a sidebar or drawer opens, or render menus inside the top `84px` / right sidebar area.
- **New Window / Pop-up Intercept:** Hook `on_new_window` on every child WebView so `target="_blank"` links and pop-ups open as a new internal tab (`create_tab`) instead of spawning external unmanaged windows.
- **Keyboard Shortcuts Forwarding:** Inject a `keydown` listener in `initialization_script` that intercepts `Ctrl+T` (new tab), `Ctrl+W` (close tab), `Ctrl+Tab` (next tab), and `F5` (reload) inside web pages and forwards them via Tauri IPC to the Rust/SvelteKit tab manager.
- **Tab Discarding (Memory Saver):** Tabs inactive for >5 minutes must have their `Webview` closed (`webview.close()`) while preserving `url`, `title`, and `favicon` in Rust state, recreating seamlessly on tab click.

### Rule D: Hybrid Media Downloader & Stream Sniffer
- Inject an `initialization_script` into every child WebView that hooks `window.fetch` and `XMLHttpRequest.prototype.open` to detect `.m3u8`, `.mpd`, and `.mp4` stream URLs, sending captured URLs + `document.cookie` + `location.href` (Referer) to Rust via Tauri IPC.
- Also inject a lightweight cosmetic YouTube ad-skipper/hider script that checks `adblock_enabled` status so YouTube video ads are skipped cleanly when AdBlock is ON.
- Provide a `download_media(url, format, referer, cookie)` Rust command invoking the `yt-dlp` sidecar (`--add-header` for Referer/Cookie, `--proxy socks5://127.0.0.1:10808`, `-x --audio-format mp3` for MP3 or best MP4 merge via `ffmpeg`) and emitting `download-progress` events.

### Rule E: Embedded MCP (Model Context Protocol) Server
- Expose a local MCP server (SSE on `http://127.0.0`) with tools: `list_tabs`, `get_active_tab_content`, `open_tab`, `navigate`, `toggle_dpi`, and `toggle_adblock`.

## 3. Build & Verification Commands
- **Build Go Daemon:** `cd sidecar-go && go build -ldflags="-s -w" -o ../src-tauri/binaries/serna-daemon-x86_64-pc-windows-msvc.exe ./cmd/daemon`
- **Verify Rust:** `cd src-tauri && cargo check`
- **Verify Frontend:** `npm run check`
