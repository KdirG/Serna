<script lang="ts">
  import { Lock, Unlock, Search, Trash2, X, Star } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { Badge } from '$lib/components/ui/badge';
  import { Input } from '$lib/components/ui/input';
  import { Switch } from '$lib/components/ui/switch';
  import { ScrollArea } from '$lib/components/ui/scroll-area';
  import type { Dictionary } from '$lib/i18n';
  import type { Bookmark, HistorySearchHit, HistoryStatus, TabInfo } from './types';

  interface Props {
    t: Dictionary;
    inTauri: boolean;
    activeTab: TabInfo | null;
    bookmarks: Bookmark[];
    historyStatus: HistoryStatus;
    historyQuery: string;
    historyHits: HistorySearchHit[];
    historyError: string;
    historySearching: boolean;
    historyBusy: boolean;
    confirmWipeHistory: boolean;
    onRemoveBookmark: (url: string) => void;
    onSetHistoryEnabled: (next: boolean) => void;
    onSetHistoryMcpAccess: (next: boolean) => void;
    onToggleHistoryLock: () => void;
    onRequestWipeAll: () => void;
    onConfirmWipeAll: () => void;
    onCancelWipeAll: () => void;
    onRefreshStatus: () => void;
    onScheduleSearch: () => void;
    onRunSearch: () => void;
    onClearQuery: () => void;
    onExcludeActiveDomain: () => void;
    onRemoveExcludedDomain: (domain: string) => void;
    onOpenUrl: (url: string) => void;
    formatVisitedAt: (unixSec: number) => string;
  }

  let {
    t,
    inTauri,
    activeTab,
    bookmarks,
    historyStatus,
    historyQuery = $bindable(),
    historyHits,
    historyError,
    historySearching,
    historyBusy,
    confirmWipeHistory,
    onRemoveBookmark,
    onSetHistoryEnabled,
    onSetHistoryMcpAccess,
    onToggleHistoryLock,
    onRequestWipeAll,
    onConfirmWipeAll,
    onCancelWipeAll,
    onRefreshStatus,
    onScheduleSearch,
    onRunSearch,
    onClearQuery,
    onExcludeActiveDomain,
    onRemoveExcludedDomain,
    onOpenUrl,
    formatVisitedAt
  }: Props = $props();
</script>

<ScrollArea class="flex-1 min-h-0">
  <div class="p-3.5 space-y-3">
    <!-- Bookmarks Section -->
    <section class="p-3 rounded-xl bg-white/[0.04] border border-white/10 space-y-2">
      <div class="flex items-center justify-between gap-2">
        <span class="inline-flex items-center gap-1.5 text-xs font-semibold text-zinc-100">
          <Star class="size-3.5 text-amber-400 fill-amber-400" aria-hidden="true" />
          <span>Bookmarks ({bookmarks.length})</span>
        </span>
      </div>
      {#if bookmarks.length === 0}
        <p class="text-[11px] text-zinc-400">
          Click the ★ icon in the address bar to save pages here.
        </p>
      {:else}
        <div class="space-y-1 max-h-40 overflow-y-auto pr-0.5">
          {#each bookmarks as bm (bm.url)}
            <div class="flex items-center gap-1.5 group">
              <button
                type="button"
                onclick={() => onOpenUrl(bm.url)}
                title={bm.url}
                class="flex-1 min-w-0 text-left px-2 py-1 rounded-md hover:bg-zinc-800 text-xs text-zinc-200 truncate cursor-pointer"
              >
                {bm.title}
              </button>
              <button
                type="button"
                onclick={() => onRemoveBookmark(bm.url)}
                aria-label={`Remove bookmark ${bm.title}`}
                class="size-6 rounded flex items-center justify-center text-zinc-400 hover:text-rose-300 hover:bg-zinc-800 shrink-0 cursor-pointer"
              >
                <X class="size-3" aria-hidden="true" />
              </button>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="p-3 rounded-xl bg-white/[0.04] border border-white/10 space-y-2.5">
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
            onCheckedChange={onSetHistoryEnabled}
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
            onCheckedChange={onSetHistoryMcpAccess}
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
            onclick={onToggleHistoryLock}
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
                    onclick={onConfirmWipeAll}
                    disabled={historyBusy}
                  >
                    {t.confirmWipe}
                  </Button>
                  <Button variant="outline" size="sm" onclick={onCancelWipeAll}>
                    {t.cancel}
                  </Button>
                </div>
              </div>
            {:else}
              <Button
                variant="outline"
                size="sm"
                onclick={onRequestWipeAll}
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
          onclick={onRefreshStatus}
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
          onRunSearch();
        }}
        class="flex items-center gap-1.5"
      >
        <div class="relative flex-1 flex items-center">
          <Search class="pointer-events-none absolute left-2.5 size-3.5 text-zinc-400" aria-hidden="true" />
          <Input
            type="text"
            bind:value={historyQuery}
            oninput={onScheduleSearch}
            aria-label={t.historySearchLabel}
            placeholder={t.historySearchPlaceholder}
            class="h-8 bg-zinc-950 border-zinc-600 pl-8 {historyQuery.length > 0 ? 'pr-7' : 'pr-2.5'}"
          />
          {#if historyQuery.length > 0}
            <Button
              variant="ghost"
              size="icon-sm"
              onclick={onClearQuery}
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
            onclick={onExcludeActiveDomain}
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
                onclick={() => onRemoveExcludedDomain(dom)}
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
              onclick={() => onOpenUrl(hit.url)}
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
