<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { X, History, Download, Settings, CircleAlert } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import {
    dictionaries,
    detectInitialLocale,
    persistLocale,
    type Locale
  } from '$lib/i18n';
  import TopChrome from '$lib/components/browser/TopChrome.svelte';
  import HistoryPanel from '$lib/components/browser/HistoryPanel.svelte';
  import MediaPanel from '$lib/components/browser/MediaPanel.svelte';
  import SettingsPanel from '$lib/components/browser/SettingsPanel.svelte';
  import SidebarFooter from '$lib/components/browser/SidebarFooter.svelte';
  import {
    SEARCH_ENGINES,
    type SearchEngineId,
    type UpdateInfo,
    type WallpaperConfig,
    type WallpaperMode,
    type TabInfo,
    type DetectedStream,
    type DownloadProgress,
    type DaemonStatus,
    type HistoryStatus,
    type HistorySearchHit,
    type Bookmark,
    type QualityOption
  } from '$lib/components/browser/types';

  const CONTROL_API = 'http://127.0.0.1:10809';
  const MCP_ENDPOINT = 'http://127.0.0.1:10810/sse';

  function isTauriRuntime(): boolean {
    return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  }

  let locale = $state<Locale>('en');
  let t = $derived(dictionaries[locale]);
  let inTauri = $state(false);

  let tabs = $state<TabInfo[]>([]);
  let urlInput = $state('');
  let urlFocused = $state(false);
  let urlInputEl = $state<HTMLInputElement | null>(null);
  let sidebarOpen = $state(false);
  let isFullscreen = $state(false);
  let isMaximized = $state(false);
  let sidebarPanel = $state<'media' | 'history' | 'settings'>('media');
  let mediaSubTab = $state<'streams' | 'downloads'>('streams');
  let searchEngine = $state<SearchEngineId>('duckduckgo');
  let updateInfo = $state<UpdateInfo | null>(null);
  let updateChecking = $state(false);
  let updateState = $state<'idle' | 'downloading' | 'launching'>('idle');
  let updateError = $state('');
  let wallpaper = $state<WallpaperConfig>({ mode: 'default', custom_data_url: null });
  let wallpaperBusy = $state(false);
  let wallpaperMessage = $state('');
  let wallpaperError = $state('');
  let clearingData = $state(false);
  let clearDataMessage = $state('');
  let clearDataError = $state('');

  let dpiEnabled = $state(false);
  let adblockEnabled = $state(true);
  let lastSyncedAdblock: boolean | null = null;
  let blockedDomainsCount = $state(0);
  let allowedDomains = $state<string[]>([]);
  let dohProvider = $state('cloudflare');
  let daemonConnected = $state(false);
  let daemonChecking = $state(false);
  let daemonMessage = $state('');
  let togglingDpi = $state(false);
  let togglingAdblock = $state(false);
  let controlToken = $state('');
  let mcpToken = $state('');

  let historyStatus = $state<HistoryStatus>({
    enabled: false,
    mcp_access_enabled: false,
    locked: true,
    retention_days: 30,
    excluded_domains: [],
    indexed_count: 0
  });
  let historyQuery = $state('');
  let historyHits = $state<HistorySearchHit[]>([]);
  let historyError = $state('');
  let historySearching = $state(false);
  let historyBusy = $state(false);
  let confirmWipeHistory = $state(false);

  let streams = $state<DetectedStream[]>([]);
  let bookmarks = $state<Bookmark[]>([]);
  let selectedStreamUrls = $state<string[]>([]);
  let selectedQuality = $state<QualityOption>('best');
  let downloads = $state<DownloadProgress[]>([]);
  let downloadFolder = $state('');
  let mediaSettingsOpen = $state(false);
  let mediaError = $state('');
  let tabError = $state('');
  let confirmDeleteId = $state<string | null>(null);

  let techDetailsOpen = $state(false);
  let copiedKey = $state<string | null>(null);
  let liveAnnouncement = $state('');

  let activeTab = $derived(tabs.find((tab) => tab.active) ?? null);
  let isStartPage = $derived(!activeTab || activeTab.url === 'serna://newtab');
  let activeSearchEngineName = $derived(
    SEARCH_ENGINES.find((e) => e.id === searchEngine)?.name ?? 'DuckDuckGo'
  );
  let searchPlaceholder = $derived(
    locale === 'tr'
      ? `${activeSearchEngineName} ile ara veya adres yaz...`
      : `Search ${activeSearchEngineName} or enter URL...`
  );
  let customWallpaperStyle = $derived(
    isStartPage && wallpaper.mode === 'custom' && wallpaper.custom_data_url
      ? `background-color: #09090b; background-image: linear-gradient(rgba(0, 0, 0, 0.3), rgba(0, 0, 0, 0.4)), url("${wallpaper.custom_data_url}"); background-size: cover; background-position: center; background-repeat: no-repeat;`
      : ''
  );
  let isActiveTabBookmarked = $derived(
    !!activeTab?.url && bookmarks.some((b) => b.url === activeTab.url)
  );
  let activeTabStreams = $derived(
    activeTab ? streams.filter((s) => s.tab_id === activeTab.id) : streams
  );
  let hasFinishedDownloads = $derived(
    downloads.some((d) => d.status === 'completed' || d.status === 'cancelled' || d.status === 'error')
  );
  let activeDownloadCount = $derived(
    downloads.filter(
      (d) =>
        d.status === 'queued' ||
        d.status === 'starting' ||
        d.status === 'downloading' ||
        d.status === 'processing'
    ).length
  );

  $effect(() => {
    if (typeof document !== 'undefined') {
      document.documentElement.lang = locale;
    }
  });

  let startQuery = $state('');

  $effect(() => {
    if (!urlFocused && activeTab) {
      urlInput = activeTab.url === 'serna://newtab' ? '' : activeTab.url;
    }
  });

  const unlisteners: UnlistenFn[] = [];
  let statusTimer: ReturnType<typeof setInterval> | null = null;
  let searchDebounceTimer: ReturnType<typeof setTimeout> | null = null;
  let wipeConfirmTimer: ReturnType<typeof setTimeout> | null = null;
  let deleteConfirmTimer: ReturnType<typeof setTimeout> | null = null;
  let copyResetTimer: ReturnType<typeof setTimeout> | null = null;
  let historySearchSeq = 0;

  function announce(msg: string) {
    liveAnnouncement = msg;
  }

  async function minimizeWindow() {
    if (!inTauri) return;
    await getCurrentWindow().minimize().catch(() => {});
  }

  async function toggleMaximizeWindow() {
    if (!inTauri) return;
    try {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      isMaximized = await win.isMaximized();
    } catch {
      // ignore
    }
  }

  async function closeWindow() {
    if (!inTauri) return;
    await getCurrentWindow().close().catch(() => {});
  }

  function handleWindowResize() {
    if (!inTauri) return;
    void getCurrentWindow()
      .isMaximized()
      .then((m) => (isMaximized = m))
      .catch(() => {});
  }

  function toggleLocale() {
    locale = locale === 'tr' ? 'en' : 'tr';
    persistLocale(locale);
  }

  function formatFriendlyError(err: unknown): string {
    if (!inTauri) return t.previewModeNotice;
    const raw = err instanceof Error ? err.message : String(err ?? '');
    if (!raw || raw.includes('__TAURI_INTERNALS__') || raw.includes('undefined')) {
      return t.actionFailedGeneric;
    }
    return raw.length > 140 ? `${raw.slice(0, 140)}…` : raw;
  }

  async function copyText(key: string, value: string) {
    if (!value || typeof navigator === 'undefined' || !navigator.clipboard) return;
    try {
      await navigator.clipboard.writeText(value);
      copiedKey = key;
      announce(t.copied);
      if (copyResetTimer) clearTimeout(copyResetTimer);
      copyResetTimer = setTimeout(() => {
        copiedKey = null;
      }, 2000);
    } catch {
      // Clipboard may be unavailable in restricted contexts
    }
  }

  function syncAdblockToRust(enabled: boolean) {
    if (!inTauri || lastSyncedAdblock === enabled) return;
    lastSyncedAdblock = enabled;
    void invoke('sync_adblock_state', { enabled }).catch(() => {});
  }

  function controlHeaders(): Record<string, string> {
    return controlToken ? { 'X-Serna-Token': controlToken } : {};
  }

  async function fetchDaemonStatus(manual = false) {
    if (!controlToken) {
      daemonConnected = false;
      return;
    }
    if (manual) daemonChecking = true;
    try {
      const res = await fetch(`${CONTROL_API}/status`, {
        headers: controlHeaders()
      });
      if (!res.ok) throw new Error('status not ok');
      const data: DaemonStatus = await res.json();
      const wasOffline = !daemonConnected;
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
      syncAdblockToRust(data.adblock_enabled);
      blockedDomainsCount = data.blocked_domains_count ?? 0;
      allowedDomains = data.allowed_domains ?? [];
      if (data.doh_provider) dohProvider = data.doh_provider;
      daemonConnected = true;
      daemonMessage = '';
      if (wasOffline && manual) announce(t.proxyOnline);
    } catch {
      const wasOnline = daemonConnected;
      daemonConnected = false;
      if (wasOnline || manual) announce(t.proxyOffline);
    } finally {
      if (manual) daemonChecking = false;
    }
  }

  async function restartDaemon() {
    if (daemonChecking) return;
    daemonChecking = true;
    try {
      await safeInvoke('restart_daemon').catch(() => {});
      await new Promise((resolve) => setTimeout(resolve, 1200));
      await fetchDaemonStatus(true);
    } finally {
      daemonChecking = false;
    }
  }

  async function handleDpiSwitchChange(nextChecked: boolean) {
    if (togglingDpi || !daemonConnected || !controlToken || nextChecked === dpiEnabled) return;
    togglingDpi = true;
    daemonMessage = '';
    try {
      const res = await fetch(`${CONTROL_API}/toggle-dpi`, {
        method: 'POST',
        headers: controlHeaders()
      });
      if (!res.ok) throw new Error('toggle failed');
      const data: DaemonStatus = await res.json();
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
      daemonConnected = true;
      announce(`${t.dpiLabel}: ${dpiEnabled ? t.stateOn : t.stateOff}`);
    } catch {
      daemonConnected = false;
      daemonMessage = t.daemonToggleError;
      announce(t.daemonToggleError);
    } finally {
      togglingDpi = false;
    }
  }

  async function handleAdblockSwitchChange(nextChecked: boolean) {
    if (togglingAdblock || !daemonConnected || !controlToken || nextChecked === adblockEnabled) return;
    togglingAdblock = true;
    daemonMessage = '';
    try {
      const res = await fetch(`${CONTROL_API}/toggle-adblock`, {
        method: 'POST',
        headers: controlHeaders()
      });
      if (!res.ok) throw new Error('toggle failed');
      const data: DaemonStatus = await res.json();
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
      syncAdblockToRust(data.adblock_enabled);
      daemonConnected = true;
      announce(`${t.adblockLabel}: ${adblockEnabled ? t.stateOn : t.stateOff}`);
    } catch {
      daemonConnected = false;
      daemonMessage = t.daemonToggleError;
      announce(t.daemonToggleError);
    } finally {
      togglingAdblock = false;
    }
  }

  async function allowActiveAdblockDomain() {
    if (!activeTab?.url || !controlToken) return;
    try {
      const res = await fetch(`${CONTROL_API}/adblock/allow`, {
        method: 'POST',
        headers: { ...controlHeaders(), 'Content-Type': 'application/json' },
        body: JSON.stringify({ domain: activeTab.url })
      });
      if (res.ok) {
        const data: DaemonStatus = await res.json();
        allowedDomains = data.allowed_domains ?? [];
      }
    } catch {
      // ignore transient error
    }
  }

  async function removeAllowedAdblockDomain(domain: string) {
    if (!controlToken) return;
    try {
      const res = await fetch(`${CONTROL_API}/adblock/unallow`, {
        method: 'POST',
        headers: { ...controlHeaders(), 'Content-Type': 'application/json' },
        body: JSON.stringify({ domain })
      });
      if (res.ok) {
        const data: DaemonStatus = await res.json();
        allowedDomains = data.allowed_domains ?? [];
      }
    } catch {
      // ignore transient error
    }
  }

  async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
    if (!inTauri) return null;
    return await invoke<T>(cmd, args);
  }

  async function toggleActiveBookmark() {
    if (!inTauri || !activeTab?.url) return;
    try {
      bookmarks = await invoke<Bookmark[]>('toggle_bookmark', {
        url: activeTab.url,
        title: activeTab.title || activeTab.url
      });
    } catch (err) {
      tabError = formatFriendlyError(err);
    }
  }

  async function removeBookmark(url: string) {
    if (!inTauri) return;
    try {
      bookmarks = await invoke<Bookmark[]>('remove_bookmark', { url });
    } catch {
      // ignore
    }
  }

  async function createTab(url?: string) {
    if (!inTauri) return;
    try {
      tabError = '';
      await invoke('create_tab', { url: url ?? null });
    } catch (err) {
      tabError = formatFriendlyError(err);
      announce(tabError);
    }
  }

  async function switchTab(tabId: string) {
    if (!inTauri) return;
    try {
      await invoke('switch_tab', { tabId });
    } catch {
      // Tab may already be closed
    }
  }

  async function closeTab(e: MouseEvent, tabId: string) {
    e.stopPropagation();
    if (!inTauri) return;
    try {
      await invoke('close_tab', { tabId });
    } catch {
      // Ignore if already closed
    }
  }

  function handleTabKeydown(e: KeyboardEvent, index: number) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      void switchTab(tabs[index].id);
      return;
    }
    if (tabs.length < 2) return;
    let nextIndex = -1;
    if (e.key === 'ArrowRight') nextIndex = (index + 1) % tabs.length;
    else if (e.key === 'ArrowLeft') nextIndex = (index - 1 + tabs.length) % tabs.length;
    else if (e.key === 'Home') nextIndex = 0;
    else if (e.key === 'End') nextIndex = tabs.length - 1;

    if (nextIndex >= 0) {
      e.preventDefault();
      void switchTab(tabs[nextIndex].id);
      const tabEls = document.querySelectorAll<HTMLElement>('[data-browser-tab]');
      tabEls[nextIndex]?.focus();
    }
  }

  async function handleStartSearch(e: SubmitEvent) {
    e.preventDefault();
    const target = startQuery.trim();
    if (!target || !inTauri) return;
    startQuery = '';
    try {
      await invoke('navigate_tab', { url: target, tabId: activeTab?.id ?? null });
    } catch (err) {
      tabError = formatFriendlyError(err);
    }
  }

  async function openStartUrl(url: string) {
    if (!inTauri) return;
    try {
      await invoke('navigate_tab', { url, tabId: activeTab?.id ?? null });
    } catch (err) {
      tabError = formatFriendlyError(err);
    }
  }

  async function handleNavigate(e: SubmitEvent) {
    e.preventDefault();
    const target = urlInput.trim();
    if (!target || !inTauri) return;
    urlFocused = false;
    try {
      await invoke('navigate_tab', { url: target, tabId: activeTab?.id ?? null });
    } catch (err) {
      daemonMessage = formatFriendlyError(err);
    }
  }

  async function goBack() {
    if (!activeTab) return;
    await safeInvoke('go_back').catch(() => {});
  }

  async function goForward() {
    if (!activeTab) return;
    await safeInvoke('go_forward').catch(() => {});
  }

  async function reloadTab() {
    if (!activeTab) return;
    await safeInvoke('reload_tab').catch(() => {});
  }

  async function selectSearchEngine(engine: SearchEngineId) {
    searchEngine = engine;
    if (!inTauri) return;
    try {
      const saved = await invoke<string>('set_search_engine', { engine });
      if (SEARCH_ENGINES.some((e) => e.id === saved)) {
        searchEngine = saved as SearchEngineId;
      }
    } catch {
      // ignore
    }
  }

  async function checkForUpdate(silent = false) {
    if (!inTauri || updateChecking) return;
    updateChecking = true;
    if (!silent) updateError = '';
    try {
      updateInfo = await invoke<UpdateInfo>('check_for_update');
      updateError = '';
    } catch (err) {
      if (!silent) {
        updateError = formatFriendlyError(err);
      }
    } finally {
      updateChecking = false;
    }
  }

  async function installUpdate() {
    if (!inTauri || !updateInfo?.download_url || !updateInfo?.asset_name || updateState !== 'idle') {
      return;
    }
    updateError = '';
    updateState = 'downloading';
    try {
      await invoke('install_update', {
        downloadUrl: updateInfo.download_url,
        assetName: updateInfo.asset_name
      });
    } catch (err) {
      updateError = formatFriendlyError(err);
      updateState = 'idle';
    }
  }

  async function selectWallpaperMode(mode: WallpaperMode) {
    wallpaperError = '';
    wallpaperMessage = '';
    wallpaper = { ...wallpaper, mode };
    if (!inTauri) return;
    try {
      wallpaper = await invoke<WallpaperConfig>('set_wallpaper_mode', { mode });
    } catch (err) {
      wallpaperError = formatFriendlyError(err);
    }
  }

  function convertImageFileToWebp(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const objectUrl = URL.createObjectURL(file);
      const img = new window.Image();
      img.onload = () => {
        try {
          const maxW = 2560;
          const maxH = 1440;
          let targetW = img.naturalWidth || img.width;
          let targetH = img.naturalHeight || img.height;
          if (targetW > maxW || targetH > maxH) {
            const ratio = Math.min(maxW / targetW, maxH / targetH);
            targetW = Math.max(1, Math.round(targetW * ratio));
            targetH = Math.max(1, Math.round(targetH * ratio));
          }
          const canvas = document.createElement('canvas');
          canvas.width = targetW;
          canvas.height = targetH;
          const ctx = canvas.getContext('2d');
          if (!ctx) {
            reject(new Error('Canvas context unavailable'));
            return;
          }
          ctx.imageSmoothingEnabled = true;
          ctx.imageSmoothingQuality = 'high';
          ctx.drawImage(img, 0, 0, targetW, targetH);
          let dataUrl = canvas.toDataURL('image/webp', 0.82);
          if (dataUrl.length > 4_500_000) {
            dataUrl = canvas.toDataURL('image/webp', 0.68);
          }
          if (!dataUrl.startsWith('data:image/webp;base64,')) {
            reject(new Error('WebP encoding is not supported in this environment'));
            return;
          }
          resolve(dataUrl);
        } catch (err) {
          reject(err);
        } finally {
          URL.revokeObjectURL(objectUrl);
        }
      };
      img.onerror = () => {
        URL.revokeObjectURL(objectUrl);
        reject(new Error('Failed to decode selected image'));
      };
      img.src = objectUrl;
    });
  }

  async function uploadWallpaperFile(file: File) {
    if (wallpaperBusy) return;
    wallpaperBusy = true;
    wallpaperError = '';
    wallpaperMessage = '';
    try {
      const dataUrl = await convertImageFileToWebp(file);
      const approxKb = Math.round(((dataUrl.length - 'data:image/webp;base64,'.length) * 3) / 4 / 1024);
      if (inTauri) {
        wallpaper = await invoke<WallpaperConfig>('save_custom_wallpaper', { dataUrl });
      } else {
        wallpaper = { mode: 'custom', custom_data_url: dataUrl };
      }
      wallpaperMessage =
        locale === 'tr' ? `WebP olarak kaydedildi (${approxKb} KB)` : `Saved as WebP (${approxKb} KB)`;
    } catch (err) {
      wallpaperError = formatFriendlyError(err);
    } finally {
      wallpaperBusy = false;
    }
  }

  async function openLocalPdf() {
    if (!inTauri) return;
    try {
      await invoke('pick_local_pdf');
    } catch (err) {
      tabError = formatFriendlyError(err);
    }
  }

  async function clearBrowsingData() {
    if (!inTauri || clearingData) return;
    clearingData = true;
    clearDataError = '';
    clearDataMessage = '';
    try {
      await invoke('clear_browsing_data');
      persistLocale(locale);
      clearDataMessage = t.clearDataDone;
      announce(t.clearDataDone);
    } catch (err) {
      clearDataError = formatFriendlyError(err);
    } finally {
      clearingData = false;
    }
  }

  async function toggleSidebar(targetPanel?: 'media' | 'history' | 'settings') {
    if (targetPanel) {
      if (sidebarOpen && sidebarPanel === targetPanel) {
        sidebarOpen = false;
      } else {
        sidebarPanel = targetPanel;
        sidebarOpen = true;
        if (targetPanel === 'history') {
          void refreshHistoryStatus().then(() => {
            if (historyStatus.enabled && !historyStatus.locked) {
              void runHistorySearch();
            }
          });
        }
      }
    } else {
      sidebarOpen = !sidebarOpen;
    }

    if (!sidebarOpen) {
      confirmWipeHistory = false;
      confirmDeleteId = null;
    }

    if (inTauri) {
      try {
        await invoke('resize_active_webview', { sidebarOpen });
      } catch {
        // Ignore resize error when no active webview exists
      }
    }
  }

  async function refreshHistoryStatus() {
    if (!inTauri) {
      historyError = '';
      return;
    }
    try {
      historyStatus = await invoke<HistoryStatus>('history_status');
      historyError = '';
    } catch (err) {
      historyError = formatFriendlyError(err);
    }
  }

  async function setHistoryEnabled(enabled: boolean) {
    if (historyBusy || !inTauri || enabled === historyStatus.enabled) return;
    historyBusy = true;
    try {
      historyStatus = await invoke<HistoryStatus>('history_set_enabled', { enabled });
      historyError = '';
      confirmWipeHistory = false;
      if (historyStatus.enabled && !historyStatus.locked) {
        await runHistorySearch();
      } else {
        historyHits = [];
      }
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  async function setHistoryMcpAccess(allowed: boolean) {
    if (historyBusy || !inTauri || !historyStatus.enabled || allowed === historyStatus.mcp_access_enabled) {
      return;
    }
    historyBusy = true;
    try {
      historyStatus = await invoke<HistoryStatus>('history_set_mcp_access', { allowed });
      historyError = '';
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  async function toggleHistoryLock() {
    if (historyBusy || !inTauri) return;
    historyBusy = true;
    confirmWipeHistory = false;
    try {
      if (historyStatus.locked) {
        historyStatus = await invoke<HistoryStatus>('history_unlock');
        await runHistorySearch();
      } else {
        historyStatus = await invoke<HistoryStatus>('history_lock');
        historyHits = [];
      }
      historyError = '';
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  function scheduleHistorySearch() {
    if (searchDebounceTimer) clearTimeout(searchDebounceTimer);
    searchDebounceTimer = setTimeout(() => {
      void runHistorySearch();
    }, 180);
  }

  async function runHistorySearch() {
    if (!inTauri || !historyStatus.enabled || historyStatus.locked) {
      historyHits = [];
      return;
    }
    const seq = ++historySearchSeq;
    historySearching = true;
    try {
      const hits = await invoke<HistorySearchHit[]>('history_search', {
        query: historyQuery,
        limit: 30
      });
      if (seq === historySearchSeq) {
        historyHits = hits;
        historyError = '';
      }
    } catch (err) {
      if (seq === historySearchSeq) {
        historyError = formatFriendlyError(err);
        historyHits = [];
      }
    } finally {
      if (seq === historySearchSeq) {
        historySearching = false;
      }
    }
  }

  function clearHistoryQuery() {
    historyQuery = '';
    void runHistorySearch();
  }

  async function excludeActiveDomain() {
    if (historyBusy || !inTauri || !activeTab?.url) return;
    historyBusy = true;
    try {
      historyStatus = await invoke<HistoryStatus>('history_exclude_domain', {
        domain: activeTab.url
      });
      await runHistorySearch();
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  async function removeExcludedDomain(domain: string) {
    if (historyBusy || !inTauri) return;
    historyBusy = true;
    try {
      historyStatus = await invoke<HistoryStatus>('history_remove_excluded_domain', { domain });
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  function requestWipeAllHistory() {
    confirmWipeHistory = true;
    if (wipeConfirmTimer) clearTimeout(wipeConfirmTimer);
    wipeConfirmTimer = setTimeout(() => {
      confirmWipeHistory = false;
    }, 5000);
  }

  function cancelWipeAllHistory() {
    confirmWipeHistory = false;
    if (wipeConfirmTimer) clearTimeout(wipeConfirmTimer);
  }

  async function confirmClearAllHistory() {
    if (historyBusy || !inTauri) return;
    historyBusy = true;
    cancelWipeAllHistory();
    try {
      historyStatus = await invoke<HistoryStatus>('history_clear_all');
      historyHits = [];
      historyError = '';
    } catch (err) {
      historyError = formatFriendlyError(err);
    } finally {
      historyBusy = false;
    }
  }

  function formatVisitedAt(unixSec: number): string {
    try {
      return new Date(unixSec * 1000).toLocaleString(locale === 'tr' ? 'tr-TR' : 'en-US');
    } catch {
      return '';
    }
  }

  async function startDownload(
    url: string,
    format: 'mp4' | 'mp3',
    referer = '',
    cookie = '',
    title = ''
  ) {
    if (!url || !inTauri) return;
    mediaError = '';
    sidebarPanel = 'media';
    mediaSubTab = 'downloads';
    if (!sidebarOpen) {
      await toggleSidebar('media');
    }
    try {
      await invoke('download_media', {
        url,
        format,
        quality: format === 'mp3' ? '320k' : selectedQuality,
        referer: referer || activeTab?.url || null,
        cookie: cookie || null,
        title: title || activeTab?.title || null
      });
    } catch (err) {
      mediaError = formatFriendlyError(err);
      downloads = [
        {
          id: `err-${Date.now()}`,
          url,
          title: title || url,
          format,
          quality: selectedQuality,
          progress: 0,
          status: 'error',
          message: formatFriendlyError(err),
          output_dir: '',
          file_path: null
        },
        ...downloads
      ];
    }
  }

  function toggleStreamSelection(url: string) {
    if (selectedStreamUrls.includes(url)) {
      selectedStreamUrls = selectedStreamUrls.filter((u) => u !== url);
    } else {
      selectedStreamUrls = [...selectedStreamUrls, url];
    }
  }

  async function queueStreams(format: 'mp4' | 'mp3') {
    if (!inTauri) return;
    const targets =
      selectedStreamUrls.length > 0
        ? streams.filter((s) => selectedStreamUrls.includes(s.url))
        : activeTabStreams;
    if (targets.length === 0) return;

    mediaError = '';
    const jobs = targets.map((s) => ({
      url: s.url,
      format,
      quality: format === 'mp3' ? '320k' : selectedQuality,
      referer: s.referer || activeTab?.url || null,
      cookie: s.cookie || null,
      title: s.page_title || shortUrl(s.url)
    }));

    try {
      await invoke('enqueue_downloads', { jobs });
      selectedStreamUrls = [];
      mediaSubTab = 'downloads';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function pauseDownload(id: string) {
    if (!inTauri) return;
    try {
      await invoke('pause_download', { id });
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function resumeDownload(id: string) {
    if (!inTauri) return;
    try {
      await invoke('resume_download', { id });
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function cancelDownload(id: string) {
    if (!inTauri) return;
    try {
      await invoke('cancel_download', { id });
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function pickDownloadFolder() {
    if (!inTauri) return;
    try {
      const chosen = await invoke<string | null>('pick_download_folder');
      if (chosen) downloadFolder = chosen;
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function openDownloadFolder(filePath?: string | null) {
    if (!inTauri) return;
    try {
      await invoke('open_download_folder', { filePath: filePath ?? null });
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  function requestDeleteDownload(id: string) {
    confirmDeleteId = id;
    if (deleteConfirmTimer) clearTimeout(deleteConfirmTimer);
    deleteConfirmTimer = setTimeout(() => {
      confirmDeleteId = null;
    }, 5000);
  }

  function cancelDeleteDownload() {
    confirmDeleteId = null;
    if (deleteConfirmTimer) clearTimeout(deleteConfirmTimer);
  }

  async function deleteDownloadedFile(id: string) {
    cancelDeleteDownload();
    if (!inTauri) {
      downloads = downloads.filter((d) => d.id !== id);
      return;
    }
    try {
      downloads = await invoke<DownloadProgress[]>('delete_downloaded_file', { id });
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function clearFinishedDownloads() {
    if (!inTauri) {
      downloads = downloads.filter(
        (d) => d.status !== 'completed' && d.status !== 'cancelled' && d.status !== 'error'
      );
      return;
    }
    try {
      downloads = await invoke<DownloadProgress[]>('clear_finished_downloads');
      mediaError = '';
    } catch (err) {
      mediaError = formatFriendlyError(err);
    }
  }

  async function clearStreams() {
    selectedStreamUrls = [];
    if (!inTauri) {
      streams = [];
      return;
    }
    await invoke('clear_streams').catch(() => {});
  }

  function streamKindLabel(kind: string, url: string): string {
    const k = (kind || '').toLowerCase();
    const u = (url || '').toLowerCase();
    if (k.includes('m3u8') || k.includes('hls') || u.includes('.m3u8')) return 'HLS';
    if (k.includes('mpd') || k.includes('dash') || u.includes('.mpd')) return 'DASH';
    if (k.includes('mp4') || u.includes('.mp4')) return 'MP4';
    if (k.includes('webm') || u.includes('.webm')) return 'WEBM';
    return (kind || 'MEDIA').toUpperCase();
  }

  function downloadStatusBadge(dl: DownloadProgress): string {
    if (dl.status === 'queued') return t.statusQueued;
    if (dl.status === 'paused') return t.statusPaused;
    if (dl.status === 'cancelled') return t.statusCancelled;
    if (dl.status === 'error') return t.statusError;
    if (dl.status === 'completed') return t.statusDone;
    return `${Math.round(dl.progress)}%`;
  }

  function downloadBadgeVariant(
    status: DownloadProgress['status']
  ): 'emerald' | 'destructive' | 'amber' | 'electric' {
    if (status === 'completed') return 'emerald';
    if (status === 'error' || status === 'cancelled') return 'destructive';
    if (status === 'paused' || status === 'queued') return 'amber';
    return 'electric';
  }

  function downloadProgressClass(status: DownloadProgress['status']): string {
    if (status === 'completed') return 'bg-emerald-400';
    if (status === 'error' || status === 'cancelled') return 'bg-rose-400';
    if (status === 'paused') return 'bg-amber-400';
    return 'bg-blue-400';
  }

  function shortFolderLabel(folder: string): string {
    const raw = folder || 'Downloads\\SernaBrowser';
    const parts = raw.split(/[\\/]/).filter(Boolean);
    if (parts.length <= 2) return raw;
    return `…\\${parts.slice(-2).join('\\')}`;
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    const key = e.key.toLowerCase();

    if (e.key === 'Escape') {
      if (confirmWipeHistory) {
        cancelWipeAllHistory();
        return;
      }
      if (confirmDeleteId) {
        cancelDeleteDownload();
        return;
      }
      if (sidebarOpen) {
        e.preventDefault();
        void toggleSidebar();
      }
      return;
    }

    if ((e.ctrlKey && !e.altKey && !e.shiftKey && key === 'l') || (e.altKey && !e.ctrlKey && key === 'd')) {
      e.preventDefault();
      urlInputEl?.focus();
      urlInputEl?.select();
      return;
    }

    if (e.altKey && !e.ctrlKey && e.key === 'ArrowLeft') {
      e.preventDefault();
      void goBack();
      return;
    }

    if (e.altKey && !e.ctrlKey && e.key === 'ArrowRight') {
      e.preventDefault();
      void goForward();
      return;
    }

    if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 't') {
      e.preventDefault();
      void createTab();
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'w') {
      e.preventDefault();
      if (activeTab && inTauri) {
        void invoke('close_tab', { tabId: activeTab.id }).catch(() => {});
      }
    } else if (e.ctrlKey && key === 'tab') {
      e.preventDefault();
      if (tabs.length > 1 && activeTab) {
        const idx = tabs.findIndex((item) => item.id === activeTab.id);
        const delta = e.shiftKey ? -1 : 1;
        const next = tabs[(idx + delta + tabs.length) % tabs.length];
        if (next) void switchTab(next.id);
      } else if (inTauri) {
        void invoke('handle_webview_shortcut', {
          action: e.shiftKey ? 'prev-tab' : 'next-tab'
        }).catch(() => {});
      }
    } else if (e.key === 'F5' || (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'r')) {
      e.preventDefault();
      void reloadTab();
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'h') {
      e.preventDefault();
      void toggleSidebar('history');
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'j') {
      e.preventDefault();
      void toggleSidebar('media');
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'o') {
      e.preventDefault();
      void openLocalPdf();
    }
  }

  function shortUrl(raw: string): string {
    try {
      const u = new URL(raw);
      const path = u.pathname.length > 28 ? u.pathname.slice(0, 28) + '…' : u.pathname;
      return `${u.hostname}${path}`;
    } catch {
      return raw.slice(0, 48);
    }
  }

  onMount(async () => {
    locale = detectInitialLocale();
    inTauri = isTauriRuntime();
    window.addEventListener('keydown', handleWindowKeydown);
    window.addEventListener('resize', handleWindowResize);

    if (inTauri) {
      void getCurrentWindow()
        .isMaximized()
        .then((m) => (isMaximized = m))
        .catch(() => {});
      unlisteners.push(
        await listen<TabInfo[]>('tabs-updated', (event) => {
          tabs = event.payload;
        })
      );

      unlisteners.push(
        await listen<DetectedStream[]>('streams-updated', (event) => {
          streams = event.payload;
        })
      );

      unlisteners.push(
        await listen<DownloadProgress>('download-progress', (event) => {
          const item = event.payload;
          const idx = downloads.findIndex((d) => d.id === item.id);
          if (idx >= 0) {
            downloads[idx] = item;
            downloads = [...downloads];
          } else {
            downloads = [item, ...downloads];
          }
        })
      );

      unlisteners.push(
        await listen<DownloadProgress[]>('downloads-updated', (event) => {
          downloads = event.payload;
        })
      );

      unlisteners.push(
        await listen<string>('browser-download-started', () => {
          mediaSubTab = 'downloads';
          if (!sidebarOpen || sidebarPanel !== 'media') {
            void toggleSidebar('media');
          }
        })
      );

      unlisteners.push(
        await listen('shortcut-toggle-history', () => {
          void toggleSidebar('history');
        })
      );

      unlisteners.push(
        await listen<boolean>('fullscreen-changed', (event) => {
          isFullscreen = !!event.payload;
        })
      );

      unlisteners.push(
        await listen<string>('update-status', (event) => {
          if (event.payload === 'downloading' || event.payload === 'launching') {
            updateState = event.payload;
          }
        })
      );

      try {
        controlToken = await invoke<string>('get_control_token');
        mcpToken = await invoke<string>('get_mcp_token');
        tabs = await invoke<TabInfo[]>('list_tabs');
        streams = await invoke<DetectedStream[]>('list_streams');
        downloads = await invoke<DownloadProgress[]>('list_downloads');
        downloadFolder = await invoke<string>('get_download_folder');
        historyStatus = await invoke<HistoryStatus>('history_status');
        bookmarks = await invoke<Bookmark[]>('list_bookmarks');
        const savedEngine = await invoke<string>('get_search_engine');
        if (SEARCH_ENGINES.some((e) => e.id === savedEngine)) {
          searchEngine = savedEngine as SearchEngineId;
        }
        wallpaper = await invoke<WallpaperConfig>('get_wallpaper_config');
      } catch {
        // Initial sync failure handled gracefully on demand
      }

      // Silent background update check on startup
      void checkForUpdate(true);
    }

    await fetchDaemonStatus();
    statusTimer = setInterval(() => void fetchDaemonStatus(), 3000);
  });

  onDestroy(() => {
    if (typeof window !== 'undefined') {
      window.removeEventListener('keydown', handleWindowKeydown);
      window.removeEventListener('resize', handleWindowResize);
    }
    if (statusTimer) clearInterval(statusTimer);
    if (searchDebounceTimer) clearTimeout(searchDebounceTimer);
    if (wipeConfirmTimer) clearTimeout(wipeConfirmTimer);
    if (deleteConfirmTimer) clearTimeout(deleteConfirmTimer);
    if (copyResetTimer) clearTimeout(copyResetTimer);
    for (const unlisten of unlisteners) {
      unlisten();
    }
  });
</script>

<!-- Screen-reader live region for shield/daemon/copy announcements -->
<div class="sr-only" aria-live="polite" aria-atomic="true">{liveAnnouncement}</div>

<!-- Main Shell: Strict 76px Frameless Aura Top Chrome + Collapsible 360px Right Sidebar -->
<div
  class="relative w-screen h-screen text-zinc-100 overflow-hidden {isStartPage
    ? wallpaper.mode === 'none'
      ? 'serna-start-solid'
      : wallpaper.mode === 'custom' && wallpaper.custom_data_url
        ? ''
        : 'serna-start-glow'
    : 'bg-[#0b0d12]'}"
  style={customWallpaperStyle}
>
  {#if !isFullscreen}
    <TopChrome
      {t}
      {locale}
      {tabs}
      {activeTab}
      {isStartPage}
      {isMaximized}
      bind:urlInput
      bind:urlFocused
      bind:urlInputEl
      {daemonConnected}
      {daemonChecking}
      {dpiEnabled}
      {adblockEnabled}
      {togglingDpi}
      {togglingAdblock}
      {sidebarOpen}
      {sidebarPanel}
      {historyStatus}
      streamsCount={streams.length}
      {activeDownloadCount}
      updateAvailable={!!updateInfo?.update_available}
      {searchPlaceholder}
      isBookmarked={isActiveTabBookmarked}
      {tabError}
      onClearTabError={() => (tabError = '')}
      onToggleBookmark={toggleActiveBookmark}
      onSwitchTab={switchTab}
      onTabKeydown={handleTabKeydown}
      onCloseTab={closeTab}
      onCreateTab={() => createTab()}
      onToggleLocale={toggleLocale}
      onGoBack={goBack}
      onGoForward={goForward}
      onReloadTab={reloadTab}
      onNavigate={handleNavigate}
      onRetryDaemon={() => fetchDaemonStatus(true)}
      onDpiSwitchChange={handleDpiSwitchChange}
      onAdblockSwitchChange={handleAdblockSwitchChange}
      onToggleSidebar={(panel) => toggleSidebar(panel)}
      onMinimize={minimizeWindow}
      onToggleMaximize={toggleMaximizeWindow}
      onCloseWindow={closeWindow}
    />
  {/if}

  <!-- Main Content Area (WebView2 native HWND renders on the left; Sidebar occupies exact 360px right) -->
  <main class="relative w-full {isFullscreen ? 'h-screen' : 'h-[calc(100vh-76px)]'} bg-transparent">
    {#if tabError}
      <div
        role="alert"
        class="px-3 py-1.5 bg-rose-500/20 border-b border-rose-400/50 flex items-center justify-between gap-2 text-xs text-rose-100"
        style="margin-right: {sidebarOpen ? '360px' : '0px'};"
      >
        <span class="truncate">{tabError}</span>
        <Button
          variant="ghost"
          size="icon-sm"
          onclick={() => (tabError = '')}
          aria-label={t.closeSidebar}
          class="size-6 text-rose-200 hover:bg-rose-500/30 shrink-0"
        >
          <X class="size-3.5" aria-hidden="true" />
        </Button>
      </div>
    {/if}
    <!-- Serna Start / New Tab Screen (visible whenever active tab is serna://newtab or no WebView covers viewport) -->
    <div
      class="relative h-full flex items-center justify-center p-6"
      style="margin-right: {sidebarOpen ? '360px' : '0px'};"
    >
      <div class="serna-enter max-w-xl w-full text-center space-y-5 -mt-24 sm:-mt-28">
        <div class="space-y-2.5">
          <div class="relative inline-flex items-center justify-center">
            <img
              src="/serna-icon.png"
              alt=""
              width="52"
              height="52"
              class="w-[52px] h-[52px] rounded-2xl shadow-[0_12px_32px_-8px_rgba(56,189,248,0.45)] ring-1 ring-white/15"
            />
          </div>
          <h1 class="text-2xl font-semibold tracking-[-0.02em] text-white drop-shadow-[0_2px_12px_rgba(0,0,0,0.6)]">
            {t.emptyHeadline}
          </h1>
        </div>

        <form onsubmit={handleStartSearch} class="w-full max-w-lg mx-auto">
          <div class="serna-search-beam shadow-[0_16px_40px_-12px_rgba(0,0,0,0.55)]">
            <div class="relative flex items-center gap-2 p-1.5 rounded-[15px] bg-zinc-950/70 backdrop-blur-md">
              <input
                type="text"
                bind:value={startQuery}
                placeholder={searchPlaceholder}
                aria-label={t.addressBarLabel}
                class="flex-1 h-9 px-3.5 bg-transparent text-sm text-zinc-100 placeholder:text-zinc-300/80 focus:outline-none"
              />
              <Button
                type="submit"
                disabled={!inTauri || !startQuery.trim()}
                class="h-9 px-4 rounded-xl bg-[#1da9f5] hover:bg-[#38bdf8] text-white font-semibold disabled:opacity-95 shadow-[0_4px_16px_-2px_rgba(29,169,245,0.45)] transition-colors shrink-0"
              >
                {t.search}
              </Button>
            </div>
          </div>
        </form>

        {#if bookmarks.length > 0}
          <div class="max-w-lg mx-auto flex flex-wrap items-center justify-center gap-2">
            {#each bookmarks.slice(0, 8) as bm (bm.url)}
              <button
                type="button"
                onclick={() => openStartUrl(bm.url)}
                title={bm.url}
                class="inline-flex items-center gap-1.5 px-3 h-8 rounded-xl bg-zinc-950/45 hover:bg-zinc-950/65 backdrop-blur-md border border-white/15 hover:border-white/25 text-xs text-zinc-100 hover:text-white max-w-[175px] truncate transition-all duration-150 hover:-translate-y-0.5 cursor-pointer"
              >
                <span class="text-amber-400 text-[11px] shrink-0" aria-hidden="true">★</span>
                <span class="truncate">{bm.title}</span>
              </button>
            {/each}
          </div>
        {/if}

        {#if !inTauri}
          <div class="flex items-center justify-center text-xs text-zinc-200">
            <span>{t.previewModeNotice}</span>
          </div>
        {/if}
      </div>

      {#if daemonConnected}
        <span class="absolute bottom-4 left-4 inline-flex items-center gap-1.5 px-2.5 h-7 rounded-full bg-zinc-950/35 backdrop-blur-md border border-white/10 text-[11px] text-zinc-200/90 select-none">
          <span class="size-1.5 rounded-full bg-emerald-400" aria-hidden="true"></span>
          <span>{t.emptyShieldSummaryOn}</span>
        </span>
      {:else}
        <button
          type="button"
          onclick={() => void restartDaemon()}
          disabled={daemonChecking}
          class="absolute bottom-4 left-4 inline-flex items-center gap-2 px-3 h-8 rounded-full bg-rose-600/85 hover:bg-rose-500/95 backdrop-blur-md border border-rose-300/45 text-xs font-medium text-white shadow-[0_6px_20px_-4px_rgba(244,63,94,0.65)] transition-colors cursor-pointer disabled:opacity-75"
        >
          <span class="size-2 rounded-full bg-white animate-pulse" aria-hidden="true"></span>
          <span>{daemonChecking ? t.stateUpdating : t.emptyShieldSummaryOff}</span>
        </button>
      {/if}

      <span class="absolute bottom-4 right-4 inline-flex items-center gap-1 px-2.5 h-7 rounded-full bg-zinc-950/40 backdrop-blur-md border border-white/12 text-[11px] text-zinc-200/90 select-none">
        <kbd class="font-mono text-[10px] text-zinc-100">Ctrl+T</kbd>
        <span class="text-zinc-400">·</span>
        <kbd class="font-mono text-[10px] text-zinc-100">Ctrl+H</kbd>
        <span class="text-zinc-400">·</span>
        <kbd class="font-mono text-[10px] text-zinc-100">Ctrl+J</kbd>
      </span>
    </div>

    <!-- Collapsible 360px Right Sidebar -->
    {#if sidebarOpen && !isFullscreen}
      <aside
        id="serna-sidebar"
        aria-label={sidebarPanel === 'history'
          ? t.historyPanelTitle
          : sidebarPanel === 'settings'
            ? t.settingsPanelTitle
            : t.mediaPanelTitle}
        class="fixed top-[76px] right-0 bottom-0 w-[360px] bg-zinc-950/65 backdrop-blur-xl border-l border-white/10 flex flex-col overflow-hidden"
      >
        <!-- Contextual Sidebar Header -->
        <div
          class="px-3.5 py-2.5 border-b border-white/10 flex items-center justify-between bg-zinc-950/35 gap-2 select-none shrink-0"
        >
          <div class="flex items-center gap-2 min-w-0">
            <div class="size-7 rounded-md bg-zinc-800 border border-zinc-700 text-sky-300 flex items-center justify-center shrink-0">
              {#if sidebarPanel === 'history'}
                <History class="size-4" aria-hidden="true" />
              {:else if sidebarPanel === 'settings'}
                <Settings class="size-4" aria-hidden="true" />
              {:else}
                <Download class="size-4" aria-hidden="true" />
              {/if}
            </div>
            <div class="min-w-0">
              <h2 class="text-xs font-semibold text-zinc-100 truncate">
                {sidebarPanel === 'history'
                  ? t.historyPanelTitle
                  : sidebarPanel === 'settings'
                    ? t.settingsPanelTitle
                    : t.mediaPanelTitle}
              </h2>
              <p class="text-[11px] text-zinc-400 truncate">
                {sidebarPanel === 'history'
                  ? t.historyPanelSubtitle
                  : sidebarPanel === 'settings'
                    ? t.settingsPanelSubtitle
                    : t.mediaPanelSubtitle}
              </p>
            </div>
          </div>

          <Button
            variant="ghost"
            size="icon"
            onclick={() => toggleSidebar()}
            title={t.closeSidebar}
            aria-label={t.closeSidebar}
            class="size-7 text-zinc-300 hover:text-zinc-50 hover:bg-zinc-800 shrink-0"
          >
            <X class="size-4" aria-hidden="true" />
          </Button>
        </div>

        <!-- Inline Daemon Offline / Error Banner -->
        {#if !daemonConnected || daemonMessage}
          <div
            role="status"
            class="px-3.5 py-2 bg-rose-500/15 border-b border-rose-400/40 flex items-center justify-between gap-2 text-[11px] text-rose-200 shrink-0"
          >
            <div class="flex items-start gap-1.5 min-w-0">
              <CircleAlert class="size-3.5 text-rose-300 shrink-0 mt-0.5" aria-hidden="true" />
              <span class="leading-snug">{daemonMessage || t.daemonOfflineBanner}</span>
            </div>
            <Button
              variant="destructive"
              size="sm"
              onclick={() => fetchDaemonStatus(true)}
              disabled={daemonChecking}
              class="h-7 px-2 bg-rose-500/25 hover:bg-rose-500/40 text-rose-100 shrink-0"
            >
              {daemonChecking ? t.stateUpdating : t.retry}
            </Button>
          </div>
        {/if}

        {#if sidebarPanel === 'history'}
          <HistoryPanel
            {t}
            {inTauri}
            {activeTab}
            {bookmarks}
            {historyStatus}
            bind:historyQuery
            {historyHits}
            {historyError}
            {historySearching}
            {historyBusy}
            {confirmWipeHistory}
            onRemoveBookmark={removeBookmark}
            onSetHistoryEnabled={setHistoryEnabled}
            onSetHistoryMcpAccess={setHistoryMcpAccess}
            onToggleHistoryLock={toggleHistoryLock}
            onRequestWipeAll={requestWipeAllHistory}
            onConfirmWipeAll={confirmClearAllHistory}
            onCancelWipeAll={cancelWipeAllHistory}
            onRefreshStatus={refreshHistoryStatus}
            onScheduleSearch={scheduleHistorySearch}
            onRunSearch={() => void runHistorySearch()}
            onClearQuery={clearHistoryQuery}
            onExcludeActiveDomain={excludeActiveDomain}
            onRemoveExcludedDomain={removeExcludedDomain}
            onOpenUrl={(url) => void createTab(url)}
            {formatVisitedAt}
          />
        {:else if sidebarPanel === 'settings'}
          <SettingsPanel
            {t}
            {locale}
            {inTauri}
            {searchEngine}
            {wallpaper}
            {wallpaperBusy}
            {wallpaperMessage}
            {wallpaperError}
            {updateInfo}
            {updateChecking}
            {updateState}
            {updateError}
            {clearingData}
            {clearDataMessage}
            {clearDataError}
            onSelectSearchEngine={(eng) => void selectSearchEngine(eng)}
            onSelectWallpaperMode={(mode) => void selectWallpaperMode(mode)}
            onUploadWallpaperFile={(file) => void uploadWallpaperFile(file)}
            onClearBrowsingData={() => void clearBrowsingData()}
            onCheckUpdate={() => void checkForUpdate(false)}
            onInstallUpdate={() => void installUpdate()}
            onOpenUrl={(url) => void createTab(url)}
            onToggleLocale={toggleLocale}
          />
        {:else}
          <MediaPanel
            {t}
            {inTauri}
            {activeTab}
            bind:mediaSubTab
            {mediaError}
            bind:mediaSettingsOpen
            {streams}
            activeTabStreamsCount={activeTabStreams.length}
            {selectedStreamUrls}
            bind:selectedQuality
            {downloads}
            {downloadFolder}
            {activeDownloadCount}
            {hasFinishedDownloads}
            {confirmDeleteId}
            {copiedKey}
            onClearMediaError={() => (mediaError = '')}
            onStartDownload={startDownload}
            onClearStreams={clearStreams}
            onQueueStreams={queueStreams}
            onToggleStreamSelection={toggleStreamSelection}
            onOpenDownloadFolder={openDownloadFolder}
            onPickDownloadFolder={pickDownloadFolder}
            onCopyText={copyText}
            onClearFinishedDownloads={clearFinishedDownloads}
            onPauseDownload={pauseDownload}
            onResumeDownload={resumeDownload}
            onCancelDownload={cancelDownload}
            onRequestDeleteDownload={requestDeleteDownload}
            onCancelDeleteDownload={cancelDeleteDownload}
            onDeleteDownloadedFile={deleteDownloadedFile}
            {streamKindLabel}
            {shortUrl}
            {shortFolderLabel}
            {downloadStatusBadge}
            {downloadBadgeVariant}
            {downloadProgressClass}
          />
        {/if}

        <SidebarFooter
          {t}
          {daemonConnected}
          {blockedDomainsCount}
          {allowedDomains}
          activeTabUrl={activeTab?.url ?? null}
          {dohProvider}
          mcpEndpoint={MCP_ENDPOINT}
          {mcpToken}
          bind:techDetailsOpen
          {copiedKey}
          onCopyText={copyText}
          onAllowActiveSite={allowActiveAdblockDomain}
          onRemoveAllowedDomain={removeAllowedAdblockDomain}
        />
      </aside>
    {/if}
  </main>
</div>