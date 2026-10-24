import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { EncoderStatus, SenderEvent, StartSettings } from "@/types/sender";

export const api = {
  listEncoders: () => invoke<EncoderStatus[]>("list_encoders"),
  isSending: () => invoke<boolean>("is_sending"),
  start: (settings: StartSettings) =>
    invoke<void>("start_sending", { settings }),
  stop: () => invoke<void>("stop_sending"),
};

export function onSenderEvent(
  handler: (event: SenderEvent) => void,
): Promise<UnlistenFn> {
  return listen<SenderEvent>("sender-event", (e) => handler(e.payload));
}

export function onSenderStopped(handler: () => void): Promise<UnlistenFn> {
  return listen<void>("sender-stopped", () => handler());
}

/** Rust only ever rejects an invoke with a plain string message. */
export function message(e: unknown): string {
  return typeof e === "string" ? e : "something went wrong";
}
