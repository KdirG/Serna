<p align="center">
  <img src="static/serna-icon.png" alt="Serna Browser Logo" width="112" height="112" />
</p>

<h1 align="center">Serna Browser</h1>

<p align="center">
  <strong>Lightweight, zero-restart Windows desktop browser with Adaptive DPI Shield, Network AdBlocker, Native Stream Sniffer &amp; Downloader, Local Full-Text History Search, Userscripts, Windows 11 Mica UI &amp; Embedded MCP Server.</strong>
</p>

<p align="center">
  <strong>🇬🇧 English</strong> &nbsp;|&nbsp; <a href="README.tr.md">🇹🇷 Türkçe</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/SvelteKit-5-FF3E00?logo=svelte&logoColor=white" alt="SvelteKit 5" />
  <img src="https://img.shields.io/badge/Rust-2021-DEA584?logo=rust&logoColor=black" alt="Rust" />
  <img src="https://img.shields.io/badge/Go-1.24-00ADD8?logo=go&logoColor=white" alt="Go 1.24" />
  <img src="https://img.shields.io/badge/Platform-Windows%20(WebView2)-0078D6?logo=windows&logoColor=white" alt="Windows WebView2" />
</p>

---

## Overview

**Serna Browser** is an ultra-lightweight Windows desktop browser built with **Tauri v2 (Rust)**, **SvelteKit 5 (TypeScript + Tailwind CSS v4)**, and a compact **Go network & MCP sidecar (`serna-daemon`, ~7.5 MB)**.

Because it uses Windows' built-in **Edge WebView2 Runtime** instead of bundling a separate ~250 MB Chromium engine, Serna stays small, fast to launch, and easy on RAM — making it a practical daily **power-user & utility browser** . It brings together zero-restart DPI circumvention, toggleable network-level adblocking, native cross-origin stream sniffing & downloading, encrypted local full-text history search, userscripts, Windows 11 Mica/Acrylic native visuals, and an embedded Model Context Protocol (MCP) server in one cohesive shell.

## Live Previews

### Frameless Aura Top Bar, DPI Shield & AdBlock
![Serna Browser Aura Top Bar and Shields](docs/demos/demo-aura-shields-en.gif)

### Settings & Privacy Center (Search Engines, Auto-2K WebP Wallpapers & Auto-Updater)
![Serna Browser Settings and Privacy Center](docs/demos/demo-settings-en.gif)

### Media Downloader & Encrypted History Vault
![Serna Browser Media Downloader and History Vault](docs/demos/demo-media-history-en.gif)

---

## Key Features

### 1. Ultra-Lightweight Footprint & Native Windows 11 Feel
- **Zero Bundled Browser Engine Overhead**: Leverages the OS-native Edge WebView2 runtime paired with a compiled Rust shell and a ~7.5 MB Go sidecar.
- **Smart Auto-Sleep (`Zzz`) RAM Saver (`src-tauri/src/tabs.rs`)**: Tabs inactive for **5+ minutes** automatically discard their WebView process to reclaim RAM (while automatically skipping tabs playing audio/video or with unsaved form input), preserving URL, title, and favicon and waking seamlessly on click.
- **Windows 11 Mica / Acrylic Chrome**: Native translucent frosted glass (`transparent: true` + `mica`/`acrylic` window effects) with zero extra binary size.
- **Native HTML5 Fullscreen, Session Restore & Bookmarks**: Fullscreen video cleanly hides the 80px top chrome and 360px sidebar; open tabs restore on launch (with background tabs sleeping); one-click bookmarking directly from the address bar.

### 2. Zero-Restart Adaptive DPI Shield & Multi-DoH
- **Always-on local SOCKS5 proxy (`127.0.0.1:10808`)**: Child WebViews initialize once with `--proxy-server="socks5://127.0.0.1:10808"` and host-resolver exclusion rules (`MAP * ~NOTFOUND , EXCLUDE 127.0.0.1`), allowing instant atomic toggles via the token-authenticated control API (`127.0.0.1:10809`) without restarting the browser or losing open tabs.
- **Default state (DPI Shield OFF)**: On startup, **DPI Shield is OFF by default** so outbound connections act as a zero-overhead pass-through using the **OS/system DNS**. Turning **DPI Shield ON** immediately switches DNS resolution to **Fail-Closed Multi-DoH** and enables adaptive TLS fragmentation.
- **Adaptive TLS `ClientHello` Fragmentation (`sidecar-go/internal/dpi`)**: Automatically escalates across three user-space TCP fragmentation profiles (`aggressive-chunk`, `sni-split`, `small-sni-chunks`) on immediate RST/EOF/timeout and caches the working profile per host (30-minute TTL).
- **Fail-Closed Multi-DoH Resolver (`sidecar-go/internal/doh`)**: When DPI Shield is ON, resolves DNS exclusively via RFC 8484 IP-SAN bootstrap endpoints with zero fallback to system DNS — **Cloudflare (`1.1.1.1`)**, **Google (`8.8.8.8`)**, **Quad9 (`9.9.9.9`)**, **AdGuard (`94.140.14.14`)**, and **DNS.SB (`185.222.222.222`)** — featuring latency/health tracking, cooldowns, and automatic failover.

