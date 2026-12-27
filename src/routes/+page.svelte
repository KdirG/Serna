<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import {
    ArrowLeft,
    ArrowRight,
    RotateCw,
    Plus,
    X,
    Shield,
    ShieldOff,
    Ban,
    History,
    Lock,
    Unlock,
    Search,
    Download,
    FolderOpen,
    SlidersHorizontal,
    ChevronDown,
    ChevronRight,
    Pause,
    Play,
    Trash2,
    Copy,
    Check,
    CircleAlert,
    Globe,
    Moon
  } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { Badge } from '$lib/components/ui/badge';
  import { Input } from '$lib/components/ui/input';
  import { Switch } from '$lib/components/ui/switch';
  import { Progress } from '$lib/components/ui/progress';
  import { Tabs, TabsList, TabsTrigger, TabsContent } from '$lib/components/ui/tabs';
  import { ScrollArea } from '$lib/components/ui/scroll-area';
  import {
    dictionaries,
    detectInitialLocale,
    persistLocale,
    type Locale
  } from '$lib/i18n';

  interface TabInfo {
    id: string;
    title: string;
    url: string;
    favicon: string | null;
    active: boolean;
    sleeping: boolean;
  }

  interface DetectedStream {
    tab_id: string;
    url: string;
    kind: string;
    referer: string;
    cookie: string;
    page_title: string;
  }

  interface DownloadProgress {
    id: string;
    url: string;
    title: string;
    format: string;
    quality: string;
    progress: number;
    status:
      | 'queued'
      | 'starting'
      | 'downloading'
      | 'processing'
      | 'paused'
      | 'completed'
      | 'cancelled'
      | 'error';
    message: string;
    output_dir: string;
    file_path: string | null;
  }

  interface DaemonStatus {
    dpi_enabled: boolean;
    adblock_enabled: boolean;
    blocked_domains_count?: number;
    doh_provider?: string;
    dpi_learned_hosts?: number;
  }

  interface HistoryStatus {
    enabled: boolean;
    mcp_access_enabled: boolean;
    locked: boolean;
    retention_days: number;
    excluded_domains: string[];
    indexed_count: number;
  }

  interface HistorySearchHit {
    url: string;
    domain: string;
    title: string;
    snippet: string;
    visited_at: number;
  }

  const CONTROL_API = 'http://127.0.0.1:10809';
  const MCP_ENDPOINT = 'http://127.0.0.1:10810/sse';
  const QUALITY_OPTIONS = ['best', '1080p', '720p', '480p', '360p'] as const;
  type QualityOption = (typeof QUALITY_OPTIONS)[number];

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
  let sidebarPanel = $state<'media' | 'history'>('media');
  let mediaSubTab = $state<'streams' | 'downloads'>('streams');

  let dpiEnabled = $state(false);
  let adblockEnabled = $state(true);
  let blockedDomainsCount = $state(0);
  let dohProvider = $state('cloudflare');
  let daemonConnected = $state(false);
  let daemonChecking = $state(false);
  let daemonMessage = $state('');
  let togglingDpi = $state(false);
  let togglingAdblock = $state(false);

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
  let selectedStreamUrls = $state<string[]>([]);
  let selectedQuality = $state<QualityOption>('best');
  let downloads = $state<DownloadProgress[]>([]);
  let downloadFolder = $state('');
  let mediaSettingsOpen = $state(false);
  let mediaError = $state('');
  let confirmDeleteId = $state<string | null>(null);

  let techDetailsOpen = $state(false);
  let copiedKey = $state<string | null>(null);
  let liveAnnouncement = $state('');

  let activeTab = $derived(tabs.find((tab) => tab.active) ?? null);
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

  $effect(() => {
    if (!urlFocused && activeTab) {
      urlInput = activeTab.url;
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

  async function fetchDaemonStatus(manual = false) {
    if (manual) daemonChecking = true;
    try {
      const res = await fetch(`${CONTROL_API}/status`);
      if (!res.ok) throw new Error('status not ok');
      const data: DaemonStatus = await res.json();
      const wasOffline = !daemonConnected;
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
      blockedDomainsCount = data.blocked_domains_count ?? 0;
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

  async function handleDpiSwitchChange(nextChecked: boolean) {
    if (togglingDpi || !daemonConnected || nextChecked === dpiEnabled) return;
    togglingDpi = true;
    daemonMessage = '';
    try {
      const res = await fetch(`${CONTROL_API}/toggle-dpi`, { method: 'POST' });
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
    if (togglingAdblock || !daemonConnected || nextChecked === adblockEnabled) return;
    togglingAdblock = true;
    daemonMessage = '';
    try {
      const res = await fetch(`${CONTROL_API}/toggle-adblock`, { method: 'POST' });
      if (!res.ok) throw new Error('toggle failed');
      const data: DaemonStatus = await res.json();
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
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

  async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
    if (!inTauri) return null;
    return await invoke<T>(cmd, args);
  }

  async function createTab(url?: string) {
    if (!inTauri) return;
    try {
      await invoke('create_tab', { url: url ?? null });
    } catch (err) {
      mediaError = formatFriendlyError(err);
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

  async function toggleSidebar(targetPanel?: 'media' | 'history') {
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
        : streams;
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

  function clearFinishedDownloads() {
    downloads = downloads.filter(
      (d) => d.status !== 'completed' && d.status !== 'cancelled' && d.status !== 'error'
    );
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
        void invoke('handle_webview_shortcut', { action: 'next-tab' }).catch(() => {});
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

    if (inTauri) {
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

      try {
        tabs = await invoke<TabInfo[]>('list_tabs');
        streams = await invoke<DetectedStream[]>('list_streams');
        downloads = await invoke<DownloadProgress[]>('list_downloads');
        downloadFolder = await invoke<string>('get_download_folder');
        historyStatus = await invoke<HistoryStatus>('history_status');
      } catch {
        // Initial sync failure handled gracefully on demand
      }
    }

    await fetchDaemonStatus();
    statusTimer = setInterval(() => void fetchDaemonStatus(), 3000);
  });

  onDestroy(() => {
    if (typeof window !== 'undefined') {
      window.removeEventListener('keydown', handleWindowKeydown);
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

<!-- Main Shell: Strict 80px Obsidian Top Chrome + Collapsible 360px Right Sidebar (Zero HWND Airspace Overlap) -->
<div class="relative w-screen h-screen bg-zinc-950 text-zinc-100 overflow-hidden">
  <!-- Strict 80px Top Browser Chrome (36px Tab Row + 44px Control Row, ZERO floating popovers/dropdowns) -->
  <header class="w-full h-[80px] bg-zinc-950 border-b border-zinc-700 flex flex-col select-none">
    <!-- Row 1 (36px): Brand + Tab Strip + TR/EN Toggle -->
    <div class="h-[36px] flex items-center gap-2 px-2.5 bg-zinc-950 border-b border-zinc-800/90">
      <!-- Brand Identity -->
      <div class="flex items-center gap-2 pr-2.5 border-r border-zinc-700 shrink-0">
        <img
          src="/serna-icon.png"
          alt=""
          width="18"
          height="18"
          class="w-[18px] h-[18px] rounded-[4px] shrink-0"
        />
        <span class="text-xs font-semibold tracking-wide text-zinc-100">{t.brandName}</span>
      </div>

      <!-- Scrollable Tablist -->
      <div
        role="tablist"
        aria-label={t.tabListLabel}
        class="flex-1 min-w-0 flex items-center gap-1 overflow-x-auto no-scrollbar pr-2"
      >
        {#each tabs as tab, idx (tab.id)}
          <div
            data-browser-tab
            role="tab"
            tabindex={tab.active ? 0 : -1}
            aria-selected={tab.active}
            title={tab.title || tab.url}
            onclick={() => switchTab(tab.id)}
            onkeydown={(e) => handleTabKeydown(e, idx)}
            class="group flex items-center gap-1.5 h-[26px] max-w-[205px] min-w-[116px] pl-2.5 pr-1 rounded-md text-xs cursor-pointer transition-colors border shrink-0 {tab.active
              ? 'bg-zinc-800 text-zinc-50 border-zinc-500'
              : 'bg-zinc-900/80 text-zinc-300 border-transparent hover:bg-zinc-800/70 hover:text-zinc-100'}"
          >
            {#if tab.favicon}
              <img src={tab.favicon} alt="" width="14" height="14" class="w-3.5 h-3.5 rounded-xs shrink-0" />
            {:else}
              <Globe class="size-3.5 text-zinc-400 shrink-0" aria-hidden="true" />
            {/if}

            <span class="truncate flex-1">{tab.title || tab.url}</span>

            {#if tab.sleeping}
              <Badge variant="amber" title={t.sleepingTabTitle} class="px-1.5 py-0 text-[10px]">
                <Moon class="size-2.5" aria-hidden="true" />
                {t.sleepingTabBadge}
              </Badge>
            {/if}

            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={`${t.closeTab}: ${tab.title || tab.url}`}
              onmousedown={(e) => e.stopPropagation()}
              onclick={(e) => closeTab(e, tab.id)}
              class="size-6 text-zinc-400 hover:text-zinc-50 hover:bg-zinc-700"
            >
              <X class="size-3" aria-hidden="true" />
            </Button>
          </div>
        {/each}

        <Button
          variant="ghost"
          size="icon"
          onclick={() => createTab()}
          title={t.newTab}
          aria-label={t.newTab}
          class="size-7 text-zinc-300 hover:text-zinc-50 hover:bg-zinc-800"
        >
          <Plus class="size-4" aria-hidden="true" />
        </Button>
      </div>

      <!-- Bilingual TR / EN Switcher -->
      <Button
        variant="outline"
        size="sm"
        onclick={toggleLocale}
        title={t.languageSwitchLabel}
        aria-label={t.languageSwitchLabel}
        class="h-6 px-2 text-[11px] font-semibold bg-zinc-900 border-zinc-600 text-zinc-200 hover:bg-zinc-800"
      >
        {locale === 'tr' ? 'TR' : 'EN'}
      </Button>
    </div>

    <!-- Row 2 (44px): Nav Buttons + Centered Omnibox + Tactile Shield Switches + Sidebar Triggers -->
    <div class="h-[44px] flex items-center gap-2 px-2.5 bg-zinc-900/95">
      <!-- Navigation Controls -->
      <div class="flex items-center gap-0.5 shrink-0">
        <Button
          variant="ghost"
          size="icon"
          onclick={goBack}
          disabled={!activeTab}
          title={t.back}
          aria-label={t.back}
          class="size-7 text-zinc-200 hover:bg-zinc-800 hover:text-zinc-50"
        >
          <ArrowLeft class="size-4" aria-hidden="true" />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          onclick={goForward}
          disabled={!activeTab}
          title={t.forward}
          aria-label={t.forward}
          class="size-7 text-zinc-200 hover:bg-zinc-800 hover:text-zinc-50"
        >
          <ArrowRight class="size-4" aria-hidden="true" />
        </Button>
        <Button
          variant="ghost"
          size="icon"
          onclick={reloadTab}
          disabled={!activeTab}
          title={t.reload}
          aria-label={t.reload}
          class="size-7 text-zinc-200 hover:bg-zinc-800 hover:text-zinc-50"
        >
          <RotateCw class="size-3.5" aria-hidden="true" />
        </Button>
      </div>

      <!-- Centered URL / Search Omnibox (shadcn-svelte Input) -->
      <form onsubmit={handleNavigate} class="flex-1 min-w-[130px]">
        <div class="relative flex items-center">
          <span
            role="status"
            aria-label={daemonConnected ? t.proxyOnline : t.proxyOffline}
            title={daemonConnected ? t.proxyOnline : t.proxyOffline}
            class="pointer-events-none absolute left-2.5 size-2 rounded-full {daemonConnected
              ? 'bg-emerald-400'
              : 'bg-rose-400'}"
          ></span>
          <Input
            bind:ref={urlInputEl}
            type="text"
            bind:value={urlInput}
            onfocus={() => (urlFocused = true)}
            onblur={() => (urlFocused = false)}
            aria-label={t.addressBarLabel}
            placeholder={t.addressBarPlaceholder}
            class="h-8 bg-zinc-950 border-zinc-600 pl-7 {!daemonConnected ? 'pr-20' : 'pr-3'} text-xs text-zinc-100 placeholder:text-zinc-400 focus-visible:border-sky-400 focus-visible:ring-sky-400/50"
          />
          {#if !daemonConnected}
            <Button
              variant="destructive"
              size="sm"
              onclick={() => fetchDaemonStatus(true)}
              disabled={daemonChecking}
              title={t.proxyOffline}
              class="absolute right-1 h-6 px-2 text-[10px] font-semibold bg-rose-500/20 text-rose-200 border border-rose-400/60 hover:bg-rose-500/35"
            >
              {daemonChecking ? t.stateUpdating : t.retryConnection}
            </Button>
          {/if}
        </div>
      </form>

      <!-- Tactile Privacy Shield Switches + Badges (DPI = Emerald, AdBlock = Electric Blue) -->
      <div class="flex items-center gap-1.5 shrink-0">
        <!-- DPI Shield Switch + Badge -->
        <div
          title={daemonConnected ? t.dpiTitle : t.daemonOfflineBanner}
          class="flex items-center gap-1.5 h-8 px-2 rounded-lg bg-zinc-950/90 border border-zinc-700 shrink-0"
        >
          <Switch
            checked={daemonConnected && dpiEnabled}
            onCheckedChange={handleDpiSwitchChange}
            disabled={togglingDpi || !daemonConnected}
            aria-label={t.dpiLabel}
            class="data-[state=checked]:bg-emerald-500"
          />
          <Badge
            variant={!daemonConnected ? 'secondary' : dpiEnabled ? 'emerald' : 'outline'}
            class="px-1.5 py-0.5 text-[10px] gap-1"
          >
            {#if daemonConnected && dpiEnabled}
              <Shield class="size-3" aria-hidden="true" />
            {:else}
              <ShieldOff class="size-3" aria-hidden="true" />
            {/if}
            <span>DPI</span>
          </Badge>
        </div>

        <!-- AdBlock Switch + Badge -->
        <div
          title={daemonConnected ? t.adblockTitle : t.daemonOfflineBanner}
          class="flex items-center gap-1.5 h-8 px-2 rounded-lg bg-zinc-950/90 border border-zinc-700 shrink-0"
        >
          <Switch
            checked={daemonConnected && adblockEnabled}
            onCheckedChange={handleAdblockSwitchChange}
            disabled={togglingAdblock || !daemonConnected}
            aria-label={t.adblockLabel}
            class="data-[state=checked]:bg-blue-500"
          />
          <Badge
            variant={!daemonConnected ? 'secondary' : adblockEnabled ? 'electric' : 'outline'}
            class="px-1.5 py-0.5 text-[10px] gap-1"
          >
            <Ban class="size-3" aria-hidden="true" />
            <span>{t.adblockLabel}</span>
          </Badge>
        </div>
      </div>

      <!-- Visual Group Divider -->
      <div class="w-px h-5 bg-zinc-700 shrink-0" aria-hidden="true"></div>

      <!-- Sidebar Drawer Triggers -->
      <div class="flex items-center gap-1 shrink-0">
        <Button
          variant={sidebarOpen && sidebarPanel === 'history' ? 'secondary' : 'ghost'}
          size="sm"
          onclick={() => toggleSidebar('history')}
          aria-expanded={sidebarOpen && sidebarPanel === 'history'}
          aria-controls="serna-sidebar"
          title={t.historyBtnTitle}
          class="h-8 px-2.5 gap-1.5 border {sidebarOpen && sidebarPanel === 'history'
            ? 'bg-zinc-800 text-zinc-50 border-sky-400/70'
            : 'border-zinc-700 bg-zinc-950/70 text-zinc-200 hover:bg-zinc-800'}"
        >
          {#if historyStatus.locked}
            <Lock class="size-3.5" aria-hidden="true" />
          {:else}
            <History class="size-3.5" aria-hidden="true" />
          {/if}
          <span class="hidden min-[900px]:inline">{t.historyBtn}</span>
        </Button>

        <Button
          variant={sidebarOpen && sidebarPanel === 'media' ? 'secondary' : 'ghost'}
          size="sm"
          onclick={() => toggleSidebar('media')}
          aria-expanded={sidebarOpen && sidebarPanel === 'media'}
          aria-controls="serna-sidebar"
          title={t.mediaBtnTitle}
          class="h-8 px-2.5 gap-1.5 border {sidebarOpen && sidebarPanel === 'media'
            ? 'bg-zinc-800 text-zinc-50 border-sky-400/70'
            : 'border-zinc-700 bg-zinc-950/70 text-zinc-200 hover:bg-zinc-800'}"
        >
          <Download class="size-3.5" aria-hidden="true" />
          <span>{t.mediaBtn}</span>
          {#if streams.length > 0 || activeDownloadCount > 0}
            <Badge variant="electric" class="px-1.5 py-0 text-[10px] tabular-nums">
              {streams.length + activeDownloadCount}
            </Badge>
          {/if}
        </Button>
      </div>
    </div>
  </header>

  <!-- Main Content Area (WebView2 native HWND renders on the left; Sidebar occupies exact 360px right) -->
  <main class="relative w-full h-[calc(100vh-80px)] bg-zinc-950">
    <!-- Actionable Empty State when no tab WebView covers the viewport -->
    <div
      class="h-full flex items-center justify-center p-6"
      style="margin-right: {sidebarOpen ? '360px' : '0px'};"
    >
      <div class="max-w-sm w-full text-center space-y-4">
        <img
          src="/serna-icon.png"
          alt=""
          width="44"
          height="44"
          class="w-11 h-11 rounded-[10px] mx-auto"
        />
        <div class="space-y-1.5">
          <h1 class="text-base font-semibold text-zinc-100">{t.emptyHeadline}</h1>
          <p class="text-xs text-zinc-300 leading-relaxed">{t.emptySubline}</p>
        </div>

        <div class="flex flex-col items-center gap-2.5 pt-1">
          <Button
            variant={inTauri ? 'default' : 'outline'}
            size="lg"
            onclick={() => createTab()}
            disabled={!inTauri}
            class={inTauri
              ? 'bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold'
              : 'bg-zinc-900 text-zinc-300 border-zinc-600'}
          >
            <Plus class="size-4" aria-hidden="true" />
            <span>{t.emptyNewTabCta}</span>
          </Button>

          <p class="text-xs text-zinc-400 inline-flex items-center gap-1.5">
            <span
              class="size-2 rounded-full {daemonConnected ? 'bg-emerald-400' : 'bg-rose-400'}"
              aria-hidden="true"
            ></span>
            <span>{daemonConnected ? t.emptyShieldSummaryOn : t.emptyShieldSummaryOff}</span>
          </p>

          {#if !inTauri}
            <p class="text-xs text-zinc-400">{t.previewModeNotice}</p>
          {/if}
        </div>
      </div>
    </div>

    <!-- Collapsible 360px Right Sidebar -->
    {#if sidebarOpen}
      <aside
        id="serna-sidebar"
        aria-label={sidebarPanel === 'history' ? t.historyPanelTitle : t.mediaPanelTitle}
        class="fixed top-[80px] right-0 bottom-0 w-[360px] bg-zinc-900 border-l border-zinc-700 flex flex-col overflow-hidden"
      >
        <!-- Contextual Sidebar Header -->
        <div
          class="px-3.5 py-2.5 border-b border-zinc-700 flex items-center justify-between bg-zinc-950/80 gap-2 select-none shrink-0"
        >
          <div class="flex items-center gap-2 min-w-0">
            <div class="size-7 rounded-md bg-zinc-800 border border-zinc-700 text-sky-300 flex items-center justify-center shrink-0">
              {#if sidebarPanel === 'history'}
                <History class="size-4" aria-hidden="true" />
              {:else}
                <Download class="size-4" aria-hidden="true" />
              {/if}
            </div>
            <div class="min-w-0">
              <h2 class="text-xs font-semibold text-zinc-100 truncate">
                {sidebarPanel === 'history' ? t.historyPanelTitle : t.mediaPanelTitle}
              </h2>
              <p class="text-[11px] text-zinc-400 truncate">
                {sidebarPanel === 'history' ? t.historyPanelSubtitle : t.mediaPanelSubtitle}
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
          <!-- HISTORY PANEL wrapped in ScrollArea -->
          <ScrollArea class="flex-1 min-h-0">
            <div class="p-3.5 space-y-3">
              <section class="p-3 rounded-xl bg-zinc-950/90 border border-zinc-700 space-y-2.5">
                <div class="flex items-center justify-between gap-2">
                  <div class="min-w-0">
                    <h3 class="text-xs font-semibold text-zinc-100">{t.historyVaultTitle}</h3>
                    <p class="text-[11px] text-zinc-400">
                      {t.historyVaultSubtitle} ({historyStatus.retention_days}d)
                    </p>
                  </div>
                  <div class="flex items-center gap-2 shrink-0">
                    <Badge variant={historyStatus.enabled ? 'emerald' : 'secondary'}>
                      {historyStatus.enabled ? t.stateOn : t.stateOff}
                    </Badge>
                    <Switch
                      checked={historyStatus.enabled}
                      onCheckedChange={setHistoryEnabled}
                      disabled={historyBusy || !inTauri}
                      aria-label={t.historyVaultTitle}
                      class="data-[state=checked]:bg-emerald-500"
                    />
                  </div>
                </div>

                <div class="flex items-center justify-between gap-2 pt-2 border-t border-zinc-800">
                  <div class="min-w-0">
                    <p class="text-xs text-zinc-200">{t.historyMcpLabel}</p>
                    <p class="text-[11px] text-zinc-400">{t.historyMcpSubtitle}</p>
                  </div>
                  <div class="flex items-center gap-2 shrink-0">
                    <Badge variant={historyStatus.mcp_access_enabled ? 'electric' : 'secondary'}>
                      {historyStatus.mcp_access_enabled ? t.allowed : t.blocked}
                    </Badge>
                    <Switch
                      checked={historyStatus.mcp_access_enabled}
                      onCheckedChange={setHistoryMcpAccess}
                      disabled={!historyStatus.enabled || historyBusy || !inTauri}
                      aria-label={t.historyMcpLabel}
                      class="data-[state=checked]:bg-blue-500"
                    />
                  </div>
                </div>

                {#if historyStatus.enabled}
                  <div class="pt-2 border-t border-zinc-800 space-y-2">
                    <Button
                      variant={historyStatus.locked ? 'default' : 'outline'}
                      onclick={toggleHistoryLock}
                      disabled={historyBusy}
                      class="w-full {historyStatus.locked
                        ? 'bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold'
                        : 'bg-amber-500/20 hover:bg-amber-500/30 text-amber-100 border-amber-400/60'}"
                    >
                      {#if historyStatus.locked}
                        <Unlock class="size-3.5" aria-hidden="true" />
                      {:else}
                        <Lock class="size-3.5" aria-hidden="true" />
                      {/if}
                      <span>{historyStatus.locked ? t.unlockVault : t.lockVault}</span>
                    </Button>

                    <!-- Separated Destructive Wipe All with Inline Two-Step Confirmation -->
                    <div class="pt-2 border-t border-zinc-800/80">
                      {#if confirmWipeHistory}
                        <div class="p-2.5 rounded-lg bg-rose-500/15 border border-rose-400/60 space-y-2">
                          <p class="text-[11px] font-medium text-rose-100">
                            {t.wipeAllConfirm} ({historyStatus.indexed_count})
                          </p>
                          <div class="grid grid-cols-2 gap-1.5">
                            <Button
                              variant="destructive"
                              size="sm"
                              onclick={confirmClearAllHistory}
                              disabled={historyBusy}
                            >
                              {t.confirmWipe}
                            </Button>
                            <Button variant="outline" size="sm" onclick={cancelWipeAllHistory}>
                              {t.cancel}
                            </Button>
                          </div>
                        </div>
                      {:else}
                        <Button
                          variant="outline"
                          size="sm"
                          onclick={requestWipeAllHistory}
                          disabled={historyBusy}
                          class="w-full bg-rose-500/15 hover:bg-rose-500/25 text-rose-200 border-rose-400/50"
                        >
                          <Trash2 class="size-3.5" aria-hidden="true" />
                          <span>{t.wipeAll} ({historyStatus.indexed_count})</span>
                        </Button>
                      {/if}
                    </div>
                  </div>
                {/if}
              </section>

              {#if historyError}
                <div
                  role="alert"
                  class="p-2.5 rounded-lg bg-rose-500/15 border border-rose-400/50 flex items-center justify-between gap-2 text-[11px] text-rose-200 select-text"
                >
                  <span>{historyError}</span>
                  <Button
                    variant="destructive"
                    size="sm"
                    onclick={refreshHistoryStatus}
                    class="bg-rose-500/25 hover:bg-rose-500/40 text-rose-100"
                  >
                    {t.retry}
                  </Button>
                </div>
              {/if}

              {#if historyStatus.enabled && !historyStatus.locked}
                <form
                  onsubmit={(e) => {
                    e.preventDefault();
                    void runHistorySearch();
                  }}
                  class="flex items-center gap-1.5"
                >
                  <div class="relative flex-1 flex items-center">
                    <Search class="pointer-events-none absolute left-2.5 size-3.5 text-zinc-400" aria-hidden="true" />
                    <Input
                      type="text"
                      bind:value={historyQuery}
                      oninput={scheduleHistorySearch}
                      aria-label={t.historySearchLabel}
                      placeholder={t.historySearchPlaceholder}
                      class="h-8 bg-zinc-950 border-zinc-600 pl-8 {historyQuery.length > 0 ? 'pr-7' : 'pr-2.5'}"
                    />
                    {#if historyQuery.length > 0}
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        onclick={clearHistoryQuery}
                        aria-label={t.clearSearch}
                        class="absolute right-1 size-6 text-zinc-400 hover:text-zinc-100"
                      >
                        <X class="size-3" aria-hidden="true" />
                      </Button>
                    {/if}
                  </div>
                  <Button
                    type="submit"
                    size="default"
                    class="bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold"
                  >
                    {t.search}
                  </Button>
                </form>

                <div class="flex items-center justify-between gap-2 text-[11px]">
                  <span class="text-zinc-300 leading-snug">{t.autoExcludedNote}</span>
                  {#if activeTab?.url}
                    <Button
                      variant="outline"
                      size="sm"
                      onclick={excludeActiveDomain}
                      disabled={historyBusy}
                    >
                      + {t.excludeSite}
                    </Button>
                  {/if}
                </div>

                {#if historyStatus.excluded_domains.length > 0}
                  <div class="flex flex-wrap gap-1.5">
                    {#each historyStatus.excluded_domains as dom}
                      <Badge variant="secondary" class="pr-1 gap-1 text-[11px]">
                        <span>{dom}</span>
                        <button
                          type="button"
                          onclick={() => removeExcludedDomain(dom)}
                          aria-label={`${t.removeExcludedDomain}: ${dom}`}
                          class="size-4 rounded-full flex items-center justify-center text-zinc-300 hover:text-rose-200 hover:bg-zinc-700 cursor-pointer"
                        >
                          <X class="size-2.5" aria-hidden="true" />
                        </button>
                      </Badge>
                    {/each}
                  </div>
                {/if}

                <div class="space-y-2" aria-live="polite">
                  {#if historySearching}
                    <p class="text-xs text-zinc-300 text-center py-4">{t.searchingHistory}</p>
                  {:else if historyHits.length === 0}
                    <div class="p-3 rounded-xl border border-dashed border-zinc-600 text-center text-xs text-zinc-300">
                      {historyQuery.trim() ? t.noHistoryMatches : t.noHistoryIndexed}
                    </div>
                  {:else}
                    {#each historyHits as hit (hit.url)}
                      <button
                        type="button"
                        onclick={() => createTab(hit.url)}
                        class="w-full text-left p-2.5 rounded-xl bg-zinc-950/90 hover:bg-zinc-800 border border-zinc-700 space-y-1 transition-colors cursor-pointer"
                      >
                        <div class="flex items-center justify-between gap-2">
                          <span class="text-xs font-semibold text-zinc-100 truncate">{hit.title}</span>
                          <span class="text-[11px] text-sky-300 shrink-0">{hit.domain}</span>
                        </div>
                        <p class="text-[11px] text-zinc-300 line-clamp-2 select-text">{hit.snippet}</p>
                        <p class="text-[10px] text-zinc-400 tabular-nums">{formatVisitedAt(hit.visited_at)}</p>
                      </button>
                    {/each}
                  {/if}
                </div>
              {:else if historyStatus.enabled && historyStatus.locked}
                <div class="p-4 rounded-xl border border-dashed border-amber-400/50 bg-amber-500/10 text-center space-y-1.5">
                  <p class="text-xs text-amber-100 font-semibold">{t.vaultLockedTitle}</p>
                  <p class="text-[11px] text-zinc-300 leading-relaxed">{t.vaultLockedBody}</p>
                </div>
              {:else}
                <div class="p-4 rounded-xl border border-dashed border-zinc-600 text-center space-y-1.5">
                  <p class="text-xs text-zinc-100 font-semibold">{t.historyOffTitle}</p>
                  <p class="text-[11px] text-zinc-300 leading-relaxed">{t.historyOffBody}</p>
                </div>
              {/if}
            </div>
          </ScrollArea>
        {:else}
          <!-- MEDIA SIDEBAR with shadcn-svelte Tabs (Detected Streams | Downloads) + ScrollArea -->
          <Tabs bind:value={mediaSubTab} class="flex-1 min-h-0 flex flex-col">
            <div class="px-3.5 pt-3 pb-2 shrink-0 space-y-2">
              {#if mediaError}
                <div
                  role="alert"
                  class="p-2 rounded-lg bg-rose-500/15 border border-rose-400/50 flex items-center justify-between gap-2 text-[11px] text-rose-200 select-text"
                >
                  <span>{mediaError}</span>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    onclick={() => (mediaError = '')}
                    aria-label={t.closeSidebar}
                    class="text-rose-200 hover:bg-rose-500/25"
                  >
                    <X class="size-3" aria-hidden="true" />
                  </Button>
                </div>
              {/if}

              <TabsList class="bg-zinc-950 border-zinc-700">
                <TabsTrigger value="streams">
                  <span>{t.detectedMediaLabel}</span>
                  <Badge variant="secondary" class="px-1.5 py-0 text-[10px] tabular-nums">
                    {streams.length}
                  </Badge>
                </TabsTrigger>
                <TabsTrigger value="downloads">
                  <span>{t.downloadQueueLabel}</span>
                  <Badge
                    variant={activeDownloadCount > 0 ? 'electric' : 'secondary'}
                    class="px-1.5 py-0 text-[10px] tabular-nums"
                  >
                    {downloads.length}
                  </Badge>
                </TabsTrigger>
              </TabsList>
            </div>

            <!-- Tab 1: Detected Streams (Active Page + Sniffed Stream Cards) -->
            <TabsContent value="streams" class="flex-1 min-h-0 flex flex-col">
              <ScrollArea class="flex-1 min-h-0">
                <div class="px-3.5 pb-3.5 pt-1 space-y-3">
                  <!-- Active Page Quick Capture -->
                  <section class="p-3 rounded-xl bg-zinc-950/90 border border-zinc-700 space-y-2">
                    <div class="flex items-center justify-between">
                      <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300">
                        {t.activePageLabel}
                      </h3>
                      <Badge variant="electric" class="text-[10px]">{t.activePageBadge}</Badge>
                    </div>
                    <p class="text-xs text-zinc-100 truncate select-text" title={activeTab?.url ?? ''}>
                      {activeTab?.title || activeTab?.url || t.noActiveTab}
                    </p>
                    <div class="grid grid-cols-2 gap-2">
                      <Button
                        variant={activeTab?.url ? 'default' : 'outline'}
                        disabled={!activeTab?.url}
                        onclick={() =>
                          activeTab && startDownload(activeTab.url, 'mp4', '', '', activeTab.title)}
                        class={activeTab?.url
                          ? 'bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold'
                          : 'bg-zinc-900 text-zinc-300 border-zinc-600'}
                      >
                        {t.queueMp4} ({selectedQuality === 'best' ? t.qualityBest : selectedQuality})
                      </Button>
                      <Button
                        variant="outline"
                        disabled={!activeTab?.url}
                        onclick={() =>
                          activeTab && startDownload(activeTab.url, 'mp3', '', '', activeTab.title)}
                      >
                        {t.queueMp3}
                      </Button>
                    </div>
                  </section>

                  <!-- Captured Stream Cards -->
                  <section class="space-y-2">
                    <div class="flex items-center justify-between">
                      <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300 tabular-nums">
                        {t.detectedMediaLabel} ({streams.length})
                      </h3>
                      {#if streams.length > 0}
                        <Button variant="ghost" size="sm" onclick={clearStreams} class="h-6 px-2 text-[11px]">
                          {t.clearDetected}
                        </Button>
                      {/if}
                    </div>

                    {#if streams.length > 1}
                      <div class="grid grid-cols-2 gap-1.5">
                        <Button
                          size="sm"
                          onclick={() => queueStreams('mp4')}
                          class="bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold"
                        >
                          + {selectedStreamUrls.length > 0
                            ? `${t.queueSelected} (${selectedStreamUrls.length})`
                            : `${t.queueAll} (${streams.length})`} MP4
                        </Button>
                        <Button variant="outline" size="sm" onclick={() => queueStreams('mp3')}>
                          + {selectedStreamUrls.length > 0
                            ? `${t.queueSelected} (${selectedStreamUrls.length})`
                            : `${t.queueAll} (${streams.length})`} MP3
                        </Button>
                      </div>
                    {/if}

                    {#if streams.length === 0}
                      <div class="p-3.5 rounded-xl border border-dashed border-zinc-600 text-center text-xs text-zinc-300 leading-relaxed">
                        {t.noStreamsHint}
                      </div>
                    {:else}
                      <div class="space-y-2">
                        {#each streams as stream (stream.url)}
                          <div class="p-2.5 rounded-xl bg-zinc-950/90 border border-zinc-700 space-y-2">
                            <div class="flex items-center gap-2">
                              <input
                                type="checkbox"
                                checked={selectedStreamUrls.includes(stream.url)}
                                onchange={() => toggleStreamSelection(stream.url)}
                                class="size-4 accent-sky-500 cursor-pointer shrink-0"
                                aria-label={t.selectStreamLabel}
                              />
                              <Badge
                                variant={streamKindLabel(stream.kind, stream.url) === 'HLS' ? 'emerald' : 'electric'}
                                class="px-1.5 py-0 text-[10px]"
                              >
                                {streamKindLabel(stream.kind, stream.url)}
                              </Badge>
                              <span class="text-xs text-zinc-100 truncate flex-1" title={stream.url}>
                                {stream.page_title || shortUrl(stream.url)}
                              </span>
                            </div>
                            <div class="grid grid-cols-2 gap-1.5">
                              <Button
                                variant="secondary"
                                size="sm"
                                onclick={() =>
                                  startDownload(
                                    stream.url,
                                    'mp4',
                                    stream.referer,
                                    stream.cookie,
                                    stream.page_title
                                  )}
                                class="border border-zinc-600 hover:bg-sky-500 hover:text-sky-950 hover:border-sky-400"
                              >
                                MP4
                              </Button>
                              <Button
                                variant="outline"
                                size="sm"
                                onclick={() =>
                                  startDownload(
                                    stream.url,
                                    'mp3',
                                    stream.referer,
                                    stream.cookie,
                                    stream.page_title
                                  )}
                              >
                                MP3
                              </Button>
                            </div>
                          </div>
                        {/each}
                      </div>
                    {/if}
                  </section>
                </div>
              </ScrollArea>
            </TabsContent>

            <!-- Tab 2: Downloads (Collapsible Settings + Active Queue with shadcn-svelte Progress) -->
            <TabsContent value="downloads" class="flex-1 min-h-0 flex flex-col">
              <ScrollArea class="flex-1 min-h-0">
                <div class="px-3.5 pb-3.5 pt-1 space-y-3">
                  <!-- Compact Collapsible Download Settings -->
                  <section class="rounded-xl bg-zinc-950/90 border border-zinc-700 overflow-hidden">
                    <button
                      type="button"
                      onclick={() => (mediaSettingsOpen = !mediaSettingsOpen)}
                      aria-expanded={mediaSettingsOpen}
                      class="w-full px-3 h-9 flex items-center justify-between gap-2 text-xs hover:bg-zinc-800/60 transition-colors cursor-pointer"
                    >
                      <span class="inline-flex items-center gap-1.5 text-zinc-200 min-w-0">
                        <SlidersHorizontal class="size-3.5 text-sky-300 shrink-0" aria-hidden="true" />
                        <span class="font-semibold shrink-0">
                          MP4: {selectedQuality === 'best' ? t.qualityBest : selectedQuality}
                        </span>
                        <span class="text-zinc-400 truncate font-mono text-[11px]">
                          · {shortFolderLabel(downloadFolder)}
                        </span>
                      </span>
                      <span class="inline-flex items-center gap-1 text-[11px] text-zinc-300 shrink-0">
                        <span>{t.mediaSettingsToggle}</span>
                        {#if mediaSettingsOpen}
                          <ChevronDown class="size-3.5" aria-hidden="true" />
                        {:else}
                          <ChevronRight class="size-3.5" aria-hidden="true" />
                        {/if}
                      </span>
                    </button>

                    {#if mediaSettingsOpen}
                      <div class="px-3 pb-3 pt-2 border-t border-zinc-800 space-y-3">
                        <div class="space-y-1.5">
                          <div class="flex items-center justify-between gap-2">
                            <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300">
                              {t.downloadFolderLabel}
                            </h3>
                            <div class="flex items-center gap-1.5">
                              <Button
                                variant="outline"
                                size="sm"
                                onclick={() => openDownloadFolder()}
                                disabled={!inTauri}
                              >
                                <FolderOpen class="size-3" aria-hidden="true" />
                                <span>{t.openFolder}</span>
                              </Button>
                              <Button
                                variant={inTauri ? 'default' : 'outline'}
                                size="sm"
                                onclick={pickDownloadFolder}
                                disabled={!inTauri}
                                class={inTauri
                                  ? 'bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold'
                                  : 'bg-zinc-900 text-zinc-300 border-zinc-600'}
                              >
                                {t.changeFolder}
                              </Button>
                            </div>
                          </div>
                          <div class="flex items-center gap-1.5">
                            <p
                              class="flex-1 text-[11px] font-mono text-zinc-200 truncate bg-zinc-900 px-2 py-1 rounded border border-zinc-700 select-text"
                              title={downloadFolder || 'Downloads\\SernaBrowser'}
                            >
                              {downloadFolder || 'Downloads\\SernaBrowser'}
                            </p>
                            <Button
                              variant="outline"
                              size="icon"
                              onclick={() => copyText('folder', downloadFolder || 'Downloads\\SernaBrowser')}
                              aria-label={t.copy}
                              title={copiedKey === 'folder' ? t.copied : t.copy}
                            >
                              {#if copiedKey === 'folder'}
                                <Check class="size-3" aria-hidden="true" />
                              {:else}
                                <Copy class="size-3" aria-hidden="true" />
                              {/if}
                            </Button>
                          </div>
                        </div>

                        <div class="space-y-1.5">
                          <div class="flex items-center justify-between">
                            <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300">
                              {t.videoQualityLabel}
                            </h3>
                            <span class="text-[11px] text-zinc-400">{t.maxConcurrentNote}</span>
                          </div>
                          <div class="grid grid-cols-5 gap-1">
                            {#each QUALITY_OPTIONS as q}
                              <Button
                                variant={selectedQuality === q ? 'secondary' : 'outline'}
                                size="sm"
                                onclick={() => (selectedQuality = q)}
                                aria-pressed={selectedQuality === q}
                                class="px-1 {selectedQuality === q
                                  ? 'bg-sky-500/20 text-sky-100 border-sky-400'
                                  : 'bg-zinc-900 text-zinc-300 border-zinc-700'}"
                              >
                                {q === 'best' ? t.qualityBest : q}
                              </Button>
                            {/each}
                          </div>
                        </div>
                      </div>
                    {/if}
                  </section>

                  <!-- Active & Completed Downloads -->
                  <section class="space-y-2">
                    <div class="flex items-center justify-between">
                      <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300 tabular-nums">
                        {t.downloadQueueLabel} ({downloads.length})
                      </h3>
                      {#if hasFinishedDownloads}
                        <Button
                          variant="ghost"
                          size="sm"
                          onclick={clearFinishedDownloads}
                          class="h-6 px-2 text-[11px]"
                        >
                          {t.clearFinished}
                        </Button>
                      {/if}
                    </div>

                    {#if downloads.length === 0}
                      <div class="p-3.5 rounded-xl border border-dashed border-zinc-600 text-center text-xs text-zinc-300">
                        {t.noDownloadsHint}
                      </div>
                    {:else}
                      <div class="space-y-2" aria-live="polite">
                        {#each downloads as dl (dl.id)}
                          <div class="p-2.5 rounded-xl bg-zinc-950/90 border border-zinc-700 space-y-2">
                            <div class="flex items-center justify-between gap-2">
                              <span class="text-xs font-medium text-zinc-100 truncate" title={dl.url}>
                                {dl.title || shortUrl(dl.url)}
                              </span>
                              <Badge variant={downloadBadgeVariant(dl.status)} class="tabular-nums uppercase">
                                {dl.format} · {dl.quality} · {downloadStatusBadge(dl)}
                              </Badge>
                            </div>

                            <Progress
                              value={dl.progress}
                              max={100}
                              indicatorClass={downloadProgressClass(dl.status)}
                              aria-label={`${dl.title || dl.url} ${Math.round(dl.progress)}%`}
                            />

                            {#if confirmDeleteId === dl.id && dl.file_path}
                              <div class="p-2 rounded-lg bg-rose-500/15 border border-rose-400/60 space-y-1.5">
                                <p class="text-[11px] font-medium text-rose-100">{t.deleteFileConfirm}</p>
                                <div class="grid grid-cols-2 gap-1.5">
                                  <Button
                                    variant="destructive"
                                    size="sm"
                                    onclick={() => deleteDownloadedFile(dl.id)}
                                  >
                                    {t.confirmDelete}
                                  </Button>
                                  <Button variant="outline" size="sm" onclick={cancelDeleteDownload}>
                                    {t.cancel}
                                  </Button>
                                </div>
                              </div>
                            {:else}
                              <div class="flex items-center justify-between gap-2">
                                <p class="text-[11px] text-zinc-300 truncate flex-1 select-text" title={dl.message}>
                                  {dl.message}
                                </p>

                                {#if dl.status === 'downloading' || dl.status === 'starting' || dl.status === 'processing' || dl.status === 'queued'}
                                  <div class="flex items-center gap-1 shrink-0">
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onclick={() => pauseDownload(dl.id)}
                                      class="bg-amber-500/20 hover:bg-amber-500/35 text-amber-100 border-amber-400/50"
                                    >
                                      <Pause class="size-3" aria-hidden="true" />
                                      <span>{t.pause}</span>
                                    </Button>
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onclick={() => cancelDownload(dl.id)}
                                      class="bg-rose-500/20 hover:bg-rose-500/35 text-rose-100 border-rose-400/50"
                                    >
                                      <X class="size-3" aria-hidden="true" />
                                      <span>{t.cancel}</span>
                                    </Button>
                                  </div>
                                {:else if dl.status === 'paused' || dl.status === 'error'}
                                  <div class="flex items-center gap-1 shrink-0">
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onclick={() => resumeDownload(dl.id)}
                                      class="bg-emerald-500/20 hover:bg-emerald-500/35 text-emerald-100 border-emerald-400/50"
                                    >
                                      <Play class="size-3" aria-hidden="true" />
                                      <span>{t.resume}</span>
                                    </Button>
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onclick={() => cancelDownload(dl.id)}
                                      class="bg-rose-500/20 hover:bg-rose-500/35 text-rose-100 border-rose-400/50"
                                    >
                                      <X class="size-3" aria-hidden="true" />
                                      <span>{t.removeItem}</span>
                                    </Button>
                                  </div>
                                {:else if dl.status === 'completed' || dl.status === 'cancelled'}
                                  <div class="flex items-center gap-1 shrink-0">
                                    {#if dl.status === 'completed'}
                                      <Button
                                        variant="outline"
                                        size="sm"
                                        onclick={() => openDownloadFolder(dl.file_path)}
                                      >
                                        <FolderOpen class="size-3" aria-hidden="true" />
                                        <span>{t.showInExplorer}</span>
                                      </Button>
                                    {/if}
                                    <Button
                                      variant="outline"
                                      size="sm"
                                      onclick={() =>
                                        dl.file_path
                                          ? requestDeleteDownload(dl.id)
                                          : deleteDownloadedFile(dl.id)}
                                      class="bg-rose-500/20 hover:bg-rose-500/35 text-rose-100 border-rose-400/50"
                                    >
                                      {#if dl.file_path}
                                        <Trash2 class="size-3" aria-hidden="true" />
                                      {:else}
                                        <X class="size-3" aria-hidden="true" />
                                      {/if}
                                      <span>{dl.file_path ? t.deleteFile : t.removeItem}</span>
                                    </Button>
                                  </div>
                                {/if}
                              </div>
                            {/if}
                          </div>
                        {/each}
                      </div>
                    {/if}
                  </section>
                </div>
              </ScrollArea>
            </TabsContent>
          </Tabs>
        {/if}

        <!-- Compact Expandable Technical Details Footer -->
        <div class="border-t border-zinc-700 bg-zinc-950/90 text-[11px] text-zinc-300 shrink-0">
          <button
            type="button"
            onclick={() => (techDetailsOpen = !techDetailsOpen)}
            aria-expanded={techDetailsOpen}
            class="w-full h-9 px-3.5 flex items-center justify-between gap-2 hover:bg-zinc-900 transition-colors cursor-pointer"
          >
            <span class="inline-flex items-center gap-2 min-w-0">
              <span
                class="size-2 rounded-full shrink-0 {daemonConnected
                  ? 'bg-emerald-400'
                  : 'bg-rose-400'}"
                aria-hidden="true"
              ></span>
              <span class="font-medium text-zinc-200 truncate">
                {daemonConnected ? t.proxyOnline : t.proxyOffline}
              </span>
              {#if daemonConnected && blockedDomainsCount > 0}
                <span class="text-zinc-400 tabular-nums shrink-0">
                  · {blockedDomainsCount.toLocaleString()}
                </span>
              {/if}
            </span>
            <span class="inline-flex items-center gap-1 text-zinc-300 shrink-0">
              <span>{t.techDetailsLabel}</span>
              {#if techDetailsOpen}
                <ChevronDown class="size-3.5" aria-hidden="true" />
              {:else}
                <ChevronRight class="size-3.5" aria-hidden="true" />
              {/if}
            </span>
          </button>

          {#if techDetailsOpen}
            <div class="px-3.5 pb-3 pt-1.5 border-t border-zinc-800 space-y-2 text-[11px]">
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400">{t.proxyEndpointLabel}</span>
                <span class="font-mono text-zinc-200 select-text">127.0.0.1:10808 ({dohProvider})</span>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400">{t.mcpEndpointLabel}</span>
                <div class="flex items-center gap-1.5">
                  <span class="font-mono text-zinc-200 select-text">127.0.0.1:10810/sse</span>
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => copyText('mcp', MCP_ENDPOINT)}
                    aria-label={`${t.copy} ${t.mcpEndpointLabel}`}
                    title={copiedKey === 'mcp' ? t.copied : t.copy}
                  >
                    {#if copiedKey === 'mcp'}
                      <Check class="size-3" aria-hidden="true" />
                    {:else}
                      <Copy class="size-3" aria-hidden="true" />
                    {/if}
                  </Button>
                </div>
              </div>
              <div class="flex items-center justify-between gap-2">
                <span class="text-zinc-400">{t.blockedDomainsLabel}</span>
                <span class="font-mono text-zinc-200 tabular-nums">
                  {blockedDomainsCount.toLocaleString()}
                </span>
              </div>
              <div class="pt-1 border-t border-zinc-800/80 text-[10px] text-zinc-400 select-text">
                Vault: RAM FTS5 · AES-256-GCM · Windows DPAPI
              </div>
            </div>
          {/if}
        </div>
      </aside>
    {/if}
  </main>
</div>
