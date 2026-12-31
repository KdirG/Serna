<p align="center">
  <img src="static/serna-icon.png" alt="Serna Browser Logosu" width="112" height="112" />
</p>

<h1 align="center">Serna Browser</h1>

<p align="center">
  <strong>Hafif, yeniden başlatmasız Windows masaüstü tarayıcısı — Uyarlanabilir DPI Kalkanı, Ağ Seviyesi Reklam Engelleyici, Yerel Akış Yakalayıcı ve Medya İndirici, Tam Metin Geçmiş Arama, Kullanıcı Betikleri, Windows 11 Mica Arayüzü ve Gömülü MCP Sunucusu.</strong>
</p>

<p align="center">
  <a href="README.md">🇬🇧 English</a> &nbsp;|&nbsp; <strong>🇹🇷 Türkçe</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/SvelteKit-5-FF3E00?logo=svelte&logoColor=white" alt="SvelteKit 5" />
  <img src="https://img.shields.io/badge/Rust-2021-DEA584?logo=rust&logoColor=black" alt="Rust" />
  <img src="https://img.shields.io/badge/Go-1.24-00ADD8?logo=go&logoColor=white" alt="Go 1.24" />
  <img src="https://img.shields.io/badge/Platform-Windows%20(WebView2)-0078D6?logo=windows&logoColor=white" alt="Windows WebView2" />
</p>

---

## Genel Bakış

**Serna Browser**; **Tauri v2 (Rust)**, **SvelteKit 5 (TypeScript + Tailwind CSS v4)** ve kompakt bir **Go ağ & MCP servisi (`serna-daemon`, ~7.5 MB)** üzerine kurulu, ultra hafif bir Windows masaüstü tarayıcısıdır.

Uygulama paketine ayrı bir ~250 MB'lık Chromium motoru gömmek yerine Windows'un yerleşik **Edge WebView2 Runtime** altyapısını kullandığı için çok hafif kalır, hızlı açılır ve düşük RAM tüketir. Bu nedenle kendini  **hafiflik, hız ve pratik güç kullanıcısı araçları** üzerine kurulu günlük bir yardımcı tarayıcı olarak konumlandırır: yeniden başlatmasız DPI aşma, anlık açılıp kapanabilen ağ seviyesi reklam engelleyici, çapraz kaynak (cross-origin) akış yakalayıcı & medya indirici, şifreli yerel tam metin geçmiş arama, kullanıcı betikleri, Windows 11 Mica/Acrylic yerel pencere dokusu ve gömülü MCP sunucusunu tek kabukta toplar.

## Canlı Önizlemeler

### Çerçevesiz Aura Üst Çubuk, DPI Kalkanı ve AdBlock
![Serna Browser Aura Üst Çubuk ve Kalkanlar](docs/demos/demo-aura-shields-tr.gif)

### Ayarlar ve Gizlilik Merkezi (Arama Motorları, Oto-2K WebP Duvar Kağıdı ve Güncelleyici)
![Serna Browser Ayarlar ve Gizlilik Merkezi](docs/demos/demo-settings-tr.gif)

### Medya İndirici ve Şifreli Geçmiş Kasası
![Serna Browser Medya İndirici ve Şifreli Geçmiş Kasası](docs/demos/demo-media-history-tr.gif)

---

## Temel Özellikler

### 1. Ultra Hafif Mimari ve Yerel Windows 11 Deneyimi
- **Gömülü Motor Yükü Yok**: İşletim sistemindeki Edge WebView2 çalışma zamanını derlenmiş Rust çekirdeği ve ~7.5 MB'lık Go servisiyle birleştirir.
- **Akıllı Otomatik Sekme Uyutma (`Zzz`) (`src-tauri/src/tabs.rs`)**: **5 dakikadan** uzun süre kullanılmayan sekmelerin WebView süreci otomatik kapatılarak RAM boşaltılır (ses/video oynatan veya yarım kalmış form içeren sekmeler otomatik korunur); tıklandığında anında uyanır.
- **Windows 11 Mica / Acrylic Arayüzü**: Ek paket yükü (0 KB) olmadan yerel Windows 11 Mica / Acrylic buzlu cam üst çubuk ve yan panel dokusu.
- **Yerel HTML5 Tam Ekran, Oturum Geri Yükleme ve Yer İmleri**: Tam ekran videolarda 80px üst çubuk ve 360px yan panel tamamen gizlenir; açık sekmeler açılışta (arka plandakiler uyku modunda) geri yüklenir; adres çubuğundan tek tıkla yer imi eklenir.

