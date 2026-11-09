<script lang="ts">
  import { sender } from "@/stores/sender.svelte";
  import Card from "@/components/ui/Card.svelte";

  const connection = $derived.by(() => {
    if (!sender.running) return { text: "Not sending", dot: "bg-faint" };
    switch (sender.connPhase) {
      case "idle":
        return { text: "Starting", dot: "bg-faint" };
      case "connecting":
        return { text: "Looking for the goggles", dot: "bg-warn" };
      case "unreachable":
        return { text: sender.connDetail, dot: "bg-down" };
      case "connected":
        return { text: "Connected, waiting for an answer", dot: "bg-warn" };
      case "identified":
        return { text: "Connected", dot: "bg-ok" };
    }
  });

  const goggles = $derived.by(() => {
    if (!sender.gogglesState) return { text: "No goggles", dot: "bg-faint" };
    switch (sender.gogglesState) {
      case "waiting":
        return { text: "Waiting for DJI Virtual Flight", dot: "bg-warn" };
      case "showing":
        return { text: "Showing", dot: "bg-ok" };
    }
  });
</script>

<Card title="Status">
  <div class="flex items-center justify-between gap-3 px-4 py-3">
    <span class="text-[13px] text-fg">USB</span>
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
        {sender.shown} shown · {sender.dropped} dropped
      </span>
    </div>
  {/if}
</Card>
