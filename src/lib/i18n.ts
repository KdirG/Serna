export type Locale = 'tr' | 'en';
export type Dictionary = Messages;

export interface Messages {
  // Brand & Top Chrome
  brandName: string;
  tabListLabel: string;
  newTab: string;
  closeTab: string;
  sleepingTabTitle: string;
  sleepingTabBadge: string;
  back: string;
  forward: string;
  reload: string;
  addressBarLabel: string;
  addressBarPlaceholder: string;
  languageSwitchLabel: string;

  // Daemon & Shields
  proxyOnline: string;
  proxyOffline: string;
  retryConnection: string;
  dpiLabel: string;
  dpiTitle: string;
  adblockLabel: string;
  adblockTitle: string;
  stateOn: string;
  stateOff: string;
  stateOffline: string;
  stateUpdating: string;
  daemonOfflineBanner: string;
  daemonToggleError: string;

  // Sidebar Triggers & Titles
  historyBtn: string;
  historyBtnTitle: string;
  mediaBtn: string;
  mediaBtnTitle: string;
  closeSidebar: string;
  historyPanelTitle: string;
  historyPanelSubtitle: string;
  mediaPanelTitle: string;
  mediaPanelSubtitle: string;
  settingsBtn: string;
  settingsBtnTitle: string;
  settingsPanelTitle: string;
  settingsPanelSubtitle: string;
  searchEngineTitle: string;
  searchEngineHint: string;
  updaterTitle: string;
  updaterCurrentLabel: string;
  updaterCheckBtn: string;
  updaterChecking: string;
  updaterUpToDate: string;
  updaterAvailable: string;
  updaterInstallBtn: string;
  updaterDownloading: string;
  updaterLaunching: string;
  updaterOpenRelease: string;
  languageTitle: string;
  wallpaperTitle: string;
  wallpaperHint: string;
  wallpaperDefault: string;
  wallpaperNone: string;
  wallpaperCustom: string;
  wallpaperUploadBtn: string;
  wallpaperConverting: string;
  privacyTitle: string;
  privacyHint: string;
  clearDataBtn: string;
  clearDataConfirm: string;
  clearDataDone: string;
  clearingData: string;

  // Empty Canvas
  emptyHeadline: string;
  emptySubline: string;
  emptyNewTabCta: string;
  emptyShieldSummaryOn: string;
  emptyShieldSummaryOff: string;

  // History Panel
  historyVaultTitle: string;
  historyVaultSubtitle: string;
  historyMcpLabel: string;
  historyMcpSubtitle: string;
  allowed: string;
  blocked: string;
  unlockVault: string;
  lockVault: string;
  lockVaultHint: string;
  wipeAll: string;
  wipeAllConfirm: string;
  confirmWipe: string;
  cancel: string;
  historySearchLabel: string;
  historySearchPlaceholder: string;
  search: string;
  clearSearch: string;
  autoExcludedNote: string;
  excludeSite: string;
  removeExcludedDomain: string;
  searchingHistory: string;
  noHistoryMatches: string;
  noHistoryIndexed: string;
  vaultLockedTitle: string;
  vaultLockedBody: string;
  historyOffTitle: string;
  historyOffBody: string;

  // Media Panel
  mediaSettingsLabel: string;
  mediaSettingsToggle: string;
  downloadFolderLabel: string;
  openFolder: string;
  changeFolder: string;
  videoQualityLabel: string;
  maxConcurrentNote: string;
  qualityBest: string;
  activePageLabel: string;
  activePageBadge: string;
  noActiveTab: string;
  queueMp4: string;
  queueMp3: string;
  detectedMediaLabel: string;
  clearDetected: string;
  queueSelected: string;
  queueAll: string;
  noStreamsHint: string;
  selectStreamLabel: string;
  queueItemMp4: string;
  queueItemMp3: string;
  downloadQueueLabel: string;
  clearFinished: string;
  noDownloadsHint: string;
  statusQueued: string;
  statusPaused: string;
  statusCancelled: string;
  statusError: string;
  statusDone: string;
  pause: string;
  resume: string;
  showInExplorer: string;
  deleteFile: string;
  removeItem: string;
  deleteFileConfirm: string;
  confirmDelete: string;

  // Diagnostics & Technical Details
  techDetailsLabel: string;
  blockedCountShort: string;
  proxyEndpointLabel: string;
  mcpEndpointLabel: string;
  blockedDomainsLabel: string;
  copy: string;
  copied: string;

