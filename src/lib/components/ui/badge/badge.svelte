<script lang="ts" module>
  import { type VariantProps, tv } from 'tailwind-variants';

  export const badgeVariants = tv({
    base: 'inline-flex w-fit shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-full border px-2 py-0.5 text-[10px] font-semibold tracking-wide transition-colors [&>svg]:pointer-events-none [&>svg]:size-3',
    variants: {
      variant: {
        default: 'border-transparent bg-primary text-primary-foreground',
        secondary: 'border-slate-600 bg-slate-800 text-slate-200',
        destructive: 'border-rose-400/50 bg-rose-500/20 text-rose-200',
        outline: 'border-slate-600 text-slate-200 bg-transparent',
        emerald: 'border-emerald-400/60 bg-emerald-500/20 text-emerald-200',
        electric: 'border-blue-400/60 bg-blue-500/20 text-blue-200',
        amber: 'border-amber-400/60 bg-amber-500/20 text-amber-200'
      }
    },
    defaultVariants: {
      variant: 'default'
    }
  });

  export type BadgeVariant = VariantProps<typeof badgeVariants>['variant'];
</script>

<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  import { cn, type WithElementRef } from '$lib/utils';

  let {
    ref = $bindable(null),
    class: className,
    variant = 'default',
    children,
    ...restProps
  }: WithElementRef<HTMLAttributes<HTMLSpanElement>> & {
    variant?: BadgeVariant;
  } = $props();
</script>

<span
  bind:this={ref}
  data-slot="badge"
  class={cn(badgeVariants({ variant }), className)}
  {...restProps}
>
  {@render children?.()}
</span>
