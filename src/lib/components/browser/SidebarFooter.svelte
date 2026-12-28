<script lang="ts">
  import { ChevronDown, ChevronRight, Copy, Check, X } from '@lucide/svelte';
  import { Button } from '$lib/components/ui/button';
  import { Badge } from '$lib/components/ui/badge';
  import type { Dictionary } from '$lib/i18n';

  interface Props {
    t: Dictionary;
    daemonConnected: boolean;
    blockedDomainsCount: number;
    allowedDomains: string[];
    activeTabUrl: string | null;
    dohProvider: string;
    mcpEndpoint: string;
    mcpToken: string;
    techDetailsOpen: boolean;
    copiedKey: string | null;
    onCopyText: (key: string, value: string) => void;
    onAllowActiveSite: () => void;
    onRemoveAllowedDomain: (domain: string) => void;
  }

  let {
    t,
    daemonConnected,
    blockedDomainsCount,
    allowedDomains,
    activeTabUrl,
    dohProvider,
    mcpEndpoint,
    mcpToken,
    techDetailsOpen = $bindable(),
    copiedKey,
    onCopyText,
    onAllowActiveSite,
    onRemoveAllowedDomain
  }: Props = $props();
</script>

<div class="border-t border-white/10 bg-zinc-950/45 text-[11px] text-zinc-300 shrink-0">
  <button
    type="button"
    onclick={() => (techDetailsOpen = !techDetailsOpen)}
    aria-expanded={techDetailsOpen}
    class="w-full px-3.5 h-9 flex items-center justify-between gap-2 hover:bg-white/[0.06] transition-colors cursor-pointer"
  >
    <span class="inline-flex items-center gap-2 min-w-0">
      <span
        class="size-2 rounded-full shrink-0 {daemonConnected ? 'bg-emerald-400' : 'bg-rose-400'}"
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
            onclick={() => onCopyText('mcp', mcpEndpoint)}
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
      {#if mcpToken}
        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-400">MCP Bearer Token</span>
          <div class="flex items-center gap-1.5">
            <span class="font-mono text-zinc-300">••••••••{mcpToken.slice(-6)}</span>
            <Button
              variant="outline"
              size="icon-sm"
              onclick={() => onCopyText('mcp-token', mcpToken)}
              aria-label="Copy MCP Bearer Token"
              title={copiedKey === 'mcp-token' ? t.copied : t.copy}
            >
              {#if copiedKey === 'mcp-token'}
                <Check class="size-3" aria-hidden="true" />
              {:else}
                <Copy class="size-3" aria-hidden="true" />
              {/if}
            </Button>
          </div>
        </div>
      {/if}
      <div class="flex items-center justify-between gap-2">
        <span class="text-zinc-400">{t.blockedDomainsLabel}</span>
        <span class="font-mono text-zinc-200 tabular-nums">
          {blockedDomainsCount.toLocaleString()}
        </span>
      </div>
      <div class="pt-1.5 border-t border-zinc-800/80 space-y-1.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-zinc-400">AdBlock Allowlist ({allowedDomains.length})</span>
          {#if activeTabUrl && daemonConnected}
            <Button
              variant="outline"
              size="sm"
              onclick={onAllowActiveSite}
              class="h-6 px-2 text-[10px]"
            >
              + Allow Site
            </Button>
          {/if}
        </div>
        {#if allowedDomains.length > 0}
          <div class="flex flex-wrap gap-1">
            {#each allowedDomains as dom}
              <Badge variant="secondary" class="pr-1 gap-1 text-[10px]">
                <span>{dom}</span>
                <button
                  type="button"
                  onclick={() => onRemoveAllowedDomain(dom)}
                  aria-label={`Remove ${dom} from allowlist`}
                  class="size-3.5 rounded-full flex items-center justify-center text-zinc-300 hover:text-rose-200 hover:bg-zinc-700 cursor-pointer"
                >
                  <X class="size-2.5" aria-hidden="true" />
                </button>
              </Badge>
            {/each}
          </div>
        {/if}
      </div>
      <div class="pt-1 border-t border-zinc-800/80 text-[10px] text-zinc-400 select-text">
        Vault: RAM FTS5 · AES-256-GCM · Windows DPAPI
      </div>
    </div>
  {/if}
</div>
