<p align="center">
  <img src="static/serna-icon.png" alt="Serna Browser Logo" width="112" height="112" />
</p>

<h1 align="center">Serna Browser</h1>

<p align="center">
  <strong>Privacy-first, zero-restart desktop browser with Adaptive DPI Shield, Network AdBlocker, Hybrid Stream Downloader, Encrypted Full-Text History Vault, Userscripts &amp; Embedded MCP Server.</strong>
</p>

<p align="center">
  <a href="#-english">🇬🇧 English</a> •
  <a href="#-türkçe">🇹🇷 Türkçe</a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/SvelteKit-5-FF3E00?logo=svelte&logoColor=white" alt="SvelteKit 5" />
  <img src="https://img.shields.io/badge/Rust-2021-DEA584?logo=rust&logoColor=black" alt="Rust" />
  <img src="https://img.shields.io/badge/Go-1.24-00ADD8?logo=go&logoColor=white" alt="Go 1.24" />
  <img src="https://img.shields.io/badge/Platform-Windows%20(WebView2)-0078D6?logo=windows&logoColor=white" alt="Windows WebView2" />
</p>

---

# 🇬🇧 English

## Overview

**Serna Browser** is a lightweight Chromium/Edge WebView2 desktop browser built with **Tauri v2 (Rust)**, **SvelteKit 5 (TypeScript + Tailwind CSS v4)**, and an always-on **Go network & MCP sidecar (`serna-daemon`)**.

It eliminates external VPN friction, restart-heavy proxy tweaks, and third-party media downloaders by bundling censorship/DPI circumvention, toggleable network-level adblocking, authenticated stream sniffing, an encrypted local full-text history vault, a userscript engine, and a local Model Context Protocol (MCP) server into a single native Windows shell.

## Key Features

### 1. Zero-Restart Adaptive DPI Shield & Multi-DoH
- **Always-on local SOCKS5 proxy (`127.0.0.1:10808`)**: Child WebViews initialize once with `--proxy-server="socks5://127.0.0.1:10808"` and host-resolver exclusion rules (`MAP * ~NOTFOUND , EXCLUDE 127.0.0.1`), allowing instant atomic toggles via the control API (`127.0.0.1:10809`) without restarting the browser or losing open tabs.
- **Adaptive TLS `ClientHello` Fragmentation (`sidecar-go/internal/dpi`)**: Automatically escalates across three user-space TCP fragmentation profiles (`aggressive-chunk`, `sni-split`, `small-sni-chunks`) on immediate RST/EOF/timeout and caches the working profile per host (30-minute TTL).
- **Fail-Closed Multi-DoH Resolver (`sidecar-go/internal/doh`)**: Resolves DNS via RFC 8484 IP-SAN bootstrap endpoints with zero system DNS leakage — **Cloudflare (`1.1.1.1`)**, **Google (`8.8.8.8`)**, **Quad9 (`9.9.9.9`)**, and **AdGuard (`94.140.14.14`)** — featuring latency/health tracking, cooldowns, and automatic failover.

### 2. Toggleable Network-Level AdBlocker
- **O(1) Domain Sinkhole (`sidecar-go/internal/adblock`)**: Rejects ad and tracker domains (and subdomains) inside the local SOCKS5 daemon before packets leave the machine, combining a built-in rule set with asynchronous external blocklist updates (StevenBlack / OISD).
- **Instant Pause/Resume**: Toggle AdBlock off mid-session on anti-adblock sites and turn it right back on with zero restart.

### 3. Multi-WebView Tabs & Automatic RAM Saver
- **Native Child WebViews (`src-tauri/src/tabs.rs`)**: Strict **80px top browser chrome** and **360px collapsible right sidebar** that dynamically resizes active WebView bounds (`set_bounds`) to respect Windows WebView2 HWND airspace rules.
- **Pop-up & Shortcut Interception**: `target="_blank"` links and pop-ups open cleanly as internal tabs. Page-level shortcuts (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `F5`, `Ctrl+H`) are forwarded from inside web pages to the shell.
- **Auto-Sleep (`Zzz`) RAM Saver**: Tabs inactive for **5+ minutes** automatically close their WebView process to reclaim RAM while preserving URL, title, and favicon, waking seamlessly on click.

