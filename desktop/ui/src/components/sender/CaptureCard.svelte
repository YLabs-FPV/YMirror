<script lang="ts">
  import { bitrateLimit, sender } from "@/stores/sender.svelte";
  import type { EncoderName, RateControlMode } from "@/types/sender";
  import Card from "@/components/ui/Card.svelte";
  import Field from "@/components/ui/Field.svelte";
  import TextField from "@/components/ui/TextField.svelte";
  import Segmented from "@/components/ui/Segmented.svelte";
  import Slider from "@/components/ui/Slider.svelte";

  const ENCODERS: { label: string; value: EncoderName }[] = [
    { label: "Auto", value: "auto" },
    { label: "x264", value: "x264" },
    { label: "NVENC", value: "nvenc" },
    { label: "QSV", value: "qsv" },
    { label: "VideoToolbox", value: "videotoolbox" },
  ];

  const FPS_OPTIONS = [30, 60, 90, 120].map((fps) => ({
    label: String(fps),
    value: fps,
  }));

  const RATE_CONTROL: { label: string; value: RateControlMode }[] = [
    { label: "CBR", value: "cbr" },
    { label: "VBR", value: "vbr" },
  ];

  const encoderOptions = $derived(
    ENCODERS.map((o) => ({
      ...o,
      blocked:
        o.value === "auto" || sender.encoderAvailable(o.value)
          ? null
          : "not available on this machine",
    })),
  );

  const disabled = $derived(sender.running || sender.starting);
  const maxBitrate = $derived(bitrateLimit(sender.settings.fps));

  function setFps(fps: number) {
    sender.settings.fps = fps;
    sender.settings.bitrateMbps = Math.min(
      sender.settings.bitrateMbps,
      bitrateLimit(fps),
    );
  }
</script>

<Card title="Capture">
  <Field
    label="Display"
    help="which screen to capture, 0 is the primary one"
    {disabled}
  >
    <div class="w-20">
      <TextField
        type="number"
        min="0"
        step="1"
        bind:value={sender.settings.display}
        {disabled}
      />
    </div>
  </Field>

  <Field
    label="Frame rate"
    help="the goggles are tested at 60; higher may not help"
    stacked
    {disabled}
  >
    <Segmented
      options={FPS_OPTIONS}
      value={sender.settings.fps}
      {disabled}
      onchange={setFps}
    />
  </Field>

  <Field label="Encoder" stacked {disabled}>
    <Segmented
      options={encoderOptions}
      value={sender.settings.encoder}
      {disabled}
      onchange={(v) => (sender.settings.encoder = v)}
    />
  </Field>

  <Field
    label="Rate control"
    help="VBR spends more bits on busy scenes, for better quality at the same average rate"
    {disabled}
  >
    <Segmented
      options={RATE_CONTROL}
      value={sender.settings.rateControl}
      {disabled}
      onchange={(v) => (sender.settings.rateControl = v)}
    />
  </Field>

  <Field
    label="Bitrate"
    help="the goggles take up to {maxBitrate} Mbps at {sender.settings.fps} fps"
    stacked
    {disabled}
  >
    <Slider
      label="Bitrate"
      value={sender.settings.bitrateMbps}
      min={1}
      max={maxBitrate}
      step={0.5}
      format={(v) => `${v.toFixed(1)} Mbps`}
      {disabled}
      onchange={(v) => (sender.settings.bitrateMbps = v)}
    />
  </Field>
</Card>
