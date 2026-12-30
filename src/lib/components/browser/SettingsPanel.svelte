<script lang="ts">
  import {
    Search,
    RefreshCw,
    Download,
    Check,
    ExternalLink,
    Globe,
    Image,
    Upload,
    Trash2
  } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { ScrollArea } from '$lib/components/ui/scroll-area';
  import type { Dictionary, Locale } from '$lib/i18n';
  import {
    SEARCH_ENGINES,
    type SearchEngineId,
    type UpdateInfo,
    type WallpaperConfig,
    type WallpaperMode
  } from './types';

  interface Props {
    t: Dictionary;
    locale: Locale;
    inTauri: boolean;
    searchEngine: SearchEngineId;
    wallpaper: WallpaperConfig;
    wallpaperBusy: boolean;
    wallpaperMessage: string;
    wallpaperError: string;
    updateInfo: UpdateInfo | null;
    updateChecking: boolean;
    updateState: 'idle' | 'downloading' | 'launching';
    updateError: string;
    clearingData: boolean;
    clearDataMessage: string;
    clearDataError: string;
    onSelectSearchEngine: (engine: SearchEngineId) => void;
    onSelectWallpaperMode: (mode: WallpaperMode) => void;
    onUploadWallpaperFile: (file: File) => void;
    onClearBrowsingData: () => void;
    onCheckUpdate: () => void;
    onInstallUpdate: () => void;
    onOpenUrl: (url: string) => void;
    onToggleLocale: () => void;
  }

  let {
    t,
    locale,
    inTauri,
    searchEngine,
    wallpaper,
    wallpaperBusy,
    wallpaperMessage,
    wallpaperError,
    updateInfo,
    updateChecking,
    updateState,
    updateError,
    clearingData,
    clearDataMessage,
    clearDataError,
    onSelectSearchEngine,
    onSelectWallpaperMode,
    onUploadWallpaperFile,
    onClearBrowsingData,
    onCheckUpdate,
    onInstallUpdate,
    onOpenUrl,
    onToggleLocale
  }: Props = $props();

  let fileInputEl = $state<HTMLInputElement | null>(null);
  let confirmClear = $state(false);

  function handleFileChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (file) {
      onUploadWallpaperFile(file);
    }
  }

  function handleConfirmClear() {
    confirmClear = false;
    onClearBrowsingData();
  }
</script>

