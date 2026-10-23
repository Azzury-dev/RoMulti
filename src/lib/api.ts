// Seul fichier qui appelle invoke() : la liste complète de ce que le frontend peut demander.
import { invoke } from "@tauri-apps/api/core";
import type { MultiStatus } from "./types";

export const multiStatus = () => invoke<MultiStatus>("multi_status");
export const multiRetry = () => invoke<MultiStatus>("multi_retry");