### 4. Hybrid Media Downloader & Stream Sniffer
- **Live Stream Capture (`src-tauri/src/scripts.rs`)**: Hooks `window.fetch` and `XMLHttpRequest` inside tabs to detect `.m3u8`, `.mpd`, `.mp4`, and `.webm` streams along with `Referer` and `Cookie` headers.
- **Bundled `yt-dlp` + `ffmpeg` Engine (`src-tauri/src/downloader.rs`)**: Download either captured streams or the active page URL directly to MP4 or MP3, routed through the local SOCKS5 proxy so DPI-protected sites work seamlessly.
- **Queue Management**: Quality presets (`Best`, `1080p`, `720p`, `480p`, `360p`), up to **2 concurrent downloads**, pause/resume/cancel/delete controls, and custom output folder selection.

### 5. Encrypted Local Full-Text History Vault (Opt-In)
- **Privacy by Default (`src-tauri/src/history.rs`)**: Disabled by default. When enabled, indexes visited page text in an in-memory **SQLite FTS5** database (up to 5,000 records, 30-day automatic retention).
- **Encrypted at Rest**: Serialized in `SRNV` v1 format and encrypted using **AES-256-GCM** with a key protected by **Windows DPAPI**, auto-flushing every 2 minutes and on exit.
- **Instant RAM Wipe**: Locking the vault immediately wipes the in-memory FTS5 index until unlocked.
- **Automatic Sensitive Site Exclusions**: Never indexes Turkish & global banking/fintech domains, government & health portals (`turkiye.gov.tr`, e-Devlet, e-Nabız, MHRS, GİB, SGK, UYAP), webmail, password managers, or sensitive URL routes (`/login`, `/auth`, `/oauth`, `/checkout`, `/payment`, `/2fa`), plus user-defined custom domain exclusions.

### 6. Local Userscripts Engine
- **Auto-Seeded `~/.serna/scripts/` (`src-tauri/src/userscripts.rs`)**: Ships with built-in **YouTube Ad Skipper** (automatically synced with the AdBlock toggle) and **DuckDuckGo Promo Cleaner**.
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
| `127.0.0.1:10809` | HTTP | `serna-daemon` | Control API (`GET /status`, `POST /toggle-dpi`, `POST /toggle-adblock`) |
| `127.0.0.1:10810` | HTTP/SSE | `serna-daemon` | Embedded MCP server (`/sse` and `/message`) |
| `127.0.0.1:10811` | HTTP | Rust (`bridge.rs`) | Session-token-authenticated bridge for MCP & WebView IPC |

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

---
---

# 🇹🇷 Türkçe

## Genel Bakış

**Serna Browser**; **Tauri v2 (Rust)**, **SvelteKit 5 (TypeScript + Tailwind CSS v4)** ve sürekli çalışan hafif bir **Go ağ & MCP servisi (`serna-daemon`)** üzerine kurulu, Chromium/Edge WebView2 tabanlı, gizlilik ve özgürlük odaklı bir masaüstü tarayıcıdır.

Harici VPN zahmetini, yeniden başlatma gerektiren proxy ayarlarını ve üçüncü parti video indiricileri ortadan kaldırır; uyarlanabilir DPI aşma, anlık açılıp kapanabilen ağ seviyesi reklam engelleyici, akış yakalayıcı/medya indirici, şifreli tam metin geçmiş kasası, kullanıcı betiği (userscript) motoru ve yerel MCP sunucusunu tek bir hafif Windows uygulamasında birleştirir.

## Temel Özellikler

### 1. Yeniden Başlatmasız Uyarlanabilir DPI Kalkanı ve Çoklu DoH
- **Sürekli çalışan yerel SOCKS5 proxy (`127.0.0.1:10808`)**: Tüm sekme WebView'ları açılışta tek sefer `--proxy-server="socks5://127.0.0.1:10808"` ve DNS sızıntısını önleyen `MAP * ~NOTFOUND , EXCLUDE 127.0.0.1` kuralıyla başlatılır. DPI ve AdBlock durumları kontrol API'si (`127.0.0.1:10809`) üzerinden tarayıcıyı yeniden başlatmadan ve sekmeleri kaybetmeden anlık değiştirilir.
- **Uyarlanabilir TLS `ClientHello` Parçalama (`sidecar-go/internal/dpi`)**: Bağlantı RST/EOF/zaman aşımına uğradığında üç kullanıcı-alanı TCP parçalama stratejisi arasında (`aggressive-chunk`, `sni-split`, `small-sni-chunks`) otomatik geçiş yapar ve her alan adı için çalışan stratejiyi 30 dakika boyunca önbelleğe alır.
- **Fail-Closed Çoklu DoH Çözümleyici (`sidecar-go/internal/doh`)**: Sistem DNS'ine hiç başvurmadan RFC 8484 IP-SAN uç noktalarıyla şifreli DNS çözümü yapar — **Cloudflare (`1.1.1.1`)**, **Google (`8.8.8.8`)**, **Quad9 (`9.9.9.9`)** ve **AdGuard (`94.140.14.14`)** — gecikme/sağlık takibi ve otomatik yedekleme (failover) destekler.

