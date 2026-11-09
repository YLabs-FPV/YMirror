<script lang="ts">
  import { onMount } from "svelte";
  import "@/styles/app.css";
  import { sender } from "@/stores/sender.svelte";
  import Brand from "@/components/ui/Brand.svelte";
  import CaptureCard from "@/components/sender/CaptureCard.svelte";
  import StatusCard from "@/components/sender/StatusCard.svelte";
  import LogCard from "@/components/sender/LogCard.svelte";
  import InstructionBanner from "@/components/sender/InstructionBanner.svelte";
  import { btn } from "@/components/ui/buttons";

  // Wide enough for a settings column next to a status+log column; below
  // this everything just stacks and the page itself scrolls
  const WIDE_QUERY = "(min-width: 820px)";

  onMount(() => {
    sender.init();
  });

  let wide = $state(false);
  $effect(() => {
    const mq = window.matchMedia(WIDE_QUERY);
    wide = mq.matches;
    const onChange = (e: MediaQueryListEvent) => (wide = e.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  });

  const busy = $derived(sender.starting || sender.stopping);
  const buttonLabel = $derived(
    sender.starting
      ? "Starting…"
      : sender.stopping
        ? "Stopping…"
        : sender.running
          ? "Stop"
          : "Start",
  );

  function toggle() {
    if (sender.running) sender.stop();
    else sender.start();
  }
</script>

<div class="flex h-full flex-col">
  <header
    class="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-surface px-4 py-3"
  >
    <Brand small />
    <span
      class="h-2 w-2 shrink-0 rounded-full {sender.running
        ? sender.connPhase === 'identified'
          ? 'bg-ok'
          : 'bg-warn'
        : 'bg-faint'}"
      title={sender.running ? "Sending" : "Not sending"}
    ></span>
  </header>

  {#if wide}
    <main class="flex-1 overflow-hidden p-5">
      <div class="mx-auto flex h-full max-w-5xl gap-5">
        <div class="min-w-0 flex-[3] space-y-5 overflow-y-auto">
          <CaptureCard />
        </div>
        <div class="flex min-w-0 flex-[2] flex-col gap-5 overflow-hidden">
          <InstructionBanner />
          <StatusCard />
          <div class="min-h-0 flex-1">
            <LogCard fill />
          </div>
        </div>
      </div>
    </main>
  {:else}
    <main class="flex-1 space-y-4 overflow-y-auto px-4 py-4">
      <CaptureCard />
      <InstructionBanner />
      <StatusCard />
      <LogCard />
    </main>
  {/if}

  <footer class="shrink-0 border-t border-line bg-surface px-4 py-3">
    <button
      type="button"
      class="{sender.running
        ? btn.danger
        : btn.primary} w-full py-2 text-[14px]"
      disabled={busy}
      onclick={toggle}
    >
      {buttonLabel}
    </button>
    {#if sender.running}
      <p class="mt-2 text-center text-[11px] text-faint">
        Closing this window keeps the stream running; reopen it from the tray
        icon.
      </p>
    {/if}
  </footer>
</div>
