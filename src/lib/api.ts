// The only file that calls invoke(): the complete list of what the frontend can ask for.
import { invoke } from "@tauri-apps/api/core";
import type {
  AccountMeta,
  AccountView,
  Instance,
  JoinTarget,
  LaunchResult,
  MultiStatus,
  ResolvedLink,
  SettingsView,
  StoreStatus,
} from "./types";

export const multiStatus = () => invoke<MultiStatus>("multi_status");
export const multiRetry = () => invoke<MultiStatus>("multi_retry");

export const accountsList = () => invoke<AccountView[]>("accounts_list");
/** The cookie travels to Rust exactly once, which encrypts it; it never comes back. */
export const accountAddCookie = (cookie: string, alias: string) =>
  invoke<AccountView>("account_add_cookie", { cookie, alias });
/** Opens the real Roblox login page; resolves once the account has been added. */
export const accountAddLogin = (alias: string) =>
  invoke<AccountView>("account_add_login", { alias });
export const accountRevalidate = (id: string) =>
  invoke<AccountView>("account_revalidate", { id });
export const accountUpdate = (id: string, meta: AccountMeta) =>
  invoke<AccountView>("account_update", { id, ...meta });
export const accountsReorder = (order: string[]) =>
  invoke<void>("accounts_reorder", { order });
export const accountRemove = (id: string) => invoke<void>("account_remove", { id });
export const vaultStatus = () => invoke<StoreStatus>("vault_status");

export const linkResolve = (input: string) => invoke<ResolvedLink>("link_resolve", { input });
export const launch = (accountId: string, target: JoinTarget) =>
  invoke<LaunchResult>("launch", { accountId, target });
/** Outdated client or update in progress -> error. `launch` runs this check too. */
export const clientCheck = () => invoke<void>("client_check");

export const instancesList = () => invoke<Instance[]>("instances_list");
export const instanceClose = (pid: number) => invoke<void>("instance_close", { pid });
/** Eco mode: minimized window + efficiency mode; `eco = false` goes back to normal. */
export const instanceSetEco = (pid: number, eco: boolean) =>
  invoke<void>("instance_set_eco", { pid, eco });

export const settingsGet = () => invoke<SettingsView>("settings_get");
export const settingsSet = (settings: SettingsView) =>
  invoke<SettingsView>("settings_set", { ...settings });

/** Actually quits RoMulti (the window's close button may only hide it). */
export const appQuit = () => invoke<void>("app_quit");
