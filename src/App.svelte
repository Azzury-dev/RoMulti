<script lang="ts">
  import { onMount } from "svelte";
  import {
    accountAddCookie,
    accountAddLogin,
    accountRemove,
    accountRevalidate,
    accountUpdate,
    accountsList,
    accountsReorder,
    appQuit,
    clientCheck,
    instanceClose,
    instanceSetEco,
    instancesList,
    launch,
    linkResolve,
    multiRetry,
    multiStatus,
    settingsGet,
    settingsSet,
    vaultStatus,
  } from "./lib/api";
  import { onMultiStatus } from "./lib/events";
  import type {
    AccountMeta,
    AccountView,
    Instance,
    MultiStatus,
    ResolvedLink,
    SettingsView,
    StoreStatus,
  } from "./lib/types";
  import MenuBar, { type Menu } from "./components/MenuBar.svelte";
  import NoticesBar from "./components/NoticesBar.svelte";
  import StatusBar from "./components/StatusBar.svelte";
  import AccountsTab from "./components/AccountsTab.svelte";
  import InstancesTab from "./components/InstancesTab.svelte";
  import EditAccountDialog from "./components/EditAccountDialog.svelte";
  import OptionsDialog from "./components/OptionsDialog.svelte";
  import AboutDialog from "./components/AboutDialog.svelte";

  // --- Global state ------------------------------------------------------
  let status = $state<MultiStatus | null>(null);
  let retrying = $state(false);

  let accounts = $state<AccountView[]>([]);
  let store = $state<StoreStatus | null>(null);
  let settings = $state<SettingsView | null>(null);

  let instances = $state<Instance[]>([]);
  let instancesError = $state<string | null>(null);
  let closingPid = $state<number | null>(null);
  let ecoPid = $state<number | null>(null);

  let resolved = $state<ResolvedLink | null>(null);
  let resolving = $state(false);
  let linkError = $state<string | null>(null);

  let selectedId = $state<string | null>(null);
  let busyId = $state<string | null>(null);
  let launchState = $state<Record<string, string>>({});

  let loginBusy = $state(false);
  let loginMessage = $state<string | null>(null);

  let tab = $state<"accounts" | "instances">("accounts");
  let dialog = $state<"options" | "about" | { edit: string } | null>(null);

  let hasCookieAccounts = $derived(accounts.some((a) => a.hasCookie));
  let canLaunchAll = $derived(resolved !== null && hasCookieAccounts && busyId === null);
  let editing = $derived.by(() => {
    const d = dialog;
    if (d && typeof d === "object") return accounts.find((a) => a.id === d.edit) ?? null;
    return null;
  });

  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

  // --- Loading -----------------------------------------------------------
  async function reloadAccounts() {
    [accounts, store] = await Promise.all([accountsList(), vaultStatus()]);
    if (selectedId && !accounts.some((a) => a.id === selectedId)) selectedId = null;
  }

  async function reloadInstances() {
    try {
      instances = await instancesList();
      instancesError = null;
    } catch (e) {
      instancesError = String(e);
    }
  }

  onMount(() => {
    const unlisten = onMultiStatus((s) => (status = s));
    multiStatus().then((s) => (status = s)).catch(() => {});
    reloadAccounts().catch((e) => (linkError = String(e)));
    reloadInstances();
    settingsGet().then((s) => (settings = s)).catch(() => {});

    const timer = setInterval(reloadInstances, 3000);
    return () => {
      clearInterval(timer);
      unlisten.then((stop) => stop());
    };
  });

  // --- Server / link -----------------------------------------------------
  async function resolveLink(input: string) {
    resolving = true;
    linkError = null;
    resolved = null;
    try {
      resolved = await linkResolve(input);
    } catch (e) {
      linkError = String(e);
    } finally {
      resolving = false;
    }
  }
  function clearLink() {
    resolved = null;
    linkError = null;
  }

  // --- Launching ---------------------------------------------------------
  async function launchOne(id: string) {
    if (!resolved) return;
    busyId = id;
    launchState = { ...launchState, [id]: "Launching…" };
    try {
      const result = await launch(id, resolved.target);
      launchState = { ...launchState, [id]: `Launched (PID ${result.pid})` };
      reloadInstances();
    } catch (e) {
      launchState = { ...launchState, [id]: `Failed: ${e}` };
    } finally {
      busyId = null;
    }
  }

  async function launchAll() {
    if (!resolved) return;
    const delay = settings?.launchStaggerMs ?? 0;
    const targets = accounts.filter((a) => a.hasCookie);
    // Outdated client or update in progress: no point trying account by account.
    try {
      await clientCheck();
    } catch (e) {
      for (const t of targets) launchState = { ...launchState, [t.id]: `Failed: ${e}` };
      return;
    }
    for (let i = 0; i < targets.length; i++) {
      await launchOne(targets[i].id);
      if (i < targets.length - 1 && delay > 0) await sleep(delay);
    }
  }

  // --- Account actions ---------------------------------------------------
  async function revalidate(id: string) {
    busyId = id;
    launchState = { ...launchState, [id]: "Checking…" };
    try {
      await accountRevalidate(id);
      launchState = { ...launchState, [id]: "Cookie valid" };
      await reloadAccounts();
    } catch (e) {
      launchState = { ...launchState, [id]: `${e}` };
    } finally {
      busyId = null;
    }
  }

  async function revalidateAll() {
    for (const a of accounts) {
      if (a.hasCookie) await revalidate(a.id);
    }
  }

  async function addAccount(cookie: string, alias: string) {
    if (cookie.trim() === "") return;
    busyId = "__add__";
    launchState = { ...launchState, __add__: "Checking the cookie…" };
    try {
      const added = await accountAddCookie(cookie, alias);
      await reloadAccounts();
      selectedId = added.id;
      launchState = { ...launchState, __add__: "" };
    } catch (e) {
      launchState = { ...launchState, __add__: `Could not add the account: ${e}` };
    } finally {
      busyId = null;
    }
  }

  async function addAccountLogin(alias: string) {
    loginBusy = true;
    loginMessage = "Login window open — sign in inside the Roblox window.";
    try {
      const added = await accountAddLogin(alias);
      await reloadAccounts();
      selectedId = added.id;
      loginMessage = `Account "${added.alias}" added.`;
    } catch (e) {
      loginMessage = `${e}`;
    } finally {
      loginBusy = false;
    }
  }

  async function removeAccount(id: string) {
    try {
      await accountRemove(id);
      await reloadAccounts();
    } catch (e) {
      linkError = String(e);
    }
  }

  async function updateAccount(id: string, meta: AccountMeta) {
    try {
      await accountUpdate(id, meta);
      await reloadAccounts();
      dialog = null;
    } catch (e) {
      linkError = String(e);
    }
  }

  async function reorder(order: string[]) {
    try {
      await accountsReorder(order);
      await reloadAccounts();
    } catch (e) {
      linkError = String(e);
    }
  }

  // --- Instances ---------------------------------------------------------
  async function closeInstance(pid: number) {
    closingPid = pid;
    try {
      await instanceClose(pid);
      await reloadInstances();
    } catch (e) {
      instancesError = String(e);
    } finally {
      closingPid = null;
    }
  }

  async function setEco(pid: number, eco: boolean) {
    ecoPid = pid;
    let error: string | null = null;
    try {
      await instanceSetEco(pid, eco);
    } catch (e) {
      error = String(e);
    }
    // Re-read in every case: the action may have applied partially. The error is set afterwards,
    // because a successful reload clears instancesError.
    await reloadInstances();
    if (error) instancesError = error;
    ecoPid = null;
  }

  async function closeAllInstances() {
    const pids = instances.map((i) => i.pid);
    for (const pid of pids) await closeInstance(pid);
  }

  // --- Settings ----------------------------------------------------------
  /** Returns the error message to show in the dialog, or null once it is saved. */
  async function saveSettings(next: SettingsView): Promise<string | null> {
    try {
      settings = await settingsSet(next);
      dialog = null;
      return null;
    } catch (e) {
      return String(e);
    }
  }

  // --- Multi-instance ----------------------------------------------------
  async function retry() {
    retrying = true;
    try {
      status = await multiRetry();
    } finally {
      retrying = false;
    }
  }

  // --- Menus -------------------------------------------------------------
  let menus = $derived<Menu[]>([
    {
      label: "File",
      items: [
        { label: "Refresh all", action: () => { reloadAccounts(); reloadInstances(); } },
        { separator: true },
        { label: "Quit", action: () => appQuit() },
      ],
    },
    {
      label: "Accounts",
      items: [
        { label: "Add an account…", action: () => (tab = "accounts") },
        { label: "Launch all", action: launchAll, disabled: !canLaunchAll },
        { label: "Revalidate all", action: revalidateAll, disabled: !hasCookieAccounts || busyId !== null },
      ],
    },
    {
      label: "View",
      items: [
        { label: "Accounts", action: () => (tab = "accounts"), checked: tab === "accounts" },
        { label: "Instances", action: () => (tab = "instances"), checked: tab === "instances" },
        { separator: true },
        { label: "Refresh instances", action: reloadInstances },
      ],
    },
    {
      label: "Tools",
      items: [{ label: "Options…", action: () => (dialog = "options"), disabled: settings === null }],
    },
    {
      label: "?",
      items: [{ label: "About RoMulti…", action: () => (dialog = "about") }],
    },
  ]);