### 3. Toggleable Network-Level AdBlocker & Per-Site Allowlist
- **O(1) Domain Sinkhole (`sidecar-go/internal/adblock`)**: Rejects ad and tracker domains (and subdomains) inside the local SOCKS5 daemon before packets leave the machine, combining a built-in rule set with asynchronous StevenBlack hosts updates.
- **Instant Pause/Resume & Per-Site Allowlist**: Toggle AdBlock off mid-session on anti-adblock sites or whitelist individual domains with zero restart (automatically synced with the built-in YouTube Ad Skipper userscript).

### 4. Native Stream Sniffer & Hybrid Media Downloader
- **Native WebView2 Network Sniffer (`src-tauri/src/tabs.rs`)**: Hooks `WebResourceResponseReceived` at the browser network layer — capturing cross-origin iframe players, extensionless HLS/DASH manifests (`#EXTM3U` / `<MPD` body-magic inspection), `video/*` responses, and ranged octet-stream videos alongside `Referer` and `Cookie` headers (complemented by JS `fetch`/`XHR` hooks in `scripts.rs`).
- **Bundled `yt-dlp` + `ffmpeg` Engine (`src-tauri/src/downloader.rs`)**: Download either captured streams or the active page URL directly to MP4 or MP3, routed through the local SOCKS5 proxy so DPI-protected sites work seamlessly.
- **Persistent Queue Management**: Quality presets (`Best`, `1080p`, `720p`, `480p`, `360p`), up to **2 concurrent downloads**, pause/resume/cancel/delete controls, persisted queue across restarts, and custom output folder selection.

### 5. Local Full-Text History Vault (Opt-In, Encrypted at Rest)
- **Opt-In by Default (`src-tauri/src/history.rs`)**: Disabled by default. When enabled, indexes visited page text in an in-memory **SQLite FTS5** database (up to 5,000 records, 30-day automatic retention) for instant offline keyword search.
- **Encrypted at Rest & Instant RAM Wipe**: Serialized in `SRNV` v1 format and encrypted using **AES-256-GCM** with a key protected by **Windows DPAPI**, auto-flushing every 2 minutes and on exit; locking the vault immediately clears the in-memory FTS5 index.
- **Automatic Sensitive Site Exclusions**: Automatically skips Turkish & global banking/fintech domains, government & health portals (`turkiye.gov.tr`, e-Devlet, e-Nabız, MHRS, GİB, SGK, UYAP), webmail, password managers, local network IPs, and sensitive URL segments (`/login`, `/auth`, `/oauth`, `/checkout`, `/payment`, `/2fa`), plus user-defined domain exclusions.

### 6. Local Userscripts Engine
- **Auto-Seeded `~/.serna/scripts/` (`src-tauri/src/userscripts.rs`)**: Ships with built-in **YouTube Ad Skipper** (synced via host flag with the AdBlock toggle) and **DuckDuckGo Promo Cleaner**.
- **Extensible**: Drop any `.js` userscript with `@name`, `@match`, and `@run-at` metadata headers into `~/.serna/scripts/`.

### 7. Embedded MCP (Model Context Protocol) Server & Bilingual UI
- **Local MCP SSE Endpoint (`http://127.0.0.1:10810/sse`)**: Allows local AI agents (Claude Desktop, Cursor, Antigravity, etc.) to inspect and control Serna Browser over MCP `2024-11-05`.
- **Token-Authenticated Internal Bridge**: `serna-daemon` communicates with Rust (`127.0.0.1:10811`) using a per-session random `SERNA_BRIDGE_TOKEN` (`X-Serna-Token`).
- **Full Turkish / English UI**: Instant `TR` / `EN` language toggle right in the top bar (`src/lib/i18n.ts`).

---

## Architecture

```mermaid
flowchart LR
    UI["SvelteKit 5 Shell<br/>(80px Chrome + 360px Sidebar)"] <-->|Tauri IPC| Rust["Tauri v2 Core (Rust)<br/>Tabs • History Vault • Downloader • Userscripts"]
    Rust -->|Manages child HWNDs| WV["Edge WebView2 Tabs<br/>(Chromium Blink/V8)"]
    WV -->|SOCKS5 :10808| Go["serna-daemon (Go ~15MB)<br/>SOCKS5 • Adaptive DPI • Multi-DoH • AdBlock"]
    UI -->|HTTP Control :10809| Go
    MCP["Local AI Client<br/>(MCP SSE)"] <-->|SSE :10810/sse| Go
    Go <-->|X-Serna-Token :10811| Rust
    Rust -->|Sidecars via :10808| Media["yt-dlp + ffmpeg"]
```

### Local Ports

