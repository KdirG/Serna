<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';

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
  }

  const CONTROL_API = 'http://127.0.0.1:10809';

  let tabs = $state<TabInfo[]>([]);
  let urlInput = $state('');
  let urlFocused = $state(false);
  let sidebarOpen = $state(false);

  let dpiEnabled = $state(false);
  let adblockEnabled = $state(true);
  let blockedDomainsCount = $state(0);
  let daemonConnected = $state(false);
  let togglingDpi = $state(false);
  let togglingAdblock = $state(false);

  const QUALITY_OPTIONS = ['best', '1080p', '720p', '480p', '360p'] as const;
  type QualityOption = (typeof QUALITY_OPTIONS)[number];

  let streams = $state<DetectedStream[]>([]);
  let selectedStreamUrls = $state<string[]>([]);
  let selectedQuality = $state<QualityOption>('best');
  let downloads = $state<DownloadProgress[]>([]);
  let downloadFolder = $state('');

  let activeTab = $derived(tabs.find((t) => t.active) ?? null);

  $effect(() => {
    if (!urlFocused && activeTab) {
      urlInput = activeTab.url;
    }
  });

  const unlisteners: UnlistenFn[] = [];
  let statusTimer: ReturnType<typeof setInterval> | null = null;

  async function fetchDaemonStatus() {
    try {
      const res = await fetch(`${CONTROL_API}/status`);
      if (!res.ok) throw new Error('status not ok');
      const data: DaemonStatus = await res.json();
      dpiEnabled = data.dpi_enabled;
      adblockEnabled = data.adblock_enabled;
      blockedDomainsCount = data.blocked_domains_count ?? 0;
      daemonConnected = true;
    } catch {
      daemonConnected = false;
    }
  }

  async function toggleDpi() {
    if (togglingDpi) return;
    togglingDpi = true;
    try {
      const res = await fetch(`${CONTROL_API}/toggle-dpi`, { method: 'POST' });
      if (res.ok) {
        const data: DaemonStatus = await res.json();
        dpiEnabled = data.dpi_enabled;
        adblockEnabled = data.adblock_enabled;
        daemonConnected = true;
      }
    } catch (err) {
      console.error('Failed to toggle DPI:', err);
    } finally {
      togglingDpi = false;
    }
  }

  async function toggleAdblock() {
    if (togglingAdblock) return;
    togglingAdblock = true;
    try {
      const res = await fetch(`${CONTROL_API}/toggle-adblock`, { method: 'POST' });
      if (res.ok) {
        const data: DaemonStatus = await res.json();
        dpiEnabled = data.dpi_enabled;
        adblockEnabled = data.adblock_enabled;
        daemonConnected = true;
      }
    } catch (err) {
      console.error('Failed to toggle AdBlock:', err);
    } finally {
      togglingAdblock = false;
    }
  }

  async function createTab(url?: string) {
    try {
      await invoke('create_tab', { url: url ?? null });
    } catch (err) {
      console.error('create_tab failed:', err);
    }
  }

  async function switchTab(tabId: string) {
    try {
      await invoke('switch_tab', { tabId });
    } catch (err) {
      console.error('switch_tab failed:', err);
    }
  }

  async function closeTab(e: MouseEvent, tabId: string) {
    e.stopPropagation();
    try {
      await invoke('close_tab', { tabId });
    } catch (err) {
      console.error('close_tab failed:', err);
    }
  }

  async function handleNavigate(e: SubmitEvent) {
    e.preventDefault();
    const target = urlInput.trim();
    if (!target) return;
    urlFocused = false;
    try {
      await invoke('navigate_tab', { url: target, tabId: activeTab?.id ?? null });
    } catch (err) {
      console.error('navigate_tab failed:', err);
    }
  }

  async function goBack() {
    await invoke('go_back').catch(() => {});
  }

  async function goForward() {
    await invoke('go_forward').catch(() => {});
  }

  async function reloadTab() {
    await invoke('reload_tab').catch(() => {});
  }

  async function toggleSidebar() {
    sidebarOpen = !sidebarOpen;
    try {
      await invoke('resize_active_webview', { sidebarOpen });
    } catch (err) {
      console.error('resize_active_webview failed:', err);
    }
  }

  async function startDownload(
    url: string,
    format: 'mp4' | 'mp3',
    referer = '',
    cookie = '',
    title = ''
  ) {
    if (!url) return;
    if (!sidebarOpen) {
      await toggleSidebar();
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
      downloads = [
        {
          id: `err-${Date.now()}`,
          url,
          title: title || url,
          format,
          quality: selectedQuality,
          progress: 0,
          status: 'error',
          message: String(err),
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
    const targets =
      selectedStreamUrls.length > 0
        ? streams.filter((s) => selectedStreamUrls.includes(s.url))
        : streams;
    if (targets.length === 0) return;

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
    } catch (err) {
      console.error('enqueue_downloads failed:', err);
    }
  }

  async function pauseDownload(id: string) {
    await invoke('pause_download', { id }).catch((err) => console.error('pause failed:', err));
  }

  async function resumeDownload(id: string) {
    await invoke('resume_download', { id }).catch((err) => console.error('resume failed:', err));
  }

  async function cancelDownload(id: string) {
    await invoke('cancel_download', { id }).catch((err) => console.error('cancel failed:', err));
  }

  async function pickDownloadFolder() {
    try {
      const chosen = await invoke<string | null>('pick_download_folder');
      if (chosen) downloadFolder = chosen;
    } catch (err) {
      console.error('pick_download_folder failed:', err);
    }
  }

  async function openDownloadFolder(filePath?: string | null) {
    await invoke('open_download_folder', { filePath: filePath ?? null }).catch((err) =>
      console.error('open_download_folder failed:', err)
    );
  }

  async function deleteDownloadedFile(id: string) {
    try {
      downloads = await invoke<DownloadProgress[]>('delete_downloaded_file', { id });
    } catch (err) {
      console.error('delete_downloaded_file failed:', err);
    }
  }

  async function clearStreams() {
    selectedStreamUrls = [];
    await invoke('clear_streams').catch(() => {});
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    const key = e.key.toLowerCase();
    if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 't') {
      e.preventDefault();
      createTab();
    } else if (e.ctrlKey && !e.altKey && !e.shiftKey && key === 'w') {
      e.preventDefault();
      if (activeTab) {
        invoke('close_tab', { tabId: activeTab.id }).catch(() => {});
      }
    } else if (e.ctrlKey && key === 'tab') {
      e.preventDefault();
      invoke('handle_webview_shortcut', { action: 'next-tab' }).catch(() => {});
    } else if (e.key === 'F5') {
      e.preventDefault();
      reloadTab();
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
    window.addEventListener('keydown', handleWindowKeydown);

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
          downloads = [item, ...downloads].slice(0, 20);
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
    } catch {
      // Running outside Tauri preview
    }

    await fetchDaemonStatus();
    statusTimer = setInterval(fetchDaemonStatus, 3000);
  });

  onDestroy(() => {
    window.removeEventListener('keydown', handleWindowKeydown);
    if (statusTimer) clearInterval(statusTimer);
    for (const unlisten of unlisteners) {
      unlisten();
    }
  });
