<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  interface Props extends Omit<HTMLInputAttributes, "value"> {
    value: string | number;
    mono?: boolean;
  }

  let {
    value = $bindable(),
    mono = false,
    type = "text",
    class: extra = "",
    ...rest
  }: Props = $props();
</script>

<div class="relative w-full {extra}">
  <input
    autocomplete="off"
    {...rest}
    {type}
    bind:value
    autocapitalize="off"
    spellcheck="false"
    class="w-full rounded-md border border-line bg-surface-2 px-3 py-1.5 text-[13px] text-fg transition-colors outline-none placeholder:text-faint hover:border-line-strong focus:border-primary disabled:pointer-events-none
      {mono ? 'font-mono' : ''}"
  />
</div>
