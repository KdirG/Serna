<script lang="ts">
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
    Download,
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
    sidebarPanel: 'media' | 'history';
    historyStatus: HistoryStatus;
    streamsCount: number;
    activeDownloadCount: number;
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
    onToggleSidebar: (panel: 'media' | 'history') => void;
  }

  let {
    t,
    locale,
    tabs,
    activeTab,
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
    onToggleSidebar
  }: Props = $props();
</script>

<!-- Strict 80px Top Browser Chrome (36px Tab Row + 44px Control Row, ZERO floating popovers/dropdowns) -->
<header class="w-full h-[80px] bg-transparent border-b border-white/10 flex flex-col select-none">
  <!-- Row 1 (36px): Tab Strip + TR/EN Toggle -->
  <div class="h-[36px] flex items-center gap-2 px-2 bg-zinc-950/30 border-b border-white/[0.07]">
    <!-- Scrollable Tablist -->
    <div
      role="tablist"
      aria-label={t.tabListLabel}
      class="flex-1 min-w-0 flex items-center gap-1 overflow-x-auto no-scrollbar pr-1"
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
          class="group relative flex items-center gap-1.5 h-[26px] max-w-[215px] min-w-[120px] pl-2.5 pr-1.5 rounded-lg text-xs cursor-pointer transition-all duration-150 border shrink-0 {tab.active
            ? 'bg-white/[0.13] text-zinc-50 border-white/[0.16] shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]'
            : 'bg-transparent text-zinc-400 border-transparent hover:bg-white/[0.06] hover:text-zinc-100'}"
        >
          {#if tab.favicon}
            <img src={tab.favicon} alt="" width="14" height="14" class="w-3.5 h-3.5 rounded-xs shrink-0" />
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
            class="size-5 rounded-md text-zinc-400 hover:text-zinc-50 hover:bg-white/15 transition-opacity {tab.active
              ? 'opacity-80 hover:opacity-100'
              : 'opacity-0 group-hover:opacity-100 focus-visible:opacity-100'}"
          >
            <X class="size-3" aria-hidden="true" />
          </Button>
        </div>
      {/each}

      <Button
        variant="ghost"
        size="icon"
        onclick={onCreateTab}
        title={t.newTab}
        aria-label={t.newTab}
        class="size-6 rounded-full text-zinc-300 hover:text-zinc-50 hover:bg-white/10 shrink-0"
      >
        <Plus class="size-3.5" aria-hidden="true" />
      </Button>
    </div>

    <!-- Inline Tab Error Pill (rendered inside 80px top chrome so WebView2 HWND never covers it) -->
    {#if tabError}
      <div
        role="alert"
        title={tabError}
        class="flex items-center gap-1.5 h-6 max-w-[240px] px-2.5 rounded-full bg-rose-500/20 border border-rose-400/50 text-[11px] text-rose-100 shrink-0"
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

    <!-- Bilingual TR / EN Switcher -->
    <Button
      variant="ghost"
      size="sm"
      onclick={onToggleLocale}
      title={t.languageSwitchLabel}
      aria-label={t.languageSwitchLabel}
      class="h-6 px-2.5 rounded-full text-[10px] font-semibold tracking-wider bg-white/[0.05] border border-white/10 text-zinc-200 hover:bg-white/12 hover:text-white"
    >
      {locale === 'tr' ? 'TR' : 'EN'}
    </Button>
  </div>

  <!-- Row 2 (44px): Nav Buttons + Pill Omnibox + Tactile Shield Pills + Sidebar Triggers -->
  <div class="h-[44px] flex items-center gap-2 px-2.5 bg-zinc-900/45">
    <!-- Navigation Controls -->
    <div class="flex items-center gap-0.5 shrink-0">
      <Button
        variant="ghost"
        size="icon"
        onclick={onGoBack}
        disabled={!activeTab}
        title={t.back}
        aria-label={t.back}
        class="size-7 rounded-full text-zinc-300 hover:bg-white/10 hover:text-zinc-50"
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
        class="size-7 rounded-full text-zinc-300 hover:bg-white/10 hover:text-zinc-50"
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
        class="size-7 rounded-full text-zinc-300 hover:bg-white/10 hover:text-zinc-50"
      >
        <RotateCw class="size-3.5" aria-hidden="true" />
      </Button>
    </div>

    <!-- Centered Pill URL / Search Omnibox -->
    <form onsubmit={onNavigate} class="flex-1 min-w-[130px]">
      <div class="relative flex items-center">
        <span
          role="status"
          aria-label={daemonConnected ? t.proxyOnline : t.proxyOffline}
          title={daemonConnected ? t.proxyOnline : t.proxyOffline}
          class="pointer-events-none absolute left-3 size-2 rounded-full transition-colors {daemonConnected
            ? 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.75)]'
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
          class="h-8 rounded-full bg-black/35 border-white/[0.11] pl-7.5 {!daemonConnected ? 'pr-36' : 'pr-9'} text-xs text-zinc-100 placeholder:text-zinc-400 hover:bg-black/45 focus-visible:bg-black/55 focus-visible:border-sky-400/75 focus-visible:ring-sky-400/25 transition-colors"
        />
        <div class="absolute right-1.5 flex items-center gap-1">
          {#if activeTab?.url && activeTab.url !== 'serna://newtab'}
            <Button
              variant="ghost"
              size="icon-sm"
              onclick={onToggleBookmark}
              title={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
              aria-label={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
              class="size-6 rounded-full {isBookmarked
                ? 'text-amber-400 hover:text-amber-300 hover:bg-amber-400/15'
                : 'text-zinc-400 hover:text-zinc-100 hover:bg-white/10'}"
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
              class="h-6 px-2.5 rounded-full text-[10px] font-semibold bg-rose-500/20 text-rose-200 border border-rose-400/50 hover:bg-rose-500/35 shrink-0"
            >
              {daemonChecking ? t.stateUpdating : t.retryConnection}
            </Button>
          {/if}
        </div>
      </div>
    </form>

    <!-- Compact Tactile Shield Pill Toggles -->
    <div class="flex items-center gap-1.5 shrink-0">
      <button
        type="button"
        role="switch"
        aria-checked={daemonConnected && dpiEnabled}
        aria-label={t.dpiLabel}
        title={daemonConnected ? t.dpiTitle : t.daemonOfflineBanner}
        disabled={togglingDpi || !daemonConnected}
        onclick={() => onDpiSwitchChange(!dpiEnabled)}
        class="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-full text-[11px] font-medium border transition-all duration-150 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed {daemonConnected && dpiEnabled
          ? 'bg-emerald-500/18 border-emerald-400/45 text-emerald-100 hover:bg-emerald-500/25 shadow-[inset_0_1px_0_rgba(167,243,208,0.18)]'
          : 'bg-white/[0.04] border-white/[0.1] text-zinc-300 hover:bg-white/[0.09] hover:text-zinc-100'}"
      >
        <span
          class="size-1.5 rounded-full transition-colors {daemonConnected && dpiEnabled
            ? 'bg-emerald-400'
            : 'bg-zinc-500'}"
          aria-hidden="true"
        ></span>
        {#if daemonConnected && dpiEnabled}
          <Shield class="size-3.5 text-emerald-300" aria-hidden="true" />
        {:else}
          <ShieldOff class="size-3.5 text-zinc-400" aria-hidden="true" />
        {/if}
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
        class="inline-flex items-center gap-1.5 h-8 px-2.5 rounded-full text-[11px] font-medium border transition-all duration-150 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed {daemonConnected && adblockEnabled
          ? 'bg-sky-500/18 border-sky-400/45 text-sky-100 hover:bg-sky-500/25 shadow-[inset_0_1px_0_rgba(186,230,253,0.18)]'
          : 'bg-white/[0.04] border-white/[0.1] text-zinc-300 hover:bg-white/[0.09] hover:text-zinc-100'}"
      >
        <span
          class="size-1.5 rounded-full transition-colors {daemonConnected && adblockEnabled
            ? 'bg-sky-400'
            : 'bg-zinc-500'}"
          aria-hidden="true"
        ></span>
        <Ban class="size-3.5 {daemonConnected && adblockEnabled ? 'text-sky-300' : 'text-zinc-400'}" aria-hidden="true" />
        <span>{t.adblockLabel}</span>
      </button>
    </div>

    <div class="w-px h-4 bg-white/12 shrink-0" aria-hidden="true"></div>

    <!-- Sidebar Drawer Triggers -->
    <div class="flex items-center gap-1 shrink-0">
      <Button
        variant="ghost"
        size="sm"
        onclick={() => onToggleSidebar('history')}
        aria-expanded={sidebarOpen && sidebarPanel === 'history'}
        aria-controls="serna-sidebar"
        title={t.historyBtnTitle}
        class="h-8 px-2.5 rounded-full gap-1.5 border transition-colors {sidebarOpen && sidebarPanel === 'history'
          ? 'bg-sky-400/15 text-sky-100 border-sky-400/45 hover:bg-sky-400/20'
          : 'border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.1] hover:text-white'}"
      >
        {#if historyStatus.locked}
          <Lock class="size-3.5" aria-hidden="true" />
        {:else}
          <History class="size-3.5" aria-hidden="true" />
        {/if}
        <span class="hidden min-[900px]:inline">{t.historyBtn}</span>
      </Button>

      <Button
        variant="ghost"
        size="sm"
        onclick={() => onToggleSidebar('media')}
        aria-expanded={sidebarOpen && sidebarPanel === 'media'}
        aria-controls="serna-sidebar"
        title={t.mediaBtnTitle}
        class="h-8 px-2.5 rounded-full gap-1.5 border transition-colors {sidebarOpen && sidebarPanel === 'media'
          ? 'bg-sky-400/15 text-sky-100 border-sky-400/45 hover:bg-sky-400/20'
          : 'border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:bg-white/[0.1] hover:text-white'}"
      >
        <Download class="size-3.5" aria-hidden="true" />
        <span>{t.mediaBtn}</span>
        {#if streamsCount > 0 || activeDownloadCount > 0}
          <Badge variant="electric" class="px-1.5 py-0 rounded-full text-[10px] tabular-nums">
            {streamsCount + activeDownloadCount}
          </Badge>
        {/if}
      </Button>
    </div>
  </div>
</header>
