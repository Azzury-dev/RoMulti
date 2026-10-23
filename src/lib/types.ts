// Miroir des structures Rust renvoyées par les commandes (serde, camelCase).

export type ObjectKind = "mutex" | "event";

export type ObjectState =
  | "pending"
  | "held"
  | "free"
  | "alreadyExists"
  | "takenByOtherType"
  | "failed";

export interface ObjectReport {
  name: string;
  kind: ObjectKind;
  state: ObjectState;
  errorCode: number | null;
}

export type LaunchMode = "tray" | "normal" | "unknown";

export interface RobloxProcess {
  pid: number;
  launchMode: LaunchMode;
}

export interface AutostartEntry {
  location: string;
  name: string;
  command: string;
  enabled: boolean;
}

export type NoticeLevel = "ok" | "warn" | "error";

export interface Notice {
  level: NoticeLevel;
  title: string;
  detail: string;
  steps: string[];
}

export interface MultiStatus {
  active: boolean;
  objects: ObjectReport[];
  robloxProcesses: RobloxProcess[];
  autostart: AutostartEntry[];
  notices: Notice[];
}