### 2. Yeniden Başlatmasız Uyarlanabilir DPI Kalkanı ve Çoklu DoH
- **Sürekli çalışan yerel SOCKS5 proxy (`127.0.0.1:10808`)**: Tüm sekme WebView'ları açılışta tek sefer `--proxy-server="socks5://127.0.0.1:10808"` ve `MAP * ~NOTFOUND , EXCLUDE 127.0.0.1` kuralıyla başlatılır. DPI ve AdBlock durumları token korumalı kontrol API'si (`127.0.0.1:10809`) üzerinden tarayıcıyı yeniden başlatmadan ve sekmeleri kaybetmeden anlık değiştirilir.
- **Varsayılan durum (DPI Kalkanı KAPALI)**: Açılışta **DPI Kalkanı varsayılan olarak kapalıdır**; bu durumda proxy sıfır gecikmeli pass-through modunda çalışır ve **DNS sorguları işletim sisteminin (sistem) DNS'i üzerinden** gider. **DPI Kalkanı AÇILDIĞINDA** DNS çözümü anında **Fail-Closed Çoklu DoH** moduna geçer ve uyarlanabilir TLS parçalama devreye girer.
- **Uyarlanabilir TLS `ClientHello` Parçalama (`sidecar-go/internal/dpi`)**: Bağlantı RST/EOF/zaman aşımına uğradığında üç kullanıcı-alanı TCP parçalama stratejisi arasında (`aggressive-chunk`, `sni-split`, `small-sni-chunks`) otomatik geçiş yapar ve her alan adı için çalışan stratejiyi 30 dakika boyunca önbelleğe alır.
- **Fail-Closed Çoklu DoH Çözümleyici (`sidecar-go/internal/doh`)**: DPI Kalkanı açıkken sistem DNS'ine hiç düşmeden yalnızca RFC 8484 IP-SAN uç noktalarıyla şifreli DNS çözümü yapar — **Cloudflare (`1.1.1.1`)**, **Google (`8.8.8.8`)**, **Quad9 (`9.9.9.9`)**, **AdGuard (`94.140.14.14`)** ve **DNS.SB (`185.222.222.222`)** — gecikme/sağlık takibi ve otomatik yedekleme (failover) destekler.

### 3. Anlık Açılıp Kapanabilen Ağ Seviyesi Reklam Engelleyici ve Site İzin Listesi
- **O(1) Alan Adı Engelleme (`sidecar-go/internal/adblock`)**: Reklam ve izleyici alan adlarını (ve alt alan adlarını) paket makineden çıkmadan SOCKS5 katmanında reddeder. Yerleşik listeye ek olarak StevenBlack hosts listesini arka planda asenkron günceller.
- **Anlık Duraklatma ve Site Bazlı İzin**: Anti-adblock uyarısı veren sitelerde tek tıkla kapatabilir veya yalnızca ilgili siteyi izin listesine ekleyebilirsiniz (dahili YouTube Reklam Atlayıcı betiğiyle otomatik senkronize çalışır).