</script>

<!-- Main Shell: Top 84px Chrome + Collapsible 360px Right Sidebar (Zero HWND Airspace Overlap) -->
<div class="relative w-screen h-screen bg-slate-950 text-slate-100 overflow-hidden">
  <!-- Fixed 84px Top Browser Chrome -->
  <header class="w-full h-[84px] bg-slate-950 border-b border-slate-800/90 flex flex-col">
    <!-- Row 1 (38px): Brand + Tab Strip -->
    <div class="h-[38px] flex items-center gap-2 px-2.5 bg-slate-950 border-b border-slate-800/60">
      <!-- Brand Logo -->
      <div class="flex items-center gap-1.5 pr-2 border-r border-slate-800 shrink-0">
        <div
          class="w-5 h-5 rounded-full bg-gradient-to-br from-sky-400 to-indigo-500 flex items-center justify-center text-[11px] font-bold text-white shadow-sm"
        >
          S
        </div>
        <span class="text-xs font-semibold tracking-wide text-slate-200">Serna</span>
      </div>

      <!-- Scrollable Tabs -->
      <div class="flex-1 flex items-center gap-1 overflow-x-auto no-scrollbar">
        {#each tabs as tab (tab.id)}
          <div
            role="tab"
            tabindex="0"
            aria-selected={tab.active}
            onclick={() => switchTab(tab.id)}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') switchTab(tab.id);
            }}
            class="group flex items-center gap-1.5 h-[28px] max-w-[200px] min-w-[110px] px-2.5 rounded-md text-xs cursor-pointer transition-colors border shrink-0 {tab.active
              ? 'bg-slate-800/95 text-white border-sky-500/40 shadow-xs'
              : 'bg-slate-900/60 text-slate-400 border-transparent hover:bg-slate-800/60 hover:text-slate-200'}"
          >
            {#if tab.favicon}
              <img src={tab.favicon} alt="" class="w-3.5 h-3.5 rounded-xs shrink-0" />
            {:else}
              <span class="w-2 h-2 rounded-full bg-slate-600 shrink-0"></span>
            {/if}

            <span class="truncate flex-1">{tab.title || tab.url}</span>

            {#if tab.sleeping}
              <span
                title="Sleeping (RAM Saver)"
                class="text-[10px] px-1 py-0.2 rounded bg-amber-500/15 text-amber-300 font-medium shrink-0"
              >
                Zzz
              </span>
            {/if}

            <button
              type="button"
              aria-label="Close tab"
              onmousedown={(e) => e.stopPropagation()}
              onclick={(e) => closeTab(e, tab.id)}
              class="w-4 h-4 rounded flex items-center justify-center text-slate-400 hover:text-white hover:bg-slate-700/80 opacity-70 group-hover:opacity-100 shrink-0 cursor-pointer"
            >
              ×
            </button>
          </div>
        {/each}

        <button
          type="button"
          onclick={() => createTab()}
          title="New Tab (Ctrl+T)"
          class="w-7 h-7 rounded-md flex items-center justify-center text-slate-400 hover:text-white hover:bg-slate-800 transition-colors shrink-0 text-sm font-medium"
        >
          +
        </button>
      </div>
    </div>

    <!-- Row 2 (46px): Nav Controls + Omnibox + DPI/AdBlock Pills + Sidebar Toggle -->
    <div class="h-[46px] flex items-center gap-2 px-2.5 bg-slate-900/80">
      <!-- Navigation Controls -->
      <div class="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onclick={goBack}
          title="Back"
          class="w-7 h-7 rounded-md flex items-center justify-center text-slate-300 hover:text-white hover:bg-slate-800 transition-colors text-sm"
        >
          ←
        </button>
        <button
          type="button"
          onclick={goForward}
          title="Forward"
          class="w-7 h-7 rounded-md flex items-center justify-center text-slate-300 hover:text-white hover:bg-slate-800 transition-colors text-sm"
        >
          →
        </button>
        <button
          type="button"
          onclick={reloadTab}
          title="Reload (F5)"
          class="w-7 h-7 rounded-md flex items-center justify-center text-slate-300 hover:text-white hover:bg-slate-800 transition-colors text-sm"
        >
          ↻
        </button>
      </div>

      <!-- URL / Search Omnibox -->
      <form onsubmit={handleNavigate} class="flex-1 min-w-0">
        <div
          class="flex items-center h-[32px] px-3 rounded-lg bg-slate-950/90 border border-slate-700/80 focus-within:border-sky-500/80 transition-colors"
        >
          <span
            class="w-2 h-2 rounded-full mr-2 shrink-0 {daemonConnected
              ? 'bg-emerald-400'
              : 'bg-rose-500'}"
            title={daemonConnected ? 'Serna Proxy Active' : 'Daemon Offline'}
          ></span>
          <input
            type="text"
            bind:value={urlInput}
            onfocus={() => (urlFocused = true)}
            onblur={() => (urlFocused = false)}
            placeholder="Search DuckDuckGo or enter URL..."
            class="w-full bg-transparent text-xs text-slate-100 placeholder-slate-500 focus:outline-none"
          />
        </div>
      </form>

      <!-- DPI Shield Pill Toggle -->
      <button
        type="button"
        onclick={toggleDpi}
        disabled={togglingDpi}
        title="Zero-Restart DPI Shield (DoH + TLS SNI Fragmentation)"
        class="h-[30px] px-3 rounded-full text-xs font-semibold tracking-wide border transition-all flex items-center gap-1.5 shrink-0 cursor-pointer {dpiEnabled
          ? 'bg-emerald-500/20 text-emerald-300 border-emerald-500/60 hover:bg-emerald-500/30'
          : 'bg-slate-800/90 text-slate-400 border-slate-700 hover:text-slate-200 hover:bg-slate-800'}"
      >
        <span
          class="w-2 h-2 rounded-full {dpiEnabled
            ? 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.8)]'
            : 'bg-slate-500'}"
        ></span>
        DPI: {dpiEnabled ? 'ON' : 'OFF'}
      </button>

      <!-- AdBlock Pill Toggle -->
      <button
        type="button"
        onclick={toggleAdblock}
        disabled={togglingAdblock}
        title="Toggleable Network AdBlocker (Disable instantly on anti-adblock sites)"
        class="h-[30px] px-3 rounded-full text-xs font-semibold tracking-wide border transition-all flex items-center gap-1.5 shrink-0 cursor-pointer {adblockEnabled
          ? 'bg-sky-500/20 text-sky-300 border-sky-500/60 hover:bg-sky-500/30'
          : 'bg-slate-800/90 text-slate-400 border-slate-700 hover:text-slate-200 hover:bg-slate-800'}"
      >
        <span
          class="w-2 h-2 rounded-full {adblockEnabled
            ? 'bg-sky-400 shadow-[0_0_8px_rgba(56,189,248,0.8)]'
            : 'bg-slate-500'}"
        ></span>
        AdBlock: {adblockEnabled ? 'ON' : 'OFF'}
      </button>

      <!-- Smart Download & Sidebar Toggle -->
      <button
        type="button"
        onclick={toggleSidebar}
        title="Smart Media Downloader & Stream Sniffer"
        class="h-[30px] px-3 rounded-lg text-xs font-medium border transition-colors flex items-center gap-1.5 shrink-0 cursor-pointer {sidebarOpen
          ? 'bg-indigo-500/25 text-indigo-200 border-indigo-400/60'
          : 'bg-slate-800/90 text-slate-200 border-slate-700 hover:bg-slate-700/80'}"
      >
        <span>↓ Media</span>
        {#if streams.length > 0}
          <span
            class="px-1.5 py-0.2 rounded-full text-[10px] font-bold bg-indigo-500 text-white"
          >
            {streams.length}
          </span>
        {/if}
      </button>
    </div>
  </header>

  <!-- Main Content Area (WebView2 native HWND renders on the left; Sidebar occupies exact 360px right) -->
  <div class="relative w-full h-[calc(100vh-84px)] bg-slate-950">
    <!-- Subtle backdrop when no tab WebView is visible -->
    <div
      class="h-full flex items-center justify-center text-slate-600 text-xs select-none"
      style="margin-right: {sidebarOpen ? '360px' : '0px'};"
    >
      Serna Browser Engine Ready
    </div>

    <!-- Collapsible 360px Right Sidebar -->
    {#if sidebarOpen}
      <aside
        class="fixed top-[84px] right-0 bottom-0 w-[360px] bg-slate-900 border-l border-slate-800 flex flex-col overflow-hidden"
      >
        <!-- Sidebar Header -->
        <div
          class="px-4 py-3 border-b border-slate-800 flex items-center justify-between bg-slate-950/60"
        >
          <div>
            <h2 class="text-sm font-semibold text-slate-100">Smart Media & Streams</h2>
            <p class="text-[11px] text-slate-400">Bundled yt-dlp + ffmpeg via Serna Proxy</p>
          </div>
          <button
            type="button"
            onclick={toggleSidebar}
            class="w-7 h-7 rounded-md text-slate-400 hover:text-white hover:bg-slate-800 flex items-center justify-center"
            aria-label="Close sidebar"
          >
            ×
          </button>
        </div>

        <div class="flex-1 overflow-y-auto p-3.5 space-y-4">
          <!-- Download Folder & Explorer Access -->
          <section class="p-3 rounded-lg bg-slate-950/70 border border-slate-800 space-y-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Download Folder
              </span>
              <div class="flex items-center gap-1.5">
                <button
                  type="button"
                  onclick={() => openDownloadFolder()}
                  title="Open download folder in Explorer"
                  class="px-2 h-6 rounded bg-slate-800 hover:bg-slate-700 text-[11px] font-medium text-slate-200 transition-colors cursor-pointer"
                >
                  📁 Open
                </button>
                <button
                  type="button"
                  onclick={pickDownloadFolder}
                  title="Change download folder"
                  class="px-2 h-6 rounded bg-sky-600/80 hover:bg-sky-500 text-[11px] font-medium text-white transition-colors cursor-pointer"
                >
                  Change
                </button>
              </div>
            </div>
            <p
              class="text-[11px] font-mono text-slate-300 truncate bg-slate-900/90 px-2 py-1 rounded border border-slate-800/80"
              title={downloadFolder}
            >
              {downloadFolder || 'Downloads\\SernaBrowser'}
            </p>
          </section>

          <!-- Quality Selector (strictly inside sidebar, zero airspace overlap) -->
          <section class="p-3 rounded-lg bg-slate-950/70 border border-slate-800 space-y-2">
            <div class="flex items-center justify-between">
              <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Video Quality (MP4)
              </span>
              <span class="text-[10px] text-slate-500">Max 2 concurrent</span>
            </div>
            <div class="grid grid-cols-5 gap-1">
              {#each QUALITY_OPTIONS as q}
                <button
                  type="button"
                  onclick={() => (selectedQuality = q)}
                  class="h-7 rounded text-[11px] font-semibold transition-colors cursor-pointer border {selectedQuality ===
                  q
                    ? 'bg-sky-500/25 text-sky-200 border-sky-400/60'
                    : 'bg-slate-900 text-slate-400 border-slate-800 hover:text-slate-200 hover:bg-slate-800'}"
                >
                  {q === 'best' ? 'Best' : q}
                </button>
              {/each}
            </div>
          </section>

          <!-- Section 1: Active Tab Quick Download -->
          <section class="p-3 rounded-lg bg-slate-950/70 border border-slate-800 space-y-2.5">
            <div class="flex items-center justify-between">
              <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Active Page
              </span>
              <span class="text-[10px] text-sky-400">YouTube / Web</span>
            </div>
            <p class="text-xs text-slate-200 truncate" title={activeTab?.url ?? ''}>
              {activeTab?.title || activeTab?.url || 'No active tab'}
            </p>
            <div class="grid grid-cols-2 gap-2">
              <button
                type="button"
                disabled={!activeTab?.url}
                onclick={() =>
                  activeTab && startDownload(activeTab.url, 'mp4', '', '', activeTab.title)}
                class="h-8 rounded-md bg-sky-600 hover:bg-sky-500 disabled:opacity-40 text-xs font-semibold text-white transition-colors cursor-pointer"
              >
                Queue MP4 ({selectedQuality === 'best' ? 'Best' : selectedQuality})
              </button>
              <button
                type="button"
                disabled={!activeTab?.url}
                onclick={() =>
                  activeTab && startDownload(activeTab.url, 'mp3', '', '', activeTab.title)}
                class="h-8 rounded-md bg-indigo-600 hover:bg-indigo-500 disabled:opacity-40 text-xs font-semibold text-white transition-colors cursor-pointer"
              >
                Queue MP3
              </button>
            </div>
          </section>

          <!-- Section 2: Sniffed Streams (.m3u8 / .mpd / .mp4 / .webm + DOM videos) -->
          <section class="space-y-2">
            <div class="flex items-center justify-between">
              <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Sniffed Videos ({streams.length})
              </span>
              {#if streams.length > 0}
                <button
                  type="button"
                  onclick={clearStreams}
                  class="text-[11px] text-slate-400 hover:text-slate-200 cursor-pointer"
                >
                  Clear
                </button>
              {/if}
            </div>

            {#if streams.length > 1}
              <div class="grid grid-cols-2 gap-1.5">
                <button
                  type="button"
                  onclick={() => queueStreams('mp4')}
                  class="h-7 rounded-md bg-sky-600/80 hover:bg-sky-500 text-[11px] font-semibold text-white transition-colors cursor-pointer"
                >
                  + Queue {selectedStreamUrls.length > 0
                    ? `Selected (${selectedStreamUrls.length})`
                    : `All (${streams.length})`} MP4
                </button>
                <button
                  type="button"
                  onclick={() => queueStreams('mp3')}
                  class="h-7 rounded-md bg-indigo-600/80 hover:bg-indigo-500 text-[11px] font-semibold text-white transition-colors cursor-pointer"
                >
                  + Queue {selectedStreamUrls.length > 0
                    ? `Selected (${selectedStreamUrls.length})`
                    : `All (${streams.length})`} MP3
                </button>
              </div>
            {/if}

            {#if streams.length === 0}
              <div
                class="p-3 rounded-lg border border-dashed border-slate-800 text-center text-xs text-slate-500"
              >
                Play or load videos to auto-detect .m3u8, .mpd, .mp4, or .webm streams.
              </div>
            {:else}
              <div class="space-y-2">
                {#each streams as stream (stream.url)}
                  <div class="p-2.5 rounded-lg bg-slate-950/70 border border-slate-800 space-y-2">
                    <div class="flex items-center gap-1.5">
                      <input
                        type="checkbox"
                        checked={selectedStreamUrls.includes(stream.url)}
                        onchange={() => toggleStreamSelection(stream.url)}
                        class="accent-sky-500 cursor-pointer shrink-0"
                        aria-label="Select stream for batch queue"
                      />
                      <span
                        class="px-1.5 py-0.5 rounded text-[10px] font-bold uppercase bg-emerald-500/20 text-emerald-300 shrink-0"
                      >
                        {stream.kind}
                      </span>
                      <span class="text-xs text-slate-200 truncate" title={stream.url}>
                        {stream.page_title || shortUrl(stream.url)}
                      </span>
                    </div>
                    <div class="flex items-center gap-1.5">
                      <button
                        type="button"
                        onclick={() =>
                          startDownload(
                            stream.url,
                            'mp4',
                            stream.referer,
                            stream.cookie,
                            stream.page_title
                          )}
                        class="flex-1 h-7 rounded bg-slate-800 hover:bg-sky-600 text-[11px] font-medium text-slate-200 hover:text-white transition-colors cursor-pointer"
                      >
                        + Queue MP4
                      </button>
                      <button
                        type="button"
                        onclick={() =>
                          startDownload(
                            stream.url,
                            'mp3',
                            stream.referer,
                            stream.cookie,
                            stream.page_title
                          )}
                        class="flex-1 h-7 rounded bg-slate-800 hover:bg-indigo-600 text-[11px] font-medium text-slate-200 hover:text-white transition-colors cursor-pointer"
                      >
                        + Queue MP3
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>

          <!-- Section 3: Active Downloads Queue, Pause/Resume & Cancel -->
          <section class="space-y-2">
            <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              Download Queue ({downloads.length})
            </span>

            {#if downloads.length === 0}
              <div
                class="p-3 rounded-lg border border-dashed border-slate-800 text-center text-xs text-slate-500"
              >
                No downloads in queue yet.
              </div>
            {:else}
              <div class="space-y-2">
                {#each downloads as dl (dl.id)}
                  <div class="p-2.5 rounded-lg bg-slate-950/70 border border-slate-800 space-y-1.5">
                    <div class="flex items-center justify-between gap-2">
                      <span class="text-xs text-slate-200 truncate" title={dl.url}>
                        {dl.title || shortUrl(dl.url)}
                      </span>
                      <span
                        class="text-[10px] font-bold uppercase px-1.5 py-0.5 rounded shrink-0 {dl.status ===
                        'completed'
                          ? 'bg-emerald-500/20 text-emerald-300'
                          : dl.status === 'error' || dl.status === 'cancelled'
                            ? 'bg-rose-500/20 text-rose-300'
                            : dl.status === 'paused' || dl.status === 'queued'
                              ? 'bg-amber-500/20 text-amber-300'
                              : 'bg-sky-500/20 text-sky-300'}"
                      >
                        {dl.format} · {dl.quality} · {dl.status === 'queued'
                          ? 'QUEUED'
                          : dl.status === 'paused'
                            ? 'PAUSED'
                            : dl.status === 'cancelled'
                              ? 'CANCELLED'
                              : `${Math.round(dl.progress)}%`}
                      </span>
                    </div>

                    <div class="w-full h-1.5 rounded-full bg-slate-800 overflow-hidden">
                      <div
                        class="h-full transition-all duration-200 {dl.status === 'completed'
                          ? 'bg-emerald-400'
                          : dl.status === 'error' || dl.status === 'cancelled'
                            ? 'bg-rose-500'
                            : dl.status === 'paused'
                              ? 'bg-amber-400'
                              : 'bg-sky-400'}"
                        style="width: {dl.progress}%;"
                      ></div>
                    </div>

                    <div class="flex items-center justify-between gap-2">
                      <p class="text-[10px] text-slate-400 truncate flex-1" title={dl.message}>
                        {dl.message}
                      </p>

                      {#if dl.status === 'downloading' || dl.status === 'starting' || dl.status === 'processing' || dl.status === 'queued'}
                        <div class="flex items-center gap-1 shrink-0">
                          <button
                            type="button"
                            onclick={() => pauseDownload(dl.id)}
                            title="Pause download"
                            class="px-2 h-6 rounded bg-amber-500/20 hover:bg-amber-500/35 text-amber-200 text-[10px] font-semibold cursor-pointer"
                          >
                            ⏸ Pause
                          </button>
                          <button
                            type="button"
                            onclick={() => cancelDownload(dl.id)}
                            title="Cancel download"
                            class="px-2 h-6 rounded bg-rose-500/20 hover:bg-rose-500/35 text-rose-200 text-[10px] font-semibold cursor-pointer"
                          >
                            ✕ Cancel
                          </button>
                        </div>
                      {:else if dl.status === 'paused' || dl.status === 'error'}
                        <div class="flex items-center gap-1 shrink-0">
                          <button
                            type="button"
                            onclick={() => resumeDownload(dl.id)}
                            title="Resume download"
                            class="px-2 h-6 rounded bg-emerald-500/20 hover:bg-emerald-500/35 text-emerald-200 text-[10px] font-semibold cursor-pointer"
                          >
                            ▶ Resume
                          </button>
                          <button
                            type="button"
                            onclick={() => cancelDownload(dl.id)}
                            title="Cancel download"
                            class="px-2 h-6 rounded bg-rose-500/20 hover:bg-rose-500/35 text-rose-200 text-[10px] font-semibold cursor-pointer"
                          >
                            ✕ Cancel
                          </button>
                        </div>
                      {:else if dl.status === 'completed' || dl.status === 'cancelled'}
                        <div class="flex items-center gap-1 shrink-0">
                          {#if dl.status === 'completed'}
                            <button
                              type="button"
                              onclick={() => openDownloadFolder(dl.file_path)}
                              title="Show file in Explorer"
                              class="px-2 h-6 rounded bg-slate-800 hover:bg-slate-700 text-slate-200 text-[10px] font-semibold cursor-pointer"
                            >
                              📁 Show
                            </button>
                          {/if}
                          <button
                            type="button"
                            onclick={() => deleteDownloadedFile(dl.id)}
                            title={dl.file_path
                              ? 'Delete file from disk and list'
                              : 'Remove from list'}
                            class="px-2 h-6 rounded bg-rose-500/20 hover:bg-rose-500/35 text-rose-200 text-[10px] font-semibold cursor-pointer"
                          >
                            🗑 Delete
                          </button>
                        </div>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>
        </div>

        <!-- Daemon & MCP Status Footer -->
        <div
          class="px-3.5 py-2.5 border-t border-slate-800 bg-slate-950/80 text-[11px] text-slate-400 space-y-1"
        >
          <div class="flex items-center justify-between">
            <span>SOCKS5 Proxy</span>
            <span class="font-mono text-slate-300">127.0.0.1:10808</span>
          </div>
          <div class="flex items-center justify-between">
            <span>MCP SSE Server</span>
            <span class="font-mono text-slate-300">127.0.0.1:10810/sse</span>
          </div>
          <div class="flex items-center justify-between">
            <span>Blocked Domains</span>
            <span class="font-mono text-sky-300">{blockedDomainsCount.toLocaleString()}</span>
          </div>
        </div>
      </aside>
    {/if}
  </div>
</div>
