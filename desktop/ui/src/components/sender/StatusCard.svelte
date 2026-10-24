<script lang="ts">
  import { sender } from "@/stores/sender.svelte";
  import Card from "@/components/ui/Card.svelte";

  const connection = $derived.by(() => {
    if (!sender.running) return { text: "Not sending", dot: "bg-faint" };
    switch (sender.connPhase) {
      case "idle":
        return { text: "Starting", dot: "bg-faint" };
      case "connecting":
        return { text: `Connecting to ${sender.connDetail}`, dot: "bg-warn" };
      case "unreachable":
        return { text: sender.connDetail, dot: "bg-down" };
      case "connected":
        return { text: "Connected, waiting for the Pi", dot: "bg-warn" };
      case "welcomed":
        return { text: "Connected", dot: "bg-ok" };
    }
  });

  const goggles = $derived.by(() => {
    if (!sender.gogglesState) return { text: "No goggles", dot: "bg-faint" };
    switch (sender.gogglesState) {
      case "no_goggles":
        return { text: "No goggles", dot: "bg-faint" };
      case "waiting":
        return { text: "Goggles waiting", dot: "bg-warn" };
      case "showing":
        return { text: "Showing", dot: "bg-ok" };
    }
  });
</script>

<Card title="Status">
  <div class="flex items-center justify-between gap-3 px-4 py-3">
    <span class="text-[13px] text-fg">Pi</span>
    <span class="flex items-center gap-2 text-[13px] text-muted">
      <span class="h-1.5 w-1.5 shrink-0 rounded-full {connection.dot}"></span>
      {connection.text}
    </span>
  </div>

  <div class="flex items-center justify-between gap-3 px-4 py-3">
    <span class="text-[13px] text-fg">Goggles</span>
    <span class="flex items-center gap-2 text-[13px] text-muted">
      <span class="h-1.5 w-1.5 shrink-0 rounded-full {goggles.dot}"></span>
      {goggles.text}
    </span>
  </div>

  {#if sender.running}
    <div class="flex items-center justify-between gap-3 px-4 py-3">
      <span class="text-[13px] text-fg">Pictures</span>
      <span class="font-mono text-[12px] text-muted tabular-nums">
        {sender.shown} shown · {sender.skipped} skipped
      </span>
    </div>
  {/if}
</Card>
