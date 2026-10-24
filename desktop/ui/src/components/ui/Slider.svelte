<script lang="ts">
  import Minus from "@lucide/svelte/icons/minus";
  import Plus from "@lucide/svelte/icons/plus";

  interface Props {
    label: string;
    value: number;
    min?: number;
    max?: number;
    step?: number;
    format?: (v: number) => string;
    disabled?: boolean;
    onchange: (v: number) => void;
  }

  let {
    label,
    value,
    min = 0,
    max = 100,
    step = 1,
    format = (v: number) => String(v),
    disabled = false,
    onchange: commit,
  }: Props = $props();

  let dragPos = $state<number | null>(null);

  const pos = $derived(dragPos ?? Math.min(max, Math.max(min, value)));
  const pct = $derived(max === min ? 0 : ((pos - min) / (max - min)) * 100);

  function nudge(dir: number) {
    const p = Math.min(max, Math.max(min, pos + dir * step));
    if (p === pos) return;
    dragPos = null;
    commit(p);
  }
</script>

<div class="flex w-full flex-col gap-0.5" class:opacity-45={disabled}>
  <div class="flex items-baseline justify-between gap-3">
    <span class="text-[11px] tracking-wide text-faint uppercase">{label}</span>
    <span class="font-mono text-[13px] text-fg tabular-nums">
      {format(pos)}
    </span>
  </div>

  <div class="flex items-center gap-2">
    <button
      type="button"
      {disabled}
      onclick={() => nudge(-1)}
      aria-label="{label} down"
      class="grid h-7 w-7 shrink-0 place-items-center rounded-md border border-line bg-surface-2 text-muted transition-colors hover:bg-surface-3 hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary disabled:pointer-events-none"
    >
      <Minus class="h-3.5 w-3.5" aria-hidden="true" />
    </button>

    <input
      type="range"
      class="range"
      {min}
      {max}
      {step}
      value={pos}
      {disabled}
      aria-label={label}
      style="--pct: {pct}%"
      oninput={(e) => (dragPos = +e.currentTarget.value)}
      onchange={(e) => {
        const p = +e.currentTarget.value;
        dragPos = null;
        commit(p);
      }}
    />

    <button
      type="button"
      {disabled}
      onclick={() => nudge(1)}
      aria-label="{label} up"
      class="grid h-7 w-7 shrink-0 place-items-center rounded-md border border-line bg-surface-2 text-muted transition-colors hover:bg-surface-3 hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary disabled:pointer-events-none"
    >
      <Plus class="h-3.5 w-3.5" aria-hidden="true" />
    </button>
  </div>
</div>
