<script lang="ts">
  import {
    X,
    FolderOpen,
    SlidersHorizontal,
    ChevronDown,
    ChevronRight,
    Pause,
    Play,
    Trash2,
    Copy,
    Check
  } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { Badge } from '$lib/components/ui/badge';
  import { Progress } from '$lib/components/ui/progress';
  import { Tabs, TabsList, TabsTrigger, TabsContent } from '$lib/components/ui/tabs';
  import { ScrollArea } from '$lib/components/ui/scroll-area';
  import type { Dictionary } from '$lib/i18n';
  import {
    QUALITY_OPTIONS,
    type DetectedStream,
    type DownloadProgress,
    type QualityOption,
    type TabInfo
  } from './types';

  interface Props {
    t: Dictionary;
    inTauri: boolean;
    activeTab: TabInfo | null;
    mediaSubTab: 'streams' | 'downloads';
    mediaError: string;
    mediaSettingsOpen: boolean;
    streams: DetectedStream[];
    activeTabStreamsCount: number;
    selectedStreamUrls: string[];
    selectedQuality: QualityOption;
    downloads: DownloadProgress[];
    downloadFolder: string;
    activeDownloadCount: number;
    hasFinishedDownloads: boolean;
    confirmDeleteId: string | null;
    copiedKey: string | null;
    onClearMediaError: () => void;
    onStartDownload: (
      url: string,
      format: 'mp4' | 'mp3',
      referer?: string,
      cookie?: string,
      title?: string
    ) => void;
    onClearStreams: () => void;
    onQueueStreams: (format: 'mp4' | 'mp3') => void;
    onToggleStreamSelection: (url: string) => void;
    onOpenDownloadFolder: (filePath?: string | null) => void;
    onPickDownloadFolder: () => void;
    onCopyText: (key: string, value: string) => void;
    onClearFinishedDownloads: () => void;
    onPauseDownload: (id: string) => void;
    onResumeDownload: (id: string) => void;
    onCancelDownload: (id: string) => void;
    onRequestDeleteDownload: (id: string) => void;
    onCancelDeleteDownload: () => void;
    onDeleteDownloadedFile: (id: string) => void;
    streamKindLabel: (kind: string, url: string) => string;
    shortUrl: (raw: string) => string;
    shortFolderLabel: (path: string) => string;
    downloadStatusBadge: (dl: DownloadProgress) => string;
    downloadBadgeVariant: (
      status: DownloadProgress['status']
    ) => 'emerald' | 'destructive' | 'amber' | 'electric';
    downloadProgressClass: (status: DownloadProgress['status']) => string;
  }

  let {
    t,
    inTauri,
    activeTab,
    mediaSubTab = $bindable(),
    mediaError,
    mediaSettingsOpen = $bindable(),
    streams,
    activeTabStreamsCount,
    selectedStreamUrls,
    selectedQuality = $bindable(),
    downloads,
    downloadFolder,
    activeDownloadCount,
    hasFinishedDownloads,
    confirmDeleteId,
    copiedKey,
    onClearMediaError,
    onStartDownload,
    onClearStreams,
    onQueueStreams,
    onToggleStreamSelection,
    onOpenDownloadFolder,
    onPickDownloadFolder,
    onCopyText,
    onClearFinishedDownloads,
    onPauseDownload,
    onResumeDownload,
    onCancelDownload,
    onRequestDeleteDownload,
    onCancelDeleteDownload,
    onDeleteDownloadedFile,
    streamKindLabel,
    shortUrl,
    shortFolderLabel,
    downloadStatusBadge,
    downloadBadgeVariant,
    downloadProgressClass
  }: Props = $props();
