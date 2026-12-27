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
  import { Switch } from '$lib/components/ui/switch';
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
          onclick={() => onSwitchTab(tab.id)}
          onkeydown={(e) => onTabKeydown(e, idx)}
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
            onclick={(e) => onCloseTab(e, tab.id)}
            class="size-6 text-zinc-400 hover:text-zinc-50 hover:bg-zinc-700"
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
        class="size-7 text-zinc-300 hover:text-zinc-50 hover:bg-zinc-800"
      >
        <Plus class="size-4" aria-hidden="true" />
      </Button>
    </div>

    <!-- Inline Tab Error Pill (rendered inside 80px top chrome so WebView2 HWND never covers it) -->
    {#if tabError}
      <div
        role="alert"
        title={tabError}
        class="flex items-center gap-1.5 h-6 max-w-[240px] px-2 rounded-md bg-rose-500/20 border border-rose-400/60 text-[11px] text-rose-100 shrink-0"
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
      variant="outline"
      size="sm"
      onclick={onToggleLocale}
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
        onclick={onGoBack}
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
        onclick={onGoForward}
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
        onclick={onReloadTab}
        disabled={!activeTab}
        title={t.reload}
        aria-label={t.reload}
        class="size-7 text-zinc-200 hover:bg-zinc-800 hover:text-zinc-50"
      >
        <RotateCw class="size-3.5" aria-hidden="true" />
      </Button>
    </div>

    <!-- Centered URL / Search Omnibox -->
    <form onsubmit={onNavigate} class="flex-1 min-w-[130px]">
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
          class="h-8 bg-zinc-950 border-zinc-600 pl-7 {!daemonConnected ? 'pr-24' : 'pr-9'} text-xs text-zinc-100 placeholder:text-zinc-400 focus-visible:border-sky-400 focus-visible:ring-sky-400/50"
        />
        {#if activeTab?.url}
          <Button
            variant="ghost"
            size="icon-sm"
            onclick={onToggleBookmark}
            title={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
            aria-label={isBookmarked ? 'Remove Bookmark' : 'Bookmark Page'}
            class="absolute {!daemonConnected ? 'right-16' : 'right-1'} size-6 {isBookmarked
              ? 'text-amber-400 hover:text-amber-300'
              : 'text-zinc-400 hover:text-zinc-100'}"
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
            class="absolute right-1 h-6 px-2 text-[10px] font-semibold bg-rose-500/20 text-rose-200 border border-rose-400/60 hover:bg-rose-500/35"
          >
            {daemonChecking ? t.stateUpdating : t.retryConnection}
          </Button>
        {/if}
      </div>
    </form>

    <!-- Tactile Privacy Shield Switches + Badges -->
    <div class="flex items-center gap-1.5 shrink-0">
      <div
        title={daemonConnected ? t.dpiTitle : t.daemonOfflineBanner}
        class="flex items-center gap-1.5 h-8 px-2 rounded-lg bg-zinc-950/90 border border-zinc-700 shrink-0"
      >
        <Switch
          checked={daemonConnected && dpiEnabled}
          onCheckedChange={onDpiSwitchChange}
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

      <div
        title={daemonConnected ? t.adblockTitle : t.daemonOfflineBanner}
        class="flex items-center gap-1.5 h-8 px-2 rounded-lg bg-zinc-950/90 border border-zinc-700 shrink-0"
      >
        <Switch
          checked={daemonConnected && adblockEnabled}
          onCheckedChange={onAdblockSwitchChange}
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

    <div class="w-px h-5 bg-zinc-700 shrink-0" aria-hidden="true"></div>

    <!-- Sidebar Drawer Triggers -->
    <div class="flex items-center gap-1 shrink-0">
      <Button
        variant={sidebarOpen && sidebarPanel === 'history' ? 'secondary' : 'ghost'}
        size="sm"
        onclick={() => onToggleSidebar('history')}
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
        onclick={() => onToggleSidebar('media')}
        aria-expanded={sidebarOpen && sidebarPanel === 'media'}
        aria-controls="serna-sidebar"
        title={t.mediaBtnTitle}
        class="h-8 px-2.5 gap-1.5 border {sidebarOpen && sidebarPanel === 'media'
          ? 'bg-zinc-800 text-zinc-50 border-sky-400/70'
          : 'border-zinc-700 bg-zinc-950/70 text-zinc-200 hover:bg-zinc-800'}"
      >
        <Download class="size-3.5" aria-hidden="true" />
        <span>{t.mediaBtn}</span>
        {#if streamsCount > 0 || activeDownloadCount > 0}
          <Badge variant="electric" class="px-1.5 py-0 text-[10px] tabular-nums">
            {streamsCount + activeDownloadCount}
          </Badge>
        {/if}
      </Button>
    </div>
  </div>
</header>