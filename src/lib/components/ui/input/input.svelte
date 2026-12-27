<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { cn, type WithElementRef } from '$lib/utils';

  type Props = WithElementRef<Omit<HTMLInputAttributes, 'type'> & { type?: HTMLInputAttributes['type'] }>;

  let {
    ref = $bindable(null),
    value = $bindable(),
    type = 'text',
    class: className,
    ...restProps
  }: Props = $props();
</script>

<input
  bind:this={ref}
  data-slot="input"
  class={cn(
    'flex h-8 w-full min-w-0 rounded-md border border-slate-500 bg-slate-950 px-2.5 py-1 text-xs text-slate-100 placeholder:text-slate-400 transition-colors outline-none focus-visible:border-sky-400 focus-visible:ring-2 focus-visible:ring-sky-400/50 disabled:cursor-not-allowed disabled:opacity-50 select-text',
    className
  )}
  {type}
  bind:value
  {...restProps}
/>
