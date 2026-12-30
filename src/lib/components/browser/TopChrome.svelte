<script lang="ts">
  import {
    ArrowLeft,
    ArrowRight,
    RotateCw,
    Plus,
    X,
    Minus,
    Square,
    Copy,
    Search,
    History,
    Lock,
    Download,
    Settings,
    Globe,
    Moon,
    Star
  } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { Badge } from '$lib/components/ui/badge';
  import { Input } from '$lib/components/ui/input';
  import type { Dictionary, Locale } from '$lib/i18n';
  import type { HistoryStatus, TabInfo } from './types';

  interface Props {
    t: Dictionary;
    locale: Locale;
    tabs: TabInfo[];
    activeTab: TabInfo | null;
    isStartPage: boolean;
    isMaximized: boolean;
    urlInput: string;
    urlFocused: boolean;
    urlInputEl: HTMLInputElement | null;
    daemonConnected: boolean;
    daemonChecking: boolean;
    dpiEnabled: boolean;
    adblockEnabled: boolean;
    togglingDpi: boolean;
    togglingAdblock: boolean;
    sidebarOpen: boolean;
    sidebarPanel: 'media' | 'history' | 'settings';
    historyStatus: HistoryStatus;
    streamsCount: number;
    activeDownloadCount: number;
    updateAvailable: boolean;
    searchPlaceholder: string;
    isBookmarked: boolean;
    tabError: string;
    onClearTabError: () => void;
    onToggleBookmark: () => void;
    onSwitchTab: (tabId: string) => void;
    onTabKeydown: (e: KeyboardEvent, idx: number) => void;
    onCloseTab: (e: MouseEvent, tabId: string) => void;
    onCreateTab: () => void;
    onToggleLocale: () => void;
    onGoBack: () => void;
    onGoForward: () => void;
    onReloadTab: () => void;
    onNavigate: (e: SubmitEvent) => void;
    onRetryDaemon: () => void;
    onDpiSwitchChange: (nextChecked: boolean) => void;
    onAdblockSwitchChange: (nextChecked: boolean) => void;
    onToggleSidebar: (panel: 'media' | 'history' | 'settings') => void;
    onMinimize: () => void;
    onToggleMaximize: () => void;
    onCloseWindow: () => void;
  }

  let {
    t,
    locale,
    tabs,
    activeTab,
    isStartPage,
    isMaximized,
    urlInput = $bindable(),
    urlFocused = $bindable(),
    urlInputEl = $bindable(),
    daemonConnected,
    daemonChecking,
    dpiEnabled,
    adblockEnabled,
    togglingDpi,
    togglingAdblock,
    sidebarOpen,
    sidebarPanel,
    historyStatus,
    streamsCount,
    activeDownloadCount,
    updateAvailable,
    searchPlaceholder,
    isBookmarked,
    tabError,
    onClearTabError,
    onToggleBookmark,
    onSwitchTab,
    onTabKeydown,
    onCloseTab,
    onCreateTab,
    onToggleLocale,
    onGoBack,
    onGoForward,
    onReloadTab,
    onNavigate,
    onRetryDaemon,
    onDpiSwitchChange,
    onAdblockSwitchChange,
    onToggleSidebar,
    onMinimize,
    onToggleMaximize,
    onCloseWindow
  }: Props = $props();

  let dockClass = $derived(
    isStartPage
      ? 'bg-zinc-950/60 border border-white/[0.14]'
      : 'bg-white/[0.05] border border-white/[0.09]'
  );

  let mediaBadgeCount = $derived(streamsCount + activeDownloadCount);
</script>

<!-- Serna Aura Chrome: Strict 76px Frameless Frosted Top Bar -->
<header
  class="w-full h-[76px] flex flex-col select-none transition-colors duration-200 {isStartPage
    ? 'bg-zinc-950/72 backdrop-blur-xl border-b border-white/[0.11]'
    : 'bg-[#0b0d12] border-b border-white/[0.08]'}"