### 2. Anlık Açılıp Kapanabilen Ağ Seviyesi Reklam Engelleyici
- **O(1) Alan Adı Engelleme (`sidecar-go/internal/adblock`)**: Reklam ve izleyici alan adlarını (ve alt alan adlarını) paket makineden çıkmadan SOCKS5 katmanında reddeder. Yerleşik listeye ek olarak StevenBlack / OISD listelerini arka planda asenkron günceller.
- **Anlık Duraklatma**: Anti-adblock uyarısı veren sitelerde tek tıkla kapatıp işiniz bitince anında yeniden açabilirsiniz.

### 3. Çoklu WebView Sekme Yönetimi ve Otomatik RAM Koruyucu
- **Yerel Alt WebView'lar (`src-tauri/src/tabs.rs`)**: Windows WebView2 HWND katman kuralına tam uyumlu **80px üst çubuk** ve açılıp kapanabilen **360px sağ yan panel** (`set_bounds` ile dinamik yeniden boyutlandırma).
- **Pop-up ve Kısayol Yakalama**: `target="_blank"` bağlantıları ve açılır pencereler yeni dahili sekme olarak açılır; web sayfalarının içinden `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `F5` ve `Ctrl+H` kısayolları tarayıcı kabuğuna iletilir.
- **Otomatik Sekme Uyutma (`Zzz`)**: **5 dakikadan** uzun süre kullanılmayan sekmelerin WebView süreci otomatik kapatılarak RAM boşaltılır; URL, başlık ve favicon korunur, tıklandığında anında uyanır.

### 4. Hibrit Medya İndirici ve Akış Yakalayıcı (Stream Sniffer)
- **Canlı Akış Algılama (`src-tauri/src/scripts.rs`)**: Sekmelerdeki `fetch` ve `XMLHttpRequest` isteklerini izleyerek `.m3u8`, `.mpd`, `.mp4` ve `.webm` akışlarını `Referer` ve `Cookie` bilgileriyle birlikte yakalar.
- **Dahili `yt-dlp` + `ffmpeg` Motoru (`src-tauri/src/downloader.rs`)**: Yakalanan akışları veya aktif sayfanın medyasını yerel SOCKS5 proxy üzerinden geçirerek MP4 veya MP3 olarak indirir.
- **Kuyruk Yönetimi**: Kalite seçenekleri (`En İyi`, `1080p`, `720p`, `480p`, `360p`), aynı anda **en fazla 2 eşzamanlı indirme**, duraklat/devam ettir/iptal et/dosya sil ve özel indirme klasörü seçimi.

### 5. Şifreli Yerel Tam Metin Geçmiş Kasası (İsteğe Bağlı)
- **Varsayılan Olarak Kapalı (`src-tauri/src/history.rs`)**: Yalnızca kullanıcı etkinleştirdiğinde çalışır. Ziyaret edilen sayfaların metinlerini bellek içi **SQLite FTS5** veritabanında indeksler (en fazla 5.000 kayıt, 30 gün otomatik saklama süresi).
- **Diskte Güçlü Şifreleme**: `SRNV` v1 formatında **AES-256-GCM** ve **Windows DPAPI** korumalı anahtarla şifrelenerek saklanır; her 2 dakikada bir ve çıkışta otomatik kaydedilir.
- **Anında RAM Temizliği**: Kasa kilitlendiğinde bellek içi FTS5 indeksi anında sıfırlanır.
- **Otomatik Hassas Site Hariç Tutma**: Türk ve küresel bankalar/fintekler, kamu ve sağlık portalları (`turkiye.gov.tr`, e-Devlet, e-Nabız, MHRS, GİB, SGK, UYAP), webmail, parola yöneticileri ve `/login`, `/auth`, `/oauth`, `/checkout`, `/payment`, `/2fa` gibi rotalar asla indekslenmez; ek olarak kendi hariç tutma listenizi oluşturabilirsiniz.

### 6. Yerel Kullanıcı Betiği (Userscripts) Motoru
- **Hazır `~/.serna/scripts/` Klasörü (`src-tauri/src/userscripts.rs`)**: İlk açılışta **YouTube Ad Skipper** (AdBlock anahtarıyla senkronize) ve **DuckDuckGo Promo Cleaner** betikleri otomatik eklenir.
- **Genişletilebilir**: `@name`, `@match` ve `@run-at` başlıklarına sahip kendi `.js` betiklerinizi `~/.serna/scripts/` klasörüne bırakarak kullanabilirsiniz.

### 7. Gömülü MCP Sunucusu ve Çift Dilli Arayüz
- **Yerel MCP SSE Uç Noktası (`http://127.0.0.1:10810/sse`)**: Yerel yapay zeka istemcilerinin (Claude Desktop, Cursor, Antigravity vb.) Serna Browser sekmelerini ve kalkanlarını kontrol etmesini sağlar.
- **Oturum Anahtarlı İç Köprü**: `serna-daemon`, Rust köprüsüyle (`127.0.0.1:10811`) her açılışta rastgele üretilen `SERNA_BRIDGE_TOKEN` (`X-Serna-Token`) ile güvenli haberleşir.
- **Tam Türkçe / İngilizce Arayüz**: Üst çubuktan tek tıkla `TR` / `EN` dil geçişi (`src/lib/i18n.ts`).

