# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Broad open-source general audience (Turkish and international users) who want a daily desktop browser built for maximum privacy and maximum freedom—covering unrestricted web access, ad/tracker blocking, local media capture, private full-text history search, and optional local AI agent control.

- **Languages:** Bilingual Turkish and English (`tr` / `en`).

## Product Purpose

Serna Browser is a Chromium/WebView2-based desktop browser designed to deliver **maximum privacy** and **maximum freedom** out of the box. It removes the friction of external VPNs, restart-heavy proxy tweaks, and third-party downloaders by combining censorship/DPI bypass, toggleable network adblocking, stream sniffing and media downloading, an encrypted local full-text history vault, and a local MCP server in a single lightweight shell.

## Positioning

A zero-restart local privacy and freedom stack integrated directly into a lightweight desktop browser:

- An always-on local Go SOCKS5 daemon (`serna-daemon`, ~15 MB RAM) enables atomic, zero-restart toggling of **DPI Shield** (TLS `ClientHello` SNI fragmentation + DNS over HTTPS) and **network-level AdBlock** (domain sinkhole) without relaunching the browser or losing open tabs.
- Built-in **hybrid stream sniffer & downloader** (`yt-dlp` + `ffmpeg` sidecars) captures authenticated `.m3u8`/`.mpd`/`.mp4`/`.webm` streams with referer/cookies and queues local MP4/MP3 downloads.
- Opt-in **encrypted full-text history vault** indexes visited page text in RAM (FTS5), encrypts at rest with AES-256-GCM + Windows DPAPI, wipes RAM on lock, and automatically excludes sensitive financial, government, webmail, password-manager, and authentication pages.
- Embedded **local MCP SSE server** (`127.0.0.1:10810/sse`) lets local AI agents inspect and control browser tabs, toggles, and (when explicitly allowed) history search.

## Operating Context

- Desktop browsing on Windows (Tauri v2 + Edge WebView2) with multi-tab keyboard workflows (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `F5`, `Ctrl+H`).
- Users toggle DPI Shield mid-session on restricted networks, pause AdBlock instantly on anti-adblock sites, capture and queue video/audio downloads from active tabs into a local folder, search past visited content locally, or connect local MCP-compatible AI clients.

## Capabilities and Constraints

### Confirmed Capabilities (in codebase)
- **Zero-Restart DPI Shield & Network AdBlocker:** Local SOCKS5 proxy (`127.0.0.1:10808`) and HTTP control API (`127.0.0.1:10809`) supporting instant DPI (DoH + TLS SNI split) and AdBlock (StevenBlack/OISD sinkhole + YouTube cosmetic ad-skipper) toggles.
- **Multi-WebView Tab Management & RAM Saver:** Child WebViews managed in Rust, `target="_blank"`/pop-up interception into internal tabs, keyboard shortcut forwarding, and automatic tab discarding (sleeping `Zzz`) after 5 minutes of inactivity while preserving URL, title, and favicon.
- **Hybrid Media Downloader & Stream Sniffer:** Detects `.m3u8`, `.mpd`, `.mp4`, `.webm` streams and active-page media; supports quality selection (`Best`, `1080p`, `720p`, `480p`, `360p`), MP4/MP3 queueing (max 2 concurrent), pause/resume/cancel/delete, and custom download folder selection.
- **Encrypted Local Full-Text History Vault:** Opt-in RAM FTS5 search encrypted at rest (AES-256-GCM + Windows DPAPI), lock/wipe-RAM control, 30-day retention, automatic exclusion of Turkish & global banks, e-Devlet/e-Nabız/MHRS/GİB/SGK/UYAP, webmail, password managers, and auth/payment routes, plus custom domain exclusions and opt-in MCP `search_history` access.
- **Embedded MCP SSE Server:** Exposes `list_tabs`, `get_active_tab_content`, `open_tab`, `navigate`, `toggle_dpi`, `toggle_adblock`, and `search_history` on `127.0.0.1:10810/sse`.

### Technical Constraints (from codebase)
- **WebView2 HWND Airspace Rule:** Native child WebViews render above HTML elements. All browser UI must stay strictly inside the top chrome (`84px`) and collapsible right sidebar (`360px`, dynamically resizing active WebView bounds via `set_bounds`). Never render floating dropdowns, popovers, or modals over the WebView viewport area.
- **Single-Init Proxy Architecture:** Child WebViews initialize once with `--proxy-server="socks5://127.0.0.1:10808"` and host-resolver exclusion rules; runtime proxy/DPI/AdBlock state changes occur atomically in `serna-daemon`.
- **Current Runtime Target:** Windows (`x86_64-pc-windows-msvc` sidecars, Edge WebView2, Windows DPAPI).

### Localization & Open Decisions
- **Bilingual UI (`tr` / `en`):** Confirmed product requirement; current UI copy in `src/routes/+page.svelte` is English-only and i18n is not yet implemented.
- **Open / Undecided:** No additional user-imposed constraints at this stage (cross-platform expansion beyond Windows, sync/account model, extension support, and open-source licensing/distribution details remain open).

## Brand Commitments

- **Product Name:** Serna Browser (`serna-browser`).
- **Existing Assets:** App icons in `src-tauri/icons/` (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.ico`).

## Evidence on Hand

- Working desktop browser codebase: SvelteKit 5 + Tailwind CSS v4 shell (`src/`), Rust/Tauri v2 backend (`src-tauri/`), Go proxy/DPI/AdBlock/MCP sidecar (`sidecar-go/`), and bundled `yt-dlp` / `ffmpeg` / `serna-daemon` binaries (`src-tauri/binaries/`).
- Technical architecture specification in `AGENTS.md`.
- **Absences (do not fabricate):** No external marketing copy, user testimonials, performance benchmarks, or press assets exist yet.

## Product Principles

1. **Maximum privacy by default, opt-in for persistence:** Adblocking is active out of the box; full-text history indexing and MCP history access are opt-in, sensitive domains are excluded automatically, and in-memory indexes can be wiped on lock.
2. **Maximum freedom with zero friction:** DPI bypass and AdBlock state switch atomically mid-session without restarting the browser or interrupting active tabs.
3. **Local ownership of media and data:** Stream capture, `yt-dlp`/`ffmpeg` downloads, and encrypted history stay on the user's machine with no forced cloud accounts.
4. **Lightweight footprint and native honesty:** Inactive tabs sleep automatically to conserve RAM, and browser chrome respects the WebView2 HWND airspace boundary without fragile overlay hacks.
5. **Clear and approachable in both Turkish and English:** Privacy, network, and media controls should be immediately understandable to a broad open-source audience without requiring deep networking expertise.
