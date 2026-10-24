// Seul fichier qui appelle invoke() : la liste complète de ce que le frontend peut demander.
import { invoke } from "@tauri-apps/api/core";
import type {
  AccountView,
  JoinTarget,
  LaunchResult,
  MultiStatus,
  ResolvedLink,
  StoreStatus,
} from "./types";

export const multiStatus = () => invoke<MultiStatus>("multi_status");
export const multiRetry = () => invoke<MultiStatus>("multi_retry");

export const accountsList = () => invoke<AccountView[]>("accounts_list");
/** Le cookie part une seule fois vers Rust, qui le chiffre ; il ne revient jamais. */
export const accountAddCookie = (cookie: string, alias: string) =>
  invoke<AccountView>("account_add_cookie", { cookie, alias });
export const accountRevalidate = (id: string) =>
  invoke<AccountView>("account_revalidate", { id });
export const accountRemove = (id: string) => invoke<void>("account_remove", { id });
export const vaultStatus = () => invoke<StoreStatus>("vault_status");

export const linkResolve = (input: string) => invoke<ResolvedLink>("link_resolve", { input });
export const launch = (accountId: string, target: JoinTarget) =>
  invoke<LaunchResult>("launch", { accountId, target });