>
  <!-- Row 1 (34px): Crisp Glass Tabs + Drag Region + Native-feel Window Controls -->
  <div data-tauri-drag-region class="h-[34px] flex items-center pl-2.5 pr-0">
    <div
      role="tablist"
      aria-label={t.tabListLabel}
      data-tauri-drag-region
      class="flex-1 min-w-0 flex items-center gap-1 overflow-x-auto no-scrollbar pr-2 h-full"
    >
      {#each tabs as tab, idx (tab.id)}
        <div
          data-browser-tab
          role="tab"
          tabindex={tab.active ? 0 : -1}
          aria-selected={tab.active}
          title={tab.title || tab.url}
          onclick={() => onSwitchTab(tab.id)}
          onkeydown={(e) => onTabKeydown(e, idx)}
          class="group relative flex items-center gap-1.5 h-[26px] max-w-[205px] min-w-[120px] pl-2.5 pr-1.5 rounded-lg text-xs cursor-pointer transition-all duration-150 border shrink-0 {tab.active
            ? isStartPage
              ? 'bg-white/[0.14] text-white border-white/[0.2] shadow-[0_2px_10px_-2px_rgba(0,0,0,0.45)]'
              : 'bg-white/[0.11] text-white border-white/[0.14]'
            : isStartPage
              ? 'bg-white/[0.04] text-zinc-200/90 border-transparent hover:bg-white/[0.1] hover:text-white'
              : 'bg-transparent text-zinc-300/80 border-transparent hover:bg-white/[0.08] hover:text-white'}"
        >
          {#if tab.favicon}
            <img src={tab.favicon} alt="" width="14" height="14" class="w-3.5 h-3.5 rounded-xs shrink-0" />
          {:else if tab.url === 'serna://newtab'}
            <img src="/serna-icon.png" alt="" width="14" height="14" class="w-3.5 h-3.5 rounded-xs shrink-0" />
          {:else}
            <Globe class="size-3.5 {tab.active ? 'text-sky-300' : 'text-zinc-400'} shrink-0" aria-hidden="true" />
          {/if}

          <span class="truncate flex-1 font-medium">{tab.title || tab.url}</span>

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
            onclick={(e) => onCloseTab(e, tab.id)}
            class="size-5 rounded-md text-zinc-400 hover:text-white hover:bg-white/15 transition-opacity {tab.active
              ? 'opacity-80 hover:opacity-100'
              : 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100'}"
          >
            <X class="size-3" aria-hidden="true" />
          </Button>

          {#if tab.active}
            <span
              class="pointer-events-none absolute bottom-0 left-3 right-3 h-[2px] rounded-full bg-gradient-to-r from-transparent via-sky-400 to-transparent"
              aria-hidden="true"
            ></span>
          {/if}
        </div>
      {/each}

      <Button
        variant="ghost"
        size="icon"
        onclick={onCreateTab}
        title={t.newTab}
        aria-label={t.newTab}
        class="size-[26px] rounded-lg shrink-0 text-zinc-200/80 hover:bg-white/12 hover:text-white transition-colors"
      >
        <Plus class="size-3.5" aria-hidden="true" />
      </Button>

      <!-- Draggable empty titlebar area -->
      <div
        data-tauri-drag-region
        ondblclick={onToggleMaximize}
        class="flex-1 min-w-[40px] h-full"
        aria-hidden="true"
      ></div>
    </div>

    <!-- Inline Tab Error Pill -->
    {#if tabError}
      <div
        role="alert"
        title={tabError}
        class="flex items-center gap-1.5 h-6 max-w-[230px] px-2.5 mr-2 rounded-md bg-rose-500/25 border border-rose-400/50 text-[11px] text-rose-100 shrink-0"
      >
        <span class="truncate">{tabError}</span>
        <button
          type="button"
          onclick={onClearTabError}
          aria-label={t.closeSidebar}
          class="text-rose-200 hover:text-white cursor-pointer shrink-0"
        >
          <X class="size-3" aria-hidden="true" />
        </button>
      </div>
    {/if}

    <!-- Clean Native-Style Windows 11 Window Controls (flush top-right, no bubble border) -->
    <div class="flex items-center h-full shrink-0">
      <button
        type="button"
        onclick={onMinimize}
        title="Minimize"
        aria-label="Minimize"
        class="w-11 h-full inline-flex items-center justify-center text-zinc-200/85 hover:bg-white/12 hover:text-white transition-colors cursor-pointer"
      >
        <Minus class="size-3.5" aria-hidden="true" />
      </button>
      <button
        type="button"
        onclick={onToggleMaximize}
        title={isMaximized ? 'Restore' : 'Maximize'}
        aria-label={isMaximized ? 'Restore' : 'Maximize'}
        class="w-11 h-full inline-flex items-center justify-center text-zinc-200/85 hover:bg-white/12 hover:text-white transition-colors cursor-pointer"
      >
        {#if isMaximized}
          <Copy class="size-3" aria-hidden="true" />
        {:else}
          <Square class="size-3" aria-hidden="true" />
        {/if}
      </button>
      <button
        type="button"
        onclick={onCloseWindow}
        title="Close"
        aria-label="Close"
        class="w-11 h-full inline-flex items-center justify-center text-zinc-200/85 hover:bg-[#e81123] hover:text-white transition-colors cursor-pointer"
      >
        <X class="size-3.5" aria-hidden="true" />
      </button>
    </div>
  </div>

  <!-- Row 2 (42px): Balanced Full-Width Toolbar (Nav | Fluid Glass Omnibox | Unified Shield + Tools Dock) -->
  <div class="h-[42px] px-2.5 flex items-center gap-2">
    <!-- Navigation Controls -->
    <div class="flex items-center gap-0.5 shrink-0">
      <Button
        variant="ghost"
        size="icon"
        onclick={onGoBack}
        disabled={!activeTab}
        title={t.back}
        aria-label={t.back}
        class="size-7 rounded-lg text-zinc-200/85 hover:bg-white/12 hover:text-white"
      >
        <ArrowLeft class="size-4" aria-hidden="true" />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        onclick={onGoForward}
        disabled={!activeTab}
        title={t.forward}
        aria-label={t.forward}
        class="size-7 rounded-lg text-zinc-200/85 hover:bg-white/12 hover:text-white"
      >
        <ArrowRight class="size-4" aria-hidden="true" />
      </Button>
      <Button
        variant="ghost"
        size="icon"
        onclick={onReloadTab}
        disabled={!activeTab}
        title={t.reload}
        aria-label={t.reload}
        class="size-7 rounded-lg text-zinc-200/85 hover:bg-white/12 hover:text-white"
      >
        <RotateCw class="size-3.5" aria-hidden="true" />
      </Button>
    </div>

    <!-- Fluid Glass Omnibox (no awkward side gaps) -->
    <form onsubmit={onNavigate} class="flex-1 min-w-[160px]">
      <div class="relative flex items-center">
        <Search
          class="pointer-events-none absolute left-3 z-10 size-3.5 {isStartPage ? 'text-sky-300/85' : 'text-zinc-400'}"
          aria-hidden="true"
        />
        <Input
          bind:ref={urlInputEl}
          type="text"
          bind:value={urlInput}
          onfocus={() => (urlFocused = true)}
          onblur={() => (urlFocused = false)}
          aria-label={t.addressBarLabel}
          placeholder={searchPlaceholder}
          class="h-8 rounded-lg pl-9 {!daemonConnected ? 'pr-32' : 'pr-16'} text-xs text-zinc-100 placeholder:text-zinc-300/70 transition-colors {isStartPage
            ? 'bg-zinc-950/50 border-white/[0.13] hover:bg-zinc-950/60 focus-visible:bg-zinc-950/75 focus-visible:border-sky-400/75 focus-visible:ring-sky-400/25'
            : 'bg-white/[0.06] border-white/[0.09] hover:bg-white/[0.09] focus-visible:bg-black/55 focus-visible:border-sky-400/75 focus-visible:ring-sky-400/25'}"
        />
        <div class="absolute right-1.5 z-10 flex items-center gap-1">
          {#if !urlFocused && !urlInput && daemonConnected}
            <kbd
              class="pointer-events-none hidden sm:inline-flex items-center px-1.5 h-5 rounded-md bg-white/[0.08] text-[10px] font-mono text-zinc-300/75 mr-0.5"
            >
              Ctrl+L
            </kbd>
          {/if}
          {#if activeTab?.url && activeTab.url !== 'serna://newtab'}
            <Button
              variant="ghost"
              size="icon-sm"
              onclick={onToggleBookmark}
              title={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
              aria-label={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
              class="size-6 rounded-md {isBookmarked
                ? 'text-amber-400 hover:text-amber-300 hover:bg-amber-400/15'
                : 'text-zinc-300 hover:text-white hover:bg-white/12'}"
            >
              <Star class="size-3.5 {isBookmarked ? 'fill-amber-400' : ''}" aria-hidden="true" />
            </Button>
          {/if}
          {#if !daemonConnected}
            <Button
              variant="destructive"
              size="sm"
              onclick={onRetryDaemon}
              disabled={daemonChecking}
              title={t.proxyOffline}
              class="h-6 px-2.5 rounded-md text-[10px] font-semibold bg-rose-500/30 text-rose-100 border border-rose-400/50 hover:bg-rose-500/45 shrink-0"
            >
              {daemonChecking ? t.stateUpdating : t.retryConnection}
            </Button>
          {/if}
        </div>
      </div>
    </form>

    <!-- Right Controls: Segmented Shield Dock + Compact Icon Tools -->
    <div class="flex items-center gap-1.5 shrink-0">
      <div class="h-8 p-0.5 rounded-lg inline-flex items-center gap-0.5 {dockClass}">
        <button
          type="button"
          role="switch"
          aria-checked={daemonConnected && dpiEnabled}
          aria-label={t.dpiLabel}
          title={daemonConnected ? t.dpiTitle : t.daemonOfflineBanner}
          disabled={togglingDpi || !daemonConnected}
          onclick={() => onDpiSwitchChange(!dpiEnabled)}
          class="inline-flex items-center gap-1.5 h-7 px-2.5 rounded-md text-[11px] font-medium border transition-all duration-150 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed {daemonConnected && dpiEnabled
            ? 'bg-emerald-500/24 border-emerald-400/40 text-emerald-100 hover:bg-emerald-500/32'
            : 'bg-transparent border-transparent text-zinc-300 hover:bg-white/10 hover:text-white'}"
        >
          <span
            class="size-1.5 rounded-full transition-colors {daemonConnected && dpiEnabled
              ? 'bg-emerald-400'
              : 'bg-zinc-500'}"
            aria-hidden="true"
          ></span>
          <span>DPI</span>
        </button>

        <button
          type="button"
          role="switch"
          aria-checked={daemonConnected && adblockEnabled}
          aria-label={t.adblockLabel}
          title={daemonConnected ? t.adblockTitle : t.daemonOfflineBanner}
          disabled={togglingAdblock || !daemonConnected}
          onclick={() => onAdblockSwitchChange(!adblockEnabled)}
          class="inline-flex items-center gap-1.5 h-7 px-2.5 rounded-md text-[11px] font-medium border transition-all duration-150 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed {daemonConnected && adblockEnabled
            ? 'bg-sky-500/24 border-sky-400/40 text-sky-100 hover:bg-sky-500/32'
            : 'bg-transparent border-transparent text-zinc-300 hover:bg-white/10 hover:text-white'}"
        >
          <span
            class="size-1.5 rounded-full transition-colors {daemonConnected && adblockEnabled
              ? 'bg-sky-400'
              : 'bg-zinc-500'}"
            aria-hidden="true"
          ></span>
          <span>{t.adblockLabel}</span>
        </button>
      </div>

      <div class="h-8 px-1 rounded-lg inline-flex items-center gap-0.5 {dockClass}">
        <Button
          variant="ghost"
          size="icon"
          onclick={() => onToggleSidebar('history')}
          aria-expanded={sidebarOpen && sidebarPanel === 'history'}
          aria-controls="serna-sidebar"
          title={t.historyBtnTitle}
          aria-label={t.historyBtn}
          class="size-6 rounded-md transition-colors {sidebarOpen && sidebarPanel === 'history'
            ? 'bg-sky-400/25 text-sky-100 hover:bg-sky-400/35'
            : 'text-zinc-200 hover:bg-white/15 hover:text-white'}"
        >
          {#if historyStatus.locked}
            <Lock class="size-3.5" aria-hidden="true" />
          {:else}
            <History class="size-3.5" aria-hidden="true" />
          {/if}
        </Button>

        <Button
          variant="ghost"
          size="icon"
          onclick={() => onToggleSidebar('media')}
          aria-expanded={sidebarOpen && sidebarPanel === 'media'}
          aria-controls="serna-sidebar"
          title={t.mediaBtnTitle}
          aria-label={t.mediaBtn}
          class="relative size-6 rounded-md transition-colors {sidebarOpen && sidebarPanel === 'media'
            ? 'bg-sky-400/25 text-sky-100 hover:bg-sky-400/35'
            : 'text-zinc-200 hover:bg-white/15 hover:text-white'}"
        >
          <Download class="size-3.5" aria-hidden="true" />
          {#if mediaBadgeCount > 0}
            <span
              class="absolute -top-0.5 -right-0.5 min-w-[14px] h-3.5 px-1 rounded-full bg-sky-400 text-sky-950 text-[9px] font-bold inline-flex items-center justify-center tabular-nums leading-none"
            >
              {mediaBadgeCount}
            </span>
          {/if}
        </Button>

        <Button
          variant="ghost"
          size="icon"
          onclick={() => onToggleSidebar('settings')}
          aria-expanded={sidebarOpen && sidebarPanel === 'settings'}
          aria-controls="serna-sidebar"
          title={t.settingsBtnTitle}
          aria-label={t.settingsBtn}
          class="relative size-6 rounded-md transition-colors {sidebarOpen && sidebarPanel === 'settings'
            ? 'bg-sky-400/25 text-sky-100 hover:bg-sky-400/35'
            : 'text-zinc-200 hover:bg-white/15 hover:text-white'}"
        >
          <Settings class="size-3.5" aria-hidden="true" />
          {#if updateAvailable}
            <span
              class="absolute top-0.5 right-0.5 size-1.5 rounded-full bg-sky-400 shadow-[0_0_6px_#38bdf8]"
              aria-hidden="true"
            ></span>
          {/if}
        </Button>

        <button
          type="button"
          onclick={onToggleLocale}
          title={t.languageSwitchLabel}
          aria-label={t.languageSwitchLabel}
          class="h-6 px-1.5 rounded-md text-[10px] font-semibold tracking-wider text-zinc-200 hover:bg-white/15 hover:text-white transition-colors cursor-pointer"
        >
          {locale === 'tr' ? 'TR' : 'EN'}
        </button>
      </div>
    </div>
  </div>
</header>
