// Mirror of the Rust structs returned by the commands (serde, camelCase).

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

/** Category colors (stable keys; must mirror ACCOUNT_COLORS on the Rust side). */
export const ACCOUNT_COLORS = [
  "red",
  "orange",
  "yellow",
  "green",
  "teal",
  "blue",
  "purple",
  "pink",
  "gray",
] as const;
export type AccountColor = (typeof ACCOUNT_COLORS)[number];

/** An account as the frontend sees it: no cookie, metadata only. */
export interface AccountView {
  id: string;
  alias: string;
  userId: number | null;
  username: string | null;
  displayName: string | null;
  notes: string;
  color: string | null;
  tags: string[];
  group: string;
  /** Unix seconds. */
  createdAt: number;
  hasCookie: boolean;
}

/** Editable metadata of an account (what the "Edit" form sends back). */
export interface AccountMeta {
  alias: string;
  notes: string;
  color: string | null;
  tags: string[];
  group: string;
}

/** A running Roblox client (instances view). */
export interface Instance {
  pid: number;
  accountId: string | null;
  alias: string | null;
  placeId: number | null;
  launchedByRomulti: boolean;
  launchedAt: number | null;
  /** Client window minimized; null while it has no window yet (starting up). */
  minimized: boolean | null;
  /** Efficiency mode (low priority + EcoQoS); null when Windows denies the read. */
  efficiencyMode: boolean | null;
}

/** Settings editable from the UI. */
export interface SettingsView {
  locale: string;
  clientPath: string | null;
  launchStaggerMs: number;
  /** The window's close button hides RoMulti to the notification area instead of quitting. */
  closeToTray: boolean;
}

/** Launch target: opaque to the frontend (produced by link_resolve, passed back to launch). */
export type JoinTarget = { kind: string } & Record<string, unknown>;

export interface ResolvedLink {
  target: JoinTarget;
  placeId: number | null;
  serverType: string;
  gameName: string | null;
}

export interface LaunchResult {
  accountId: string;
  pid: number;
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
