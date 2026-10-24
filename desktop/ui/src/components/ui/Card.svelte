<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    title: string;
    description?: string;
    aside?: Snippet;
    children: Snippet;
    /** Stretches to fill its parent's height, with the body scrolling on
     * its own instead of the page — for a card next to others of varying
     * height, so its own content doesn't dictate the layout's. */
    fill?: boolean;
  }

  let { title, description, aside, children, fill = false }: Props = $props();
</script>

<section
  class="overflow-hidden rounded-xl border border-line bg-surface shadow-sm {fill
    ? 'flex h-full flex-col'
    : ''}"
>
  <header
    class="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-surface-2/40 px-4 py-3"
  >
    <div class="min-w-0">
      <h2 class="text-[13px] font-medium text-fg">{title}</h2>
      {#if description}
        <p class="mt-0.5 text-[12px] text-muted">{description}</p>
      {/if}
    </div>
    {#if aside}
      <div class="shrink-0">{@render aside()}</div>
    {/if}
  </header>
  <div class="divide-y divide-line {fill ? 'min-h-0 flex-1' : ''}">
    {@render children()}
  </div>
</section>