  // Friendly Errors
  previewModeNotice: string;
  actionFailedGeneric: string;
  retry: string;
}

const tr: Messages = {
  brandName: 'Serna',
  tabListLabel: 'Açık sekmeler',
  newTab: 'Yeni Sekme (Ctrl+T)',
  closeTab: 'Sekmeyi kapat',
  sleepingTabTitle: 'Uyku modunda (RAM tasarrufu)',
  sleepingTabBadge: 'Uyku',
  back: 'Geri (Alt+Sol)',
  forward: 'İleri (Alt+Sağ)',
  reload: 'Yenile (Ctrl+R)',
  addressBarLabel: 'Adres veya arama çubuğu',
  addressBarPlaceholder: 'DuckDuckGo ile ara veya adres yaz...',
  languageSwitchLabel: 'Arayüz dilini değiştir (TR / EN)',

  proxyOnline: 'Yerel proxy servisi aktif',
  proxyOffline: 'Yerel proxy servisi çevrimdışı',
  retryConnection: 'Yeniden Dene',
  dpiLabel: 'DPI Kalkanı',
  dpiTitle: 'Yeniden başlatmasız DPI Kalkanı — ISS engellerini aşar (DoH + TLS SNI)',
  adblockLabel: 'AdBlock',
  adblockTitle: 'Ağ seviyesi reklam ve izleyici engelleyici — anti-adblock sitelerde anlık duraklatılabilir',
  stateOn: 'AÇIK',
  stateOff: 'KAPALI',
  stateOffline: 'ÇEVRİMDIŞI',
  stateUpdating: '...',
  daemonOfflineBanner: 'Yerel proxy servisi yanıt vermiyor. DPI Kalkanı ve AdBlock şu an devre dışı.',
  daemonToggleError: 'Kalkan durumu değiştirilemedi. Servis bağlantısını kontrol et.',

  historyBtn: 'Geçmiş',
  historyBtnTitle: 'Şifreli tam metin geçmiş kasası (Ctrl+H)',
  mediaBtn: 'Medya',
  mediaBtnTitle: 'Yakalanan akışlar ve indirme yöneticisi (Ctrl+J)',
  closeSidebar: 'Yan paneli kapat (Esc)',
  historyPanelTitle: 'Şifreli Geçmiş',
  historyPanelSubtitle: 'Yerel tam metin arama kasası',
  mediaPanelTitle: 'Medya İndirici',
  mediaPanelSubtitle: 'Yakalanan akışlar ve indirme kuyruğu',
  settingsBtn: 'Ayarlar',
  settingsBtnTitle: 'Arama motoru ve otomatik güncelleme ayarları',
  settingsPanelTitle: 'Ayarlar',
  settingsPanelSubtitle: 'Arama motoru ve sürüm güncellemeleri',
  searchEngineTitle: 'Varsayılan Arama Motoru',
  searchEngineHint: 'Adres çubuğu ve giriş sekmesi aramalarında kullanılır.',
  updaterTitle: 'Otomatik Güncelleme',
  updaterCurrentLabel: 'Mevcut sürüm',
  updaterCheckBtn: 'Güncellemeleri Denetle',
  updaterChecking: 'Kontrol ediliyor...',
  updaterUpToDate: 'Serna Browser güncel.',
  updaterAvailable: 'Yeni sürüm mevcut',
  updaterInstallBtn: 'İndir ve Güncelle',
  updaterDownloading: 'Kurulum indiriliyor...',
  updaterLaunching: 'Kurulum başlatılıyor...',
  updaterOpenRelease: 'Sürüm Sayfasını Aç',
  languageTitle: 'Arayüz Dili',
  wallpaperTitle: 'Başlangıç Ekranı Duvar Kağıdı',
  wallpaperHint: 'Seçilen özel görseller otomatik olarak 2K WebP formatına sıkıştırılır.',
  wallpaperDefault: 'Doğa (Varsayılan)',
  wallpaperNone: 'Sade Koyu',
  wallpaperCustom: 'Özel Görsel',
  wallpaperUploadBtn: 'Görsel Seç (Oto WebP)',
  wallpaperConverting: 'WebP dönüştürülüyor...',
  privacyTitle: 'Gizlilik ve Veriler',
  privacyHint: 'Tüm sitelerin çerezlerini ve tarayıcı önbelleğini tek tıkla temizler.',
  clearDataBtn: 'Çerez ve Önbelleği Temizle',
  clearDataConfirm: 'Onayla ve Temizle',
  clearDataDone: 'Çerezler ve önbellek temizlendi.',
  clearingData: 'Temizleniyor...',

  emptyHeadline: 'Serna',
  emptySubline: 'Yeni bir sekme açarak başlayabilir veya yukarıdan DPI Kalkanı ve AdBlock durumunu yönetebilirsin.',
  emptyNewTabCta: 'Yeni Sekme Aç (Ctrl+T)',
  emptyShieldSummaryOn: 'Proxy aktif',
  emptyShieldSummaryOff: 'Proxy çalışmıyor, yeniden başlat',

  historyVaultTitle: 'Geçmiş İndeksleme',
  historyVaultSubtitle: 'Yalnızca cihazda şifreli saklanır',
  historyMcpLabel: 'AI araçlarının geçmişte aramasına izin ver',
  historyMcpSubtitle: 'Yerel MCP istemcileri için isteğe bağlı erişim',
  allowed: 'İZİNLİ',
  blocked: 'ENGEL',
  unlockVault: 'Kasayı Aç',
  lockVault: 'Kilitle (RAM Temizle)',
  lockVaultHint: 'Arama indeksini bellekten temizler',
  wipeAll: 'Tüm Geçmişi Sil',
  wipeAllConfirm: 'Tüm şifreli geçmiş kalıcı olarak silinsin mi?',
  confirmWipe: 'Kalıcı Sil',
  cancel: 'Vazgeç',
  historySearchLabel: 'Geçmişte ara',
  historySearchPlaceholder: 'Ziyaret edilen sayfa içeriğinde ara...',
  search: 'Ara',
  clearSearch: 'Aramayı temizle',
  autoExcludedNote: 'Banka, e-Devlet, e-posta ve giriş sayfaları otomatik hariç tutulur.',
  excludeSite: 'Siteyi Hariç Tut',
  removeExcludedDomain: 'Hariç tutulan siteyi kaldır',
  searchingHistory: 'Şifreli indeks aranıyor...',
  noHistoryMatches: 'Eşleşen sayfa bulunamadı.',
  noHistoryIndexed: 'Henüz indekslenmiş sayfa yok. Gezindikçe hassas olmayan sayfalar eklenir.',
  vaultLockedTitle: 'Kasa Kilitli',
  vaultLockedBody: 'Bellekteki arama indeksi temizlendi. Arama yapmak için kasayı aç.',
  historyOffTitle: 'Tam Metin Geçmiş Kapalı',
  historyOffBody: 'Ziyaret ettiğin sayfaların içeriğini cihazında şifreli olarak aramak için yukarıdan aç.',

  mediaSettingsLabel: 'İndirme Ayarları',
  mediaSettingsToggle: 'Ayarlar',
  downloadFolderLabel: 'İndirme Klasörü',
  openFolder: 'Aç',
  changeFolder: 'Değiştir',
  videoQualityLabel: 'Video Kalitesi (MP4)',
  maxConcurrentNote: 'En fazla 2 eşzamanlı',
  qualityBest: 'En İyi',
  activePageLabel: 'Aktif Sayfa',
  activePageBadge: 'YouTube / Web',
  noActiveTab: 'Aktif sekme yok',
  queueMp4: 'MP4 İndir',
  queueMp3: 'MP3 İndir',
  detectedMediaLabel: 'Yakalanan Medya',
  clearDetected: 'Temizle',
  queueSelected: 'Seçilenleri Ekle',
  queueAll: 'Tümünü Ekle',
  noStreamsHint: 'Bir video oynattığında .m3u8, .mpd, .mp4 veya .webm akışları burada otomatik görünür.',
  selectStreamLabel: 'Toplu kuyruk için akışı seç',
  queueItemMp4: 'MP4 Ekle',
  queueItemMp3: 'MP3 Ekle',
  downloadQueueLabel: 'İndirme Kuyruğu',
  clearFinished: 'Bitenleri Temizle',
  noDownloadsHint: 'Kuyrukta henüz indirme yok.',
  statusQueued: 'SIRADA',
  statusPaused: 'DURAKLATILDI',
  statusCancelled: 'İPTAL',
  statusError: 'HATA',
  statusDone: 'TAMAMLANDI',
  pause: 'Duraklat',
  resume: 'Devam Et',
  showInExplorer: 'Klasörde Göster',
  deleteFile: 'Dosyayı Sil',
  removeItem: 'Kaldır',
  deleteFileConfirm: 'Dosya diskten kalıcı silinsin mi?',
  confirmDelete: 'Diskten Sil',

  techDetailsLabel: 'Teknik Detaylar',
  blockedCountShort: 'engelli alan',
  proxyEndpointLabel: 'SOCKS5 / DoH',
  mcpEndpointLabel: 'MCP SSE Sunucusu',
  blockedDomainsLabel: 'Engelli Alan Adları',
  copy: 'Kopyala',
  copied: 'Kopyalandı',

  previewModeNotice: 'Masaüstü uygulaması (Tauri) dışında önizleme modundasın; yerel işlemler devre dışı.',
  actionFailedGeneric: 'İşlem tamamlanamadı. Tekrar deneyebilirsin.',
  retry: 'Tekrar Dene'
};