</script>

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
          onclick={onClearMediaError}
          aria-label={t.closeSidebar}
          class="text-rose-200 hover:bg-rose-500/25"
        >
          <X class="size-3" aria-hidden="true" />
        </Button>
      </div>
    {/if}

    <TabsList class="bg-black/35 border-white/10">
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

  <!-- Tab 1: Detected Streams -->
  <TabsContent value="streams" class="flex-1 min-h-0 flex flex-col">
    <ScrollArea class="flex-1 min-h-0">
      <div class="px-3.5 pb-3.5 pt-1 space-y-3">
        <section class="p-3 rounded-xl bg-white/[0.04] border border-white/10 space-y-2">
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
                activeTab && onStartDownload(activeTab.url, 'mp4', '', '', activeTab.title)}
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
                activeTab && onStartDownload(activeTab.url, 'mp3', '', '', activeTab.title)}
            >
              {t.queueMp3}
            </Button>
          </div>
        </section>

        <section class="space-y-2">
          <div class="flex items-center justify-between">
            <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300 tabular-nums">
              {t.detectedMediaLabel} ({streams.length})
            </h3>
            {#if streams.length > 0}
              <Button variant="ghost" size="sm" onclick={onClearStreams} class="h-6 px-2 text-[11px]">
                {t.clearDetected}
              </Button>
            {/if}
          </div>

          {#if selectedStreamUrls.length > 0 || activeTabStreamsCount > 1}
            <div class="grid grid-cols-2 gap-1.5">
              <Button
                size="sm"
                onclick={() => onQueueStreams('mp4')}
                class="bg-sky-500 hover:bg-sky-400 text-sky-950 font-semibold"
              >
                + {selectedStreamUrls.length > 0
                  ? `${t.queueSelected} (${selectedStreamUrls.length})`
                  : `${t.queueAll} (${activeTabStreamsCount})`} MP4
              </Button>
              <Button variant="outline" size="sm" onclick={() => onQueueStreams('mp3')}>
                + {selectedStreamUrls.length > 0
                  ? `${t.queueSelected} (${selectedStreamUrls.length})`
                  : `${t.queueAll} (${activeTabStreamsCount})`} MP3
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
                <div class="p-2.5 rounded-xl bg-white/[0.04] border border-white/10 space-y-2">
                  <div class="flex items-center gap-2">
                    <input
                      type="checkbox"
                      checked={selectedStreamUrls.includes(stream.url)}
                      onchange={() => onToggleStreamSelection(stream.url)}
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
                        onStartDownload(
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
                        onStartDownload(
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

  <!-- Tab 2: Downloads -->
  <TabsContent value="downloads" class="flex-1 min-h-0 flex flex-col">
    <ScrollArea class="flex-1 min-h-0">
      <div class="px-3.5 pb-3.5 pt-1 space-y-3">
        <section class="rounded-xl bg-white/[0.04] border border-white/10 overflow-hidden">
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
                      onclick={() => onOpenDownloadFolder()}
                      disabled={!inTauri}
                    >
                      <FolderOpen class="size-3" aria-hidden="true" />
                      <span>{t.openFolder}</span>
                    </Button>
                    <Button
                      variant={inTauri ? 'default' : 'outline'}
                      size="sm"
                      onclick={onPickDownloadFolder}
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
                    onclick={() => onCopyText('folder', downloadFolder || 'Downloads\\SernaBrowser')}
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

        <section class="space-y-2">
          <div class="flex items-center justify-between">
            <h3 class="text-[11px] font-semibold uppercase tracking-wider text-zinc-300 tabular-nums">
              {t.downloadQueueLabel} ({downloads.length})
            </h3>
            {#if hasFinishedDownloads}
              <Button
                variant="ghost"
                size="sm"
                onclick={onClearFinishedDownloads}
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
                <div class="p-2.5 rounded-xl bg-white/[0.04] border border-white/10 space-y-2">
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
                          onclick={() => onDeleteDownloadedFile(dl.id)}
                        >
                          {t.confirmDelete}
                        </Button>
                        <Button variant="outline" size="sm" onclick={onCancelDeleteDownload}>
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
                            onclick={() => onPauseDownload(dl.id)}
                            class="bg-amber-500/20 hover:bg-amber-500/35 text-amber-100 border-amber-400/50"
                          >
                            <Pause class="size-3" aria-hidden="true" />
                            <span>{t.pause}</span>
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            onclick={() => onCancelDownload(dl.id)}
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
                            onclick={() => onResumeDownload(dl.id)}
                            class="bg-emerald-500/20 hover:bg-emerald-500/35 text-emerald-100 border-emerald-400/50"
                          >
                            <Play class="size-3" aria-hidden="true" />
                            <span>{t.resume}</span>
                          </Button>
                          <Button
                            variant="outline"
                            size="sm"
                            onclick={() => onCancelDownload(dl.id)}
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
                              onclick={() => onOpenDownloadFolder(dl.file_path)}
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
                                ? onRequestDeleteDownload(dl.id)
                                : onDeleteDownloadedFile(dl.id)}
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
