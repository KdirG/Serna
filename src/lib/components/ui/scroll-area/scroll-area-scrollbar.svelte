<script lang="ts">
  import { ScrollArea as ScrollAreaPrimitive } from 'bits-ui';
  import { cn, type WithoutChild } from '$lib/utils';

  let {
    ref = $bindable(null),
    class: className,
    orientation = 'vertical',
    ...restProps
  }: WithoutChild<ScrollAreaPrimitive.ScrollbarProps> = $props();
</script>

<ScrollAreaPrimitive.Scrollbar
  bind:ref
  data-slot="scroll-area-scrollbar"
  {orientation}
  class={cn(
    'flex touch-none select-none p-px transition-colors',
    orientation === 'vertical' && 'h-full w-2 border-l border-l-transparent',
    orientation === 'horizontal' && 'h-2 flex-col border-t border-t-transparent',
    className
  )}
  {...restProps}
>
  <ScrollAreaPrimitive.Thumb
    data-slot="scroll-area-thumb"
    class="relative flex-1 rounded-full bg-slate-600/80 hover:bg-slate-500"
  />
</ScrollAreaPrimitive.Scrollbar>