const en: Messages = {
  brandName: 'Serna',
  tabListLabel: 'Open tabs',
  newTab: 'New Tab (Ctrl+T)',
  closeTab: 'Close tab',
  sleepingTabTitle: 'Sleeping tab (RAM Saver)',
  sleepingTabBadge: 'Sleep',
  back: 'Back (Alt+Left)',
  forward: 'Forward (Alt+Right)',
  reload: 'Reload (Ctrl+R)',
  addressBarLabel: 'Address or search bar',
  addressBarPlaceholder: 'Search DuckDuckGo or enter URL...',
  languageSwitchLabel: 'Switch UI language (TR / EN)',

  proxyOnline: 'Local proxy daemon active',
  proxyOffline: 'Local proxy daemon offline',
  retryConnection: 'Retry',
  dpiLabel: 'DPI Shield',
  dpiTitle: 'Zero-restart DPI Shield — bypasses ISP blocks (DoH + TLS SNI)',
  adblockLabel: 'AdBlock',
  adblockTitle: 'Network-level ad & tracker blocker — pause instantly on anti-adblock sites',
  stateOn: 'ON',
  stateOff: 'OFF',
  stateOffline: 'OFFLINE',
  stateUpdating: '...',
  daemonOfflineBanner: 'Local proxy daemon is offline. DPI Shield and AdBlock are currently inactive.',
  daemonToggleError: 'Could not update shield state. Check daemon connection.',

  historyBtn: 'History',
  historyBtnTitle: 'Encrypted full-text history vault (Ctrl+H)',
  mediaBtn: 'Media',
  mediaBtnTitle: 'Detected streams and download queue (Ctrl+J)',
  closeSidebar: 'Close sidebar (Esc)',
  historyPanelTitle: 'History Vault',
  historyPanelSubtitle: 'Local encrypted full-text search',
  mediaPanelTitle: 'Media Downloader',
  mediaPanelSubtitle: 'Detected streams and download queue',
  settingsBtn: 'Settings',
  settingsBtnTitle: 'Search engine & automatic update settings',
  settingsPanelTitle: 'Settings',
  settingsPanelSubtitle: 'Search engine & app updates',
  searchEngineTitle: 'Default Search Engine',
  searchEngineHint: 'Used for address bar and start screen searches.',
  updaterTitle: 'Automatic Updates',
  updaterCurrentLabel: 'Current version',
  updaterCheckBtn: 'Check for Updates',
  updaterChecking: 'Checking...',
  updaterUpToDate: 'Serna Browser is up to date.',
  updaterAvailable: 'New version available',
  updaterInstallBtn: 'Download & Update',
  updaterDownloading: 'Downloading installer...',
  updaterLaunching: 'Launching installer...',
  updaterOpenRelease: 'Open Release Page',
  languageTitle: 'Interface Language',
  wallpaperTitle: 'Start Page Wallpaper',
  wallpaperHint: 'Custom images are automatically resized and compressed to 2K WebP.',
  wallpaperDefault: 'Nature (Default)',
  wallpaperNone: 'Solid Dark',
  wallpaperCustom: 'Custom Image',
  wallpaperUploadBtn: 'Choose Image (Auto WebP)',
  wallpaperConverting: 'Converting to WebP...',
  privacyTitle: 'Privacy & Data',
  privacyHint: 'Clears cookies and cached files across all websites in one click.',
  clearDataBtn: 'Clear Cookies & Cache',
  clearDataConfirm: 'Confirm & Clear',
  clearDataDone: 'Cookies and cache cleared.',
  clearingData: 'Clearing...',

  emptyHeadline: 'Serna',
  emptySubline: 'Open a new tab to start browsing, or toggle DPI Shield and AdBlock in the toolbar above.',
  emptyNewTabCta: 'Open New Tab (Ctrl+T)',
  emptyShieldSummaryOn: 'Proxy active',
  emptyShieldSummaryOff: 'Proxy offline, restart',

  historyVaultTitle: 'History Indexing',
  historyVaultSubtitle: 'Encrypted locally on this device',
  historyMcpLabel: 'Allow AI tools to search history',
  historyMcpSubtitle: 'Optional read access for local MCP clients',
  allowed: 'ALLOWED',
  blocked: 'BLOCKED',
  unlockVault: 'Unlock Vault',
  lockVault: 'Lock (Wipe RAM)',
  lockVaultHint: 'Clears the search index from memory',
  wipeAll: 'Wipe All History',
  wipeAllConfirm: 'Permanently wipe all encrypted history?',
  confirmWipe: 'Confirm Wipe',
  cancel: 'Cancel',
  historySearchLabel: 'Search visited history',
  historySearchPlaceholder: 'Search visited page content...',
  search: 'Search',
  clearSearch: 'Clear search',
  autoExcludedNote: 'Banking, e-Devlet, mail & login pages are auto-excluded.',
  excludeSite: 'Exclude Site',
  removeExcludedDomain: 'Remove excluded site',
  searchingHistory: 'Searching encrypted index...',
  noHistoryMatches: 'No matching pages found.',
  noHistoryIndexed: 'No pages indexed yet. Browse normally to index non-sensitive pages.',
  vaultLockedTitle: 'Vault Locked',
  vaultLockedBody: 'In-memory search index has been wiped. Unlock the vault to search.',
  historyOffTitle: 'Full-Text History is Off',
  historyOffBody: 'Turn on above to search visited page content locally in an encrypted vault.',

  mediaSettingsLabel: 'Download Settings',
  mediaSettingsToggle: 'Settings',
  downloadFolderLabel: 'Download Folder',
  openFolder: 'Open',
  changeFolder: 'Change',
  videoQualityLabel: 'Video Quality (MP4)',
  maxConcurrentNote: 'Max 2 concurrent',
  qualityBest: 'Best',
  activePageLabel: 'Active Page',
  activePageBadge: 'YouTube / Web',
  noActiveTab: 'No active tab',
  queueMp4: 'Queue MP4',
  queueMp3: 'Queue MP3',
  detectedMediaLabel: 'Detected Media',
  clearDetected: 'Clear',
  queueSelected: 'Queue Selected',
  queueAll: 'Queue All',
  noStreamsHint: 'Play a video to auto-detect .m3u8, .mpd, .mp4, or .webm streams here.',
  selectStreamLabel: 'Select stream for batch queue',
  queueItemMp4: 'Queue MP4',
  queueItemMp3: 'Queue MP3',
  downloadQueueLabel: 'Download Queue',
  clearFinished: 'Clear Finished',
  noDownloadsHint: 'No downloads in queue yet.',
  statusQueued: 'QUEUED',
  statusPaused: 'PAUSED',
  statusCancelled: 'CANCELLED',
  statusError: 'ERROR',
  statusDone: 'DONE',
  pause: 'Pause',
  resume: 'Resume',
  showInExplorer: 'Show File',
  deleteFile: 'Delete File',
  removeItem: 'Remove',
  deleteFileConfirm: 'Delete file from disk permanently?',
  confirmDelete: 'Delete from Disk',

  techDetailsLabel: 'Technical Details',
  blockedCountShort: 'blocked domains',
  proxyEndpointLabel: 'SOCKS5 / DoH',
  mcpEndpointLabel: 'MCP SSE Server',
  blockedDomainsLabel: 'Blocked Domains',
  copy: 'Copy',
  copied: 'Copied',

  previewModeNotice: 'Running in browser preview outside Tauri desktop; native actions are disabled.',
  actionFailedGeneric: 'Action could not be completed. Please try again.',
  retry: 'Retry'
};

export const dictionaries: Record<Locale, Messages> = { tr, en };

const LOCALE_STORAGE_KEY = 'serna_locale';

export function detectInitialLocale(): Locale {
  if (typeof window === 'undefined') return 'en';
  try {
    const saved = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (saved === 'tr' || saved === 'en') return saved;
  } catch {
    // Ignore storage access errors
  }
  const navLang = typeof navigator !== 'undefined' ? navigator.language.toLowerCase() : '';
  return navLang.startsWith('tr') ? 'tr' : 'en';
}

export function persistLocale(locale: Locale): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  } catch {
    // Ignore storage access errors
  }
}
