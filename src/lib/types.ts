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

/** Un compte tel que le frontend le voit : aucun cookie, seulement des métadonnées. */
export interface AccountView {
  id: string;
  alias: string;
  userId: number | null;
  username: string | null;
  displayName: string | null;
  notes: string;
  color: string | null;
  tags: string[];
  /** Secondes Unix. */
  createdAt: number;
  hasCookie: boolean;
}

export interface StoreStatus {
  dir: string;
  accounts: number;
  cookies: number;
  readOnlyReason: string | null;
}

export interface MultiStatus {
  active: boolean;
  objects: ObjectReport[];
  robloxProcesses: RobloxProcess[];
  autostart: AutostartEntry[];
  notices: Notice[];
}
