import { api, message, onSenderEvent, onSenderStopped } from "@/api/client";
import type {
  EncoderName,
  EncoderStatus,
  GogglesState,
  SenderEvent,
  StartSettings,
} from "@/types/sender";

const SETTINGS_KEY = "ymirror.settings";

export interface LogEntry {
  id: number;
  time: string;
  text: string;
  tone: "muted" | "ok" | "warn" | "down";
  count?: number;
}

const MAX_LOG = 300;

function loadSettings(): StartSettings {
  const defaults: StartSettings = {
    pi: "127.0.0.1",
    display: 0,
    encoder: "auto",
    // Matching the Android app's defaults (CastState.kt)
    bitrateMbps: 25,
    rateControl: "vbr",
    fps: 60,
  };
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (!raw) return defaults;
    return { ...defaults, ...JSON.parse(raw) };
  } catch {
    return defaults;
  }
}

class SenderStore {
  settings = $state<StartSettings>(loadSettings());
  encoders = $state<EncoderStatus[]>([]);

  running = $state(false);
  starting = $state(false);
  stopping = $state(false);

  connPhase = $state<
    "idle" | "connecting" | "unreachable" | "connected" | "welcomed"
  >("idle");
  connDetail = $state("");

  gogglesState = $state<GogglesState | null>(null);
  shown = $state(0);
  skipped = $state(0);

  log = $state<LogEntry[]>([]);

  private nextLogId = 1;
  private started = false;

  async init() {
    if (this.started) return;
    this.started = true;

    onSenderEvent((e) => this.handle(e));
    onSenderStopped(() => this.onStopped());

    try {
      this.running = await api.isSending();
    } catch {
      // Tauri context not ready yet (e.g. during tests); leave it false
    }

    try {
      this.encoders = await api.listEncoders();
    } catch (e) {
      this.push(`couldn't probe encoders: ${message(e)}`, "down");
    }
  }

  save() {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(this.settings));
  }

  encoderAvailable(name: EncoderName): boolean {
    const found = this.encoders.find((e) => e.name === name);
    return found ? found.available : true;
  }

  async start() {
    if (this.running || this.starting) return;
    this.save();
    this.starting = true;
    try {
      await api.start(this.settings);
      this.running = true;
      this.connPhase = "idle";
      this.gogglesState = null;
      this.shown = 0;
      this.skipped = 0;
    } catch (e) {
      this.push(`couldn't start: ${message(e)}`, "down");
    } finally {
      this.starting = false;
    }
  }

  async stop() {
    if (!this.running || this.stopping) return;
    this.stopping = true;
    try {
      await api.stop();
    } catch (e) {
      this.push(`couldn't stop: ${message(e)}`, "down");
      this.stopping = false;
    }
    // this.running / this.stopping are cleared by the "sender-stopped" event
  }

  private onStopped() {
    this.running = false;
    this.stopping = false;
    this.connPhase = "idle";
    this.connDetail = "";
    this.gogglesState = null;
  }

  private handle(e: SenderEvent) {
    switch (e.type) {
      case "connecting":
        this.connPhase = "connecting";
        this.connDetail = e.pi;
        this.push(`connecting to ${e.pi}`, "muted");
        break;
      case "unreachable":
        this.connPhase = "unreachable";
        this.connDetail = e.reason;
        this.push(e.reason, "down");
        break;
      case "connected":
        this.connPhase = "connected";
        this.push("connected, waiting for the Pi", "muted");
        break;
      case "welcomed":
        this.connPhase = "welcomed";
        this.push("welcomed by the Pi", "ok");
        break;
      case "disconnected":
        this.connPhase = "idle";
        this.gogglesState = null;
        this.push("disconnected, retrying", "warn");
        break;
      case "status": {
        const changed = this.gogglesState !== e.state;
        this.gogglesState = e.state;
        this.shown = e.shown;
        this.skipped = e.skipped;
        if (changed) {
          this.push(gogglesText(e.state), gogglesTone(e.state));
        }
        break;
      }
      case "need_keyframe":
        this.push("the Pi asked for a keyframe", "muted");
        break;
      case "notice":
        this.push(
          e.text,
          e.level === "fatal"
            ? "down"
            : e.level === "warning"
              ? "warn"
              : "muted",
        );
        break;
      case "dropped":
        this.bump("dropped a picture", "warn");
        break;
      case "backend":
        this.push(e.message, "muted");
        break;
      case "ended":
        this.push("the video source ended", "down");
        break;
    }
  }

  private push(text: string, tone: LogEntry["tone"]) {
    this.log.push({ id: this.nextLogId++, time: timeNow(), text, tone });
    if (this.log.length > MAX_LOG) this.log.shift();
  }

  /** Like `push`, but repeats of the same text in a row bump a counter
   * instead of spamming a line per picture dropped. */
  private bump(text: string, tone: LogEntry["tone"]) {
    const last = this.log[this.log.length - 1];
    if (last && last.text === text) {
      last.count = (last.count ?? 1) + 1;
      last.time = timeNow();
      return;
    }
    this.push(text, tone);
  }
}

function gogglesText(state: GogglesState): string {
  switch (state) {
    case "no_goggles":
      return "no goggles";
    case "waiting":
      return "goggles waiting";
    case "showing":
      return "showing on the goggles";
  }
}

function gogglesTone(state: GogglesState): LogEntry["tone"] {
  switch (state) {
    case "no_goggles":
      return "muted";
    case "waiting":
      return "warn";
    case "showing":
      return "ok";
  }
}

function timeNow(): string {
  return new Date().toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

export const sender = new SenderStore();