</script>

<div class="app">
  <MenuBar {menus} />

  <div class="toolbar">
    <button class="tbtn" onclick={() => { reloadAccounts(); reloadInstances(); }}>Refresh</button>
    <span class="tsep"></span>
    <button class="tbtn" onclick={launchAll} disabled={!canLaunchAll}>Launch all</button>
    <button class="tbtn" onclick={revalidateAll} disabled={!hasCookieAccounts || busyId !== null}>
      Revalidate all
    </button>
    <span class="grow"></span>
    <button class="tbtn" onclick={() => (dialog = "options")} disabled={settings === null}>Options…</button>
  </div>

  <NoticesBar {status} {retrying} onRetry={retry} />

  <div class="tabs">
    <button class="tab" class:active={tab === "accounts"} onclick={() => (tab = "accounts")}>Accounts</button>
    <button class="tab" class:active={tab === "instances"} onclick={() => (tab = "instances")}>
      Instances{instances.length ? ` (${instances.length})` : ""}
    </button>
  </div>

  <div class="tabpanel">
    {#if tab === "accounts"}
      <AccountsTab
        {accounts}
        {store}
        {resolved}
        {resolving}
        {linkError}
        {busyId}
        {launchState}
        {selectedId}
        onResolve={resolveLink}
        onClearLink={clearLink}
        onSelect={(id) => (selectedId = id)}
        onLaunch={launchOne}
        onRevalidate={revalidate}
        onEdit={(id) => (dialog = { edit: id })}
        onRemove={removeAccount}
        onReorder={reorder}
        onAdd={addAccount}
        onAddLogin={addAccountLogin}
        {loginBusy}
        {loginMessage}
      />
    {:else}
      <InstancesTab
        {instances}
        {closingPid}
        {ecoPid}
        error={instancesError}
        onRefresh={reloadInstances}
        onClose={closeInstance}
        onCloseAll={closeAllInstances}
        onSetEco={setEco}
      />
    {/if}
  </div>

  <StatusBar
    {status}
    accountCount={accounts.length}
    instanceCount={instances.length}
    readOnly={store?.readOnlyReason ?? null}
  />
</div>

{#if dialog === "options" && settings}
  <OptionsDialog {settings} onSave={saveSettings} onClose={() => (dialog = null)} />
{:else if dialog === "about"}
  <AboutDialog dataDir={store?.dir ?? null} onClose={() => (dialog = null)} />
{:else if editing}
  <EditAccountDialog
    account={editing}
    onSave={(meta) => editing && updateAccount(editing.id, meta)}
    onClose={() => (dialog = null)}
  />
{/if}

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 4px 6px;
    background: var(--chrome);
    border-bottom: 1px solid var(--border);
  }

  .tbtn {
    background: transparent;
    border: 1px solid transparent;
    border-radius: 2px;
    padding: 3px 10px;
  }
  .tbtn:hover:not(:disabled) {
    background: #351f23;
    border-color: var(--accent);
  }

  .tsep {
    width: 1px;
    height: 18px;
    background: var(--border);
    margin: 0 2px;
  }

  .grow {
    flex: 1;
  }

  .tabpanel {
    flex: 1;
    min-height: 0;
    background: var(--client);
  }
</style>
