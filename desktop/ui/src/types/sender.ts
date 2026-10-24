export type EncoderName = "auto" | "x264" | "nvenc" | "qsv" | "videotoolbox";

export interface EncoderStatus {
  name: EncoderName;
  available: boolean;
}

export type RateControlMode = "cbr" | "vbr";

export interface StartSettings {
  pi: string;
  display: number;
  encoder: EncoderName;
  bitrateMbps: number;
  rateControl: RateControlMode;
  fps: number;
}

export type GogglesState = "no_goggles" | "waiting" | "showing";
export type NoticeLevel = "info" | "warning" | "fatal";

/** Mirrors `ymirror_send::Event`, as emitted by the Rust side (see
 * `src-tauri/src/sender_events.rs`). */
export type SenderEvent =
  | { type: "connecting"; pi: string }
  | { type: "unreachable"; reason: string }
  | { type: "connected" }
  | { type: "welcomed" }
  | { type: "disconnected" }
  | { type: "status"; state: GogglesState; shown: number; skipped: number }
  | { type: "need_keyframe" }
  | { type: "notice"; level: NoticeLevel; text: string }
  | { type: "dropped" }
  | { type: "backend"; message: string }
  | { type: "ended" };
