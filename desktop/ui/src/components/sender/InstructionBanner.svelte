<script lang="ts">
  import { sender } from "@/stores/sender.svelte";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";

  // Long enough that a goggles session already in the simulator shows up
  // first, so the hint doesn't flash for every normal start
  const GRACE_MS = 5000;

  let visible = $state(false);

  $effect(() => {
    const active = sender.running && sender.gogglesState !== "showing";
    if (!active) {
      visible = false;
      return;
    }
    const timer = setTimeout(() => (visible = true), GRACE_MS);
    return () => clearTimeout(timer);
  });

  const copy = $derived(
    sender.gogglesState === "waiting"
      ? {
          title: "Go to the virtual flight mode",
          body: "On the goggles, open Menu → More → DJI Virtual Flight. Your screen will appear once you are in it.",
        }
      : {
          title: "Waiting for the goggles",
          body: "Turn on the DJI Goggles Integra and plug them into a USB-A port on this computer with an A-to-C cable. On Windows, DJI Assistant 2 must be installed for its USB driver, but closed.",
        },
  );
</script>

{#if visible}
  <div class="flex gap-3 rounded-xl border border-warn/40 bg-warn/10 px-4 py-3">
    <TriangleAlert
      class="mt-0.5 h-4 w-4 shrink-0 text-warn"
      aria-hidden="true"
    />
    <div class="min-w-0">
      <p class="text-[13px] font-medium text-fg">{copy.title}</p>
      <p class="mt-0.5 text-[12px] leading-snug text-muted">{copy.body}</p>
    </div>
  </div>
{/if}
