<script lang="ts">
  import { sender } from "@/stores/sender.svelte";
  import Card from "@/components/ui/Card.svelte";

  let { fill = false }: { fill?: boolean } = $props();

  let listEl: HTMLDivElement;

  $effect(() => {
    // Re-run whenever the log grows, and stick to the bottom
    sender.log.length;
    if (listEl) listEl.scrollTop = listEl.scrollHeight;
  });

  const tones: Record<string, string> = {
    muted: "text-muted",
    ok: "text-ok",
    warn: "text-warn",
    down: "text-down",
  };
</script>

<Card title="Log" {fill}>
  <div
    bind:this={listEl}
    class="{fill
      ? 'h-full'
      : 'max-h-48'} overflow-y-auto px-4 py-2 font-mono text-[11px] leading-relaxed"
  >
    {#if sender.log.length === 0}
      <p class="py-2 text-faint">Nothing yet.</p>
    {:else}
      {#each sender.log as entry (entry.id)}
        <p class="flex gap-2 {tones[entry.tone]}">
          <span class="shrink-0 text-faint">{entry.time}</span>
          <span class="min-w-0 break-words"
            >{entry.text}{entry.count ? ` (×${entry.count})` : ""}</span
          >
        </p>
      {/each}
    {/if}
  </div>
</Card>
