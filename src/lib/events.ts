import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MultiStatus } from "./types";

/** Émis par le backend à chaque changement de l'état du multi-instance. */
export function onMultiStatus(callback: (status: MultiStatus) => void): Promise<UnlistenFn> {
  return listen<MultiStatus>("multi-status", (event) => callback(event.payload));
}