### 4. Yerel Ağ Akış Yakalayıcı (Stream Sniffer) ve Hibrit Medya İndirici
- **WebView2 Ağ Katmanı Akış Yakalama (`src-tauri/src/tabs.rs`)**: `WebResourceResponseReceived` üzerinden çalışarak çapraz kaynak (cross-origin) iframe oynatıcılarını, uzantısız veya maskelenmiş HLS/DASH manifest'lerini (`#EXTM3U` / `<MPD` gövde kontrolü), `video/*` yanıtlarını ve parçalı `octet-stream` videolarını `Referer` ve `Cookie` başlıklarıyla birlikte yakalar (`scripts.rs` içindeki JS `fetch`/`XHR` kancalarıyla desteklenir).
- **Dahili `yt-dlp` + `ffmpeg` Motoru (`src-tauri/src/downloader.rs`)**: Yakalanan akışları veya aktif sayfanın medyasını yerel SOCKS5 proxy üzerinden geçirerek MP4 veya MP3 olarak indirir.
- **Kalıcı Kuyruk Yönetimi**: Kalite seçenekleri (`En İyi`, `1080p`, `720p`, `480p`, `360p`), aynı anda **en fazla 2 eşzamanlı indirme**, duraklat/devam ettir/iptal et/dosya sil, uygulama kapanıp açıldığında korunan kuyruk ve özel indirme klasörü seçimi.

### 5. Yerel Tam Metin Geçmiş Arama Kasası (İsteğe Bağlı, Diskte Şifreli)
- **Varsayılan Olarak Kapalı (`src-tauri/src/history.rs`)**: Yalnızca kullanıcı etkinleştirdiğinde çalışır. Ziyaret edilen sayfaların metinlerini bellek içi **SQLite FTS5** veritabanında indeksler (en fazla 5.000 kayıt, 30 gün otomatik saklama süresi) ve çevrimdışı anlık kelime araması sunar.
- **Diskte Şifreleme ve Anında RAM Temizliği**: `SRNV` v1 formatında **AES-256-GCM** ve **Windows DPAPI** korumalı anahtarla şifrelenerek saklanır; her 2 dakikada bir ve çıkışta otomatik kaydedilir. Kasa kilitlendiğinde bellek içi FTS5 indeksi anında sıfırlanır.
- **Otomatik Hassas Site Hariç Tutma**: Türk ve küresel bankalar/fintekler, kamu ve sağlık portalları (`turkiye.gov.tr`, e-Devlet, e-Nabız, MHRS, GİB, SGK, UYAP), webmail, parola yöneticileri, yerel ağ IP'leri ve `/login`, `/auth`, `/oauth`, `/checkout`, `/payment`, `/2fa` gibi yol segmentleri otomatik hariç tutulur; ek olarak kendi hariç tutma listenizi oluşturabilirsiniz.

### 6. Yerel Kullanıcı Betiği (Userscripts) Motoru
- **Hazır `~/.serna/scripts/` Klasörü (`src-tauri/src/userscripts.rs`)**: İlk açılışta **YouTube Ad Skipper** (AdBlock anahtarıyla senkronize) ve **DuckDuckGo Promo Cleaner** betikleri otomatik eklenir.
- **Genişletilebilir**: `@name`, `@match` ve `@run-at` başlıklarına sahip kendi `.js` betiklerinizi `~/.serna/scripts/` klasörüne bırakarak kullanabilirsiniz.

### 7. Gömülü MCP Sunucusu ve Çift Dilli Arayüz
- **Yerel MCP SSE Uç Noktası (`http://127.0.0.1:10810/sse`)**: Yerel yapay zeka istemcilerinin (Claude Desktop, Cursor, Antigravity vb.) Serna Browser sekmelerini ve kalkanlarını kontrol etmesini sağlar.
- **Oturum Anahtarlı İç Köprü**: `serna-daemon`, Rust köprüsüyle (`127.0.0.1:10811`) her açılışta rastgele üretilen `SERNA_BRIDGE_TOKEN` (`X-Serna-Token`) ile güvenli haberleşir.
- **Tam Türkçe / İngilizce Arayüz**: Üst çubuktan tek tıkla `TR` / `EN` dil geçişi (`src/lib/i18n.ts`).

---

## Mimari

