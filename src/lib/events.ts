import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MultiStatus } from "./types";

/** Emitted by the backend every time the multi-instance state changes. */
export function onMultiStatus(callback: (status: MultiStatus) => void): Promise<UnlistenFn> {
  return listen<MultiStatus>("multi-status", (event) => callback(event.payload));
}