---

## Kurulum ve Çalıştırma (Windows)

### Gereksinimler
- **Windows 10 / 11 (x64)** ve **Microsoft Edge WebView2 Runtime** (Windows 11'de yerleşik)
- **Node.js** `20+` ve **npm**
- **Rust** araç takımı (`rustup`, MSVC build tools)
- **Go** `1.24+`

### 1. Depoyu Klonlayın ve Bağımlılıkları Yükleyin
```powershell
git clone https://github.com/KdirG/Serna.git
cd Serna
npm install
```

### 2. Go Ağ Servisini (`serna-daemon`) Derleyin
```powershell
cd sidecar-go
go build -ldflags="-s -w" -o ../src-tauri/binaries/serna-daemon-x86_64-pc-windows-msvc.exe ./cmd/daemon
cd ..
```

### 3. Medya Yan Uygulamalarını (`yt-dlp` ve `ffmpeg`) İndirin
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-binaries.ps1
```

### 4. Geliştirme Modunda Başlatın
```powershell
npm run tauri dev
```

### 5. Yayın (Production) Paketi Oluşturun
```powershell
npm run tauri build
```

### Doğrulama ve Test Komutları
```powershell
# Ön yüz tip kontrolü
npm run check

# Rust arka uç kontrolü
cd src-tauri && cargo check && cd ..

# Go servisi birim testleri (DoH, DPI, Proxy ara katmanı)
cd sidecar-go && go test ./... && cd ..
```

---

## MCP Entegrasyonu

Serna Browser çalışırken MCP SSE destekli herhangi bir yapay zeka istemcisini `http://127.0.0.1:10810/sse` adresine bağlayabilirsiniz:

```json
{
  "mcpServers": {
    "serna-browser": {
      "url": "http://127.0.0.1:10810/sse"
    }
  }
}
```

### Sunulan MCP Araçları

| Araç | Açıklama |
| :--- | :--- |
| `list_tabs` | Açık tüm sekmeleri (`id`, `title`, `url`, `active`, `sleeping`) listeler. |
| `get_active_tab_content` | Aktif sekmenin URL, başlık ve sayfa metin özetini döndürür. |
| `open_tab` | Belirtilen `url` ile yeni dahili sekme açar. |
| `navigate` | Aktif sekmeyi (veya belirtilen `tab_id` sekmesini) yeni bir `url` adresine yönlendirir. |
| `toggle_dpi` | Yeniden başlatmasız Uyarlanabilir DPI Kalkanını açıp kapatır. |
| `toggle_adblock` | Ağ seviyesi SOCKS5 reklam engelleyiciyi açıp kapatır. |
| `search_history` | Yerel FTS5 geçmiş kasasında arama yapar *(kullanıcının hem Geçmiş İndeksleme hem de MCP Geçmiş Erişimi izinlerini açıkça etkinleştirmesini gerektirir)*. |

## Klavye Kısayolları

| Kısayol | İşlev |
| :--- | :--- |
| `Ctrl + T` | Yeni sekme aç |
| `Ctrl + W` | Aktif sekmeyi kapat |
| `Ctrl + Tab` | Sonraki sekmeye geç |
| `F5` | Aktif sekmeyi yenile |
| `Ctrl + H` | Şifreli Geçmiş Kasası panelini aç / kapat |