```mermaid
flowchart LR
    UI["SvelteKit 5 Arayüzü<br/>(80px Üst Çubuk + 360px Yan Panel)"] <-->|Tauri IPC| Rust["Tauri v2 Çekirdeği (Rust)<br/>Sekmeler • Geçmiş Kasası • İndirici • Userscripts"]
    Rust -->|Alt HWND Yönetimi| WV["Edge WebView2 Sekmeleri<br/>(Chromium Blink/V8)"]
    WV -->|SOCKS5 :10808| Go["serna-daemon (Go ~15MB)<br/>SOCKS5 • Uyarlanabilir DPI • Çoklu DoH • AdBlock"]
    UI -->|HTTP Kontrol :10809| Go
    MCP["Yerel Yapay Zeka İstemcisi<br/>(MCP SSE)"] <-->|SSE :10810/sse| Go
    Go <-->|X-Serna-Token :10811| Rust
    Rust -->|Yan Uygulamalar :10808| Media["yt-dlp + ffmpeg"]
```

### Yerel Portlar

| Port | Protokol | Bileşen | Görev |
| :--- | :--- | :--- | :--- |
| `127.0.0.1:10808` | SOCKS5 | `serna-daemon` | Ana tarayıcı ve `yt-dlp` proxy'si (Uyarlanabilir DPI + Çoklu DoH + AdBlock) |
| `127.0.0.1:10809` | HTTP | `serna-daemon` | Token korumalı Kontrol API'si (`X-Serna-Token`, sıkı `Origin`/`Host` kontrolü, CORS `*` yok) |
| `127.0.0.1:10810` | HTTP/SSE | `serna-daemon` | Bearer token korumalı MCP sunucusu (`/sse` ve `/message`, tarayıcı `Origin` isteklerini reddeder) |
| `127.0.0.1:10811` | HTTP | Rust (`bridge.rs`) | Yalnızca daemon-Rust RPC (`X-Serna-Token`; sekmeler yerel WebView2 `postMessage` kullanır) |

---

## Proje Yapısı

```text
serna-browser/
├── src/                        # SvelteKit 5 + Tailwind CSS v4 ön yüzü
│   ├── lib/
│   │   ├── i18n.ts             # Tam Türkçe (tr) & İngilizce (en) sözlük
│   │   └── components/ui/      # Yeniden kullanılabilir UI bileşenleri (bits-ui)
│   └── routes/+page.svelte     # Üst çubuk, sekme şeridi, Geçmiş ve Medya panelleri
├── src-tauri/                  # Tauri v2 Rust arka ucu
│   ├── src/
│   │   ├── lib.rs              # Uygulama yaşam döngüsü, sidecar ve Tauri komutları
│   │   ├── tabs.rs             # Çoklu WebView yöneticisi, boyutlandırma, 5 dk RAM koruyucu
│   │   ├── bridge.rs           # Anahtar korumalı yerel HTTP köprüsü (:10811)
│   │   ├── downloader.rs       # yt-dlp + ffmpeg kuyruk yöneticisi (maks. 2 eşzamanlı)
│   │   ├── history.rs          # AES-256-GCM + DPAPI şifreli SQLite FTS5 geçmiş kasası
│   │   ├── scripts.rs          # WebView başlangıç betikleri (akış yakalayıcı, kısayollar)
│   │   └── userscripts.rs      # ~/.serna/scripts/ yükleyici ve varsayılan betikler
│   ├── icons/                  # Uygulama ikonları (PNG & çoklu boyutlu ICO)
│   └── binaries/               # Sidecar ikilileri (git dışı; yerelde indirilir/derlenir)
├── sidecar-go/                 # Hafif Go ağ & MCP servisi
│   ├── cmd/daemon/main.go      # SOCKS5, Kontrol API ve MCP giriş noktası
│   └── internal/
│       ├── proxy/              # SOCKS5 sunucusu ve ara katman
│       ├── dpi/                # Uyarlanabilir TLS ClientHello parçalama motoru
│       ├── doh/                # Fail-closed çoklu RFC 8484 DoH çözümleyici
│       ├── adblock/            # O(1) alan adı engelleyici ve liste güncelleyici
│       ├── control/            # HTTP kontrol API'si (:10809)
│       └── mcp/                # MCP SSE sunucusu (:10810)
├── scripts/
│   └── fetch-binaries.ps1      # Windows x64 yt-dlp ve ffmpeg ikililerini indirir
└── static/
    └── serna-icon.png          # Serna Browser logosu
```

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