<ScrollArea class="flex-1 min-h-0">
  <div class="p-3.5 space-y-4">
    <!-- Start Page Wallpaper Section -->
    <section class="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2.5">
      <div class="flex items-center gap-2">
        <Image class="size-3.5 text-amber-400 shrink-0" aria-hidden="true" />
        <div>
          <h3 class="text-xs font-semibold text-zinc-100">{t.wallpaperTitle}</h3>
          <p class="text-[11px] text-zinc-400 leading-snug">{t.wallpaperHint}</p>
        </div>
      </div>

      <div class="grid grid-cols-3 gap-1.5" role="radiogroup" aria-label={t.wallpaperTitle}>
        <button
          type="button"
          role="radio"
          aria-checked={wallpaper.mode === 'default'}
          onclick={() => onSelectWallpaperMode('default')}
          class="px-2 py-2 rounded-lg border text-[11px] font-medium text-center transition-colors cursor-pointer {wallpaper.mode === 'default'
            ? 'bg-sky-500/18 border-sky-400/50 text-white'
            : 'bg-zinc-950/40 border-white/[0.08] text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
        >
          {t.wallpaperDefault}
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={wallpaper.mode === 'none'}
          onclick={() => onSelectWallpaperMode('none')}
          class="px-2 py-2 rounded-lg border text-[11px] font-medium text-center transition-colors cursor-pointer {wallpaper.mode === 'none'
            ? 'bg-sky-500/18 border-sky-400/50 text-white'
            : 'bg-zinc-950/40 border-white/[0.08] text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
        >
          {t.wallpaperNone}
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={wallpaper.mode === 'custom'}
          disabled={!wallpaper.custom_data_url}
          onclick={() => onSelectWallpaperMode('custom')}
          class="px-2 py-2 rounded-lg border text-[11px] font-medium text-center transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed {wallpaper.mode === 'custom'
            ? 'bg-sky-500/18 border-sky-400/50 text-white'
            : 'bg-zinc-950/40 border-white/[0.08] text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
        >
          {t.wallpaperCustom}
        </button>
      </div>

      <input
        bind:this={fileInputEl}
        type="file"
        accept="image/*"
        class="hidden"
        onchange={handleFileChange}
      />

      <Button
        variant="outline"
        size="sm"
        disabled={wallpaperBusy}
        onclick={() => fileInputEl?.click()}
        class="w-full h-8 text-[11px] gap-1.5"
      >
        <Upload class="size-3.5" aria-hidden="true" />
        <span>{wallpaperBusy ? t.wallpaperConverting : t.wallpaperUploadBtn}</span>
      </Button>

      {#if wallpaperError}
        <div class="px-2.5 py-1.5 rounded-lg bg-rose-500/15 border border-rose-400/40 text-[11px] text-rose-200">
          {wallpaperError}
        </div>
      {:else if wallpaperMessage}
        <div class="px-2.5 py-1.5 rounded-lg bg-emerald-500/10 border border-emerald-400/25 text-[11px] text-emerald-200 flex items-center gap-1.5">
          <Check class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{wallpaperMessage}</span>
        </div>
      {/if}
    </section>

    <!-- Default Search Engine Section -->
    <section class="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2.5">
      <div class="flex items-center gap-2">
        <Search class="size-3.5 text-sky-400 shrink-0" aria-hidden="true" />
        <div>
          <h3 class="text-xs font-semibold text-zinc-100">{t.searchEngineTitle}</h3>
          <p class="text-[11px] text-zinc-400">{t.searchEngineHint}</p>
        </div>
      </div>

      <div class="grid grid-cols-1 gap-1.5" role="radiogroup" aria-label={t.searchEngineTitle}>
        {#each SEARCH_ENGINES as engine (engine.id)}
          <button
            type="button"
            role="radio"
            aria-checked={searchEngine === engine.id}
            onclick={() => onSelectSearchEngine(engine.id)}
            class="w-full px-3 py-2 rounded-lg border text-left flex items-center justify-between gap-2 transition-colors cursor-pointer {searchEngine === engine.id
              ? 'bg-sky-500/18 border-sky-400/50 text-white'
              : 'bg-zinc-950/40 border-white/[0.08] text-zinc-300 hover:bg-white/[0.06] hover:text-white'}"
          >
            <div class="min-w-0">
              <div class="text-xs font-medium leading-tight">{engine.name}</div>
              <div class="text-[10px] text-zinc-400 font-mono truncate">{engine.domain}</div>
            </div>
            {#if searchEngine === engine.id}
              <span class="size-5 rounded-full bg-sky-400/20 text-sky-300 inline-flex items-center justify-center shrink-0">
                <Check class="size-3" aria-hidden="true" />
              </span>
            {/if}
          </button>
        {/each}
      </div>
    </section>

    <!-- Privacy: One-Click Cookies & Cache Cleaner -->
    <section class="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2.5">
      <div class="flex items-center gap-2">
        <Trash2 class="size-3.5 text-rose-400 shrink-0" aria-hidden="true" />
        <div>
          <h3 class="text-xs font-semibold text-zinc-100">{t.privacyTitle}</h3>
          <p class="text-[11px] text-zinc-400 leading-snug">{t.privacyHint}</p>
        </div>
      </div>

      {#if confirmClear}
        <div class="flex items-center gap-1.5">
          <Button
            variant="destructive"
            size="sm"
            disabled={!inTauri || clearingData}
            onclick={handleConfirmClear}
            class="flex-1 h-8 text-[11px] font-semibold"
          >
            {clearingData ? t.clearingData : t.clearDataConfirm}
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={clearingData}
            onclick={() => (confirmClear = false)}
            class="h-8 px-3 text-[11px]"
          >
            {t.cancel}
          </Button>
        </div>
      {:else}
        <Button
          variant="outline"
          size="sm"
          disabled={!inTauri || clearingData}
          onclick={() => (confirmClear = true)}
          class="w-full h-8 text-[11px] gap-1.5 border-rose-400/30 text-rose-200 hover:bg-rose-500/15 hover:text-rose-100"
        >
          <Trash2 class="size-3.5" aria-hidden="true" />
          <span>{clearingData ? t.clearingData : t.clearDataBtn}</span>
        </Button>
      {/if}

      {#if clearDataError}
        <div class="px-2.5 py-1.5 rounded-lg bg-rose-500/15 border border-rose-400/40 text-[11px] text-rose-200">
          {clearDataError}
        </div>
      {:else if clearDataMessage}
        <div class="px-2.5 py-1.5 rounded-lg bg-emerald-500/10 border border-emerald-400/25 text-[11px] text-emerald-200 flex items-center gap-1.5">
          <Check class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{clearDataMessage}</span>
        </div>
      {/if}
    </section>

    <!-- Automatic Updater Section -->
    <section class="rounded-xl bg-white/[0.03] border border-white/10 p-3 space-y-2.5">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2 min-w-0">
          <RefreshCw
            class="size-3.5 text-emerald-400 shrink-0 {updateChecking ? 'animate-spin' : ''}"
            aria-hidden="true"
          />
          <div class="min-w-0">
            <h3 class="text-xs font-semibold text-zinc-100">{t.updaterTitle}</h3>
            <p class="text-[11px] text-zinc-400">
              {t.updaterCurrentLabel}:
              <span class="font-mono text-zinc-200">v{updateInfo?.current_version ?? '0.2.0'}</span>
            </p>
          </div>
        </div>
        <Button
          variant="outline"
          size="sm"
          onclick={onCheckUpdate}
          disabled={!inTauri || updateChecking || updateState !== 'idle'}
          class="h-7 px-2.5 text-[11px] shrink-0"
        >
          {updateChecking ? t.updaterChecking : t.updaterCheckBtn}
        </Button>
      </div>

      {#if updateError}
        <div class="px-2.5 py-2 rounded-lg bg-rose-500/15 border border-rose-400/40 text-[11px] text-rose-200 break-words">
          {updateError}
        </div>
      {:else if updateInfo?.update_available}
        <div class="rounded-lg bg-sky-500/12 border border-sky-400/35 p-2.5 space-y-2">
          <div class="flex items-center justify-between gap-2">
            <span class="text-xs font-semibold text-sky-100">
              {t.updaterAvailable}: v{updateInfo.latest_version}
            </span>
            <button
              type="button"
              onclick={() => onOpenUrl(updateInfo.release_url)}
              class="inline-flex items-center gap-1 text-[11px] text-sky-300 hover:text-sky-200 cursor-pointer"
              title={t.updaterOpenRelease}
            >
              <ExternalLink class="size-3" aria-hidden="true" />
            </button>
          </div>
          {#if updateInfo.release_notes}
            <p class="text-[11px] text-zinc-300 whitespace-pre-line line-clamp-4 leading-relaxed">
              {updateInfo.release_notes}
            </p>
          {/if}
          {#if updateInfo.download_url && updateInfo.asset_name}
            <Button
              size="sm"
              onclick={onInstallUpdate}
              disabled={updateState !== 'idle'}
              class="w-full h-8 rounded-lg bg-[#1da9f5] hover:bg-[#38bdf8] text-white font-semibold gap-1.5"
            >
              <Download class="size-3.5" aria-hidden="true" />
              <span>
                {#if updateState === 'downloading'}
                  {t.updaterDownloading}
                {:else if updateState === 'launching'}
                  {t.updaterLaunching}
                {:else}
                  {t.updaterInstallBtn}
                {/if}
              </span>
            </Button>
          {/if}
        </div>
      {:else if updateInfo}
        <div class="px-2.5 py-2 rounded-lg bg-emerald-500/10 border border-emerald-400/25 text-[11px] text-emerald-200 flex items-center gap-1.5">
          <Check class="size-3.5 shrink-0" aria-hidden="true" />
          <span>{t.updaterUpToDate} (v{updateInfo.latest_version})</span>
        </div>
      {/if}
    </section>

    <!-- Interface Language Quick Toggle -->
    <section class="rounded-xl bg-white/[0.03] border border-white/10 p-3 flex items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Globe class="size-3.5 text-zinc-400 shrink-0" aria-hidden="true" />
        <span class="text-xs font-medium text-zinc-200">{t.languageTitle}</span>
      </div>
      <Button variant="outline" size="sm" onclick={onToggleLocale} class="h-7 px-3 text-[11px]">
        {locale === 'tr' ? 'Türkçe (TR)' : 'English (EN)'}
      </Button>
    </section>
  </div>
</ScrollArea>