| Port | Protocol | Component | Purpose |
| :--- | :--- | :--- | :--- |
| `127.0.0.1:10808` | SOCKS5 | `serna-daemon` | Main browser & `yt-dlp` proxy (Adaptive DPI + Multi-DoH + AdBlock sinkhole) |
| `127.0.0.1:10809` | HTTP | `serna-daemon` | Token-authenticated Control API (`X-Serna-Token`, strict `Origin`/`Host` checks, no CORS `*`) |
| `127.0.0.1:10810` | HTTP/SSE | `serna-daemon` | Bearer-token-authenticated MCP server (`/sse` and `/message`, rejects browser `Origin` headers) |
| `127.0.0.1:10811` | HTTP | Rust (`bridge.rs`) | Private daemon-to-Rust RPC (`X-Serna-Token`, no browser access; tabs use native WebView2 `postMessage`) |

---

## Project Structure

```text
serna-browser/
├── src/                        # SvelteKit 5 + Tailwind CSS v4 frontend
│   ├── lib/
│   │   ├── i18n.ts             # Full Turkish (tr) & English (en) dictionary
│   │   └── components/ui/      # Reusable UI primitives (bits-ui)
│   └── routes/+page.svelte     # Top chrome, tab strip, History & Media sidebars
├── src-tauri/                  # Tauri v2 Rust backend
│   ├── src/
│   │   ├── lib.rs              # App lifecycle, sidecar management, Tauri commands
│   │   ├── tabs.rs             # Multi-WebView manager, bounds, 5-min RAM saver
│   │   ├── bridge.rs           # Authenticated local HTTP bridge (:10811)
│   │   ├── downloader.rs       # yt-dlp + ffmpeg queue manager (max 2 concurrent)
│   │   ├── history.rs          # AES-256-GCM + DPAPI encrypted SQLite FTS5 vault
│   │   ├── scripts.rs          # WebView init scripts (sniffer, shortcuts, hooks)
│   │   └── userscripts.rs      # ~/.serna/scripts/ loader & default scripts
│   ├── icons/                  # App icons (PNG & multi-res ICO)
│   └── binaries/               # Sidecar binaries (ignored in git; fetched/built locally)
├── sidecar-go/                 # Lightweight Go network & MCP daemon
│   ├── cmd/daemon/main.go      # Entrypoint wiring SOCKS5, Control API & MCP
│   └── internal/
│       ├── proxy/              # SOCKS5 server & middleware
│       ├── dpi/                # Adaptive TLS ClientHello fragmentation engine
│       ├── doh/                # Fail-closed multi-provider RFC 8484 DoH resolver
│       ├── adblock/            # O(1) domain sinkhole & external list loader
│       ├── control/            # HTTP control API (:10809)
│       └── mcp/                # MCP SSE server (:10810)
├── scripts/
│   └── fetch-binaries.ps1      # Downloads yt-dlp & ffmpeg Windows x64 sidecars
└── static/
    └── serna-icon.png          # Serna Browser brand icon
```

---

## Getting Started (Windows)

### Prerequisites
- **Windows 10 / 11 (x64)** with **Microsoft Edge WebView2 Runtime** (pre-installed on Windows 11)
- **Node.js** `20+` and **npm**
- **Rust** toolchain (`rustup`, MSVC build tools)
- **Go** `1.24+`

### 1. Clone & Install Frontend Dependencies
```powershell
git clone https://github.com/KdirG/Serna.git
cd Serna
npm install
```

### 2. Build the Go Network Daemon (`serna-daemon`)
```powershell
cd sidecar-go
go build -ldflags="-s -w" -o ../src-tauri/binaries/serna-daemon-x86_64-pc-windows-msvc.exe ./cmd/daemon
cd ..
```

### 3. Fetch Media Sidecars (`yt-dlp` & `ffmpeg`)
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-binaries.ps1
```

### 4. Run in Development Mode
```powershell
npm run tauri dev
```

### 5. Build Production Release
```powershell
npm run tauri build
```

### Verification & Tests
```powershell
# Frontend typecheck
npm run check

# Rust backend check
cd src-tauri && cargo check && cd ..

# Go sidecar unit tests (DoH, DPI, Proxy middleware)
cd sidecar-go && go test ./... && cd ..
```

---

## MCP Integration

When Serna Browser is running, connect any MCP SSE-compatible client to `http://127.0.0.1:10810/sse`:

```json
{
  "mcpServers": {
    "serna-browser": {
      "url": "http://127.0.0.1:10810/sse"
    }
  }
}
```

### Available MCP Tools

| Tool | Description |
| :--- | :--- |
| `list_tabs` | Lists all open tabs (`id`, `title`, `url`, `active`, `sleeping`). |
| `get_active_tab_content` | Returns URL, title, and page text snapshot of the active tab. |
| `open_tab` | Opens a new internal browser tab at the specified `url`. |
| `navigate` | Navigates the active tab (or a specific `tab_id`) to a new `url`. |
| `toggle_dpi` | Atomically toggles the zero-restart Adaptive DPI Shield. |
| `toggle_adblock` | Atomically toggles the network-level SOCKS5 AdBlocker sinkhole. |
| `search_history` | Queries the local FTS5 history vault *(requires both History Indexing and MCP History Access to be explicitly enabled by the user)*. |

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + T` | Open new tab |
| `Ctrl + W` | Close active tab |
| `Ctrl + Tab` | Switch to next tab |
| `F5` | Reload active tab |
| `Ctrl + H` | Toggle Encrypted History Vault sidebar |
