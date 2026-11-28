<script lang="ts">
  import type { AccountView, ResolvedLink, StoreStatus } from "../lib/types";
  import { swatchClass } from "../lib/colors";

  let {
    accounts,
    store,
    resolved,
    resolving,
    linkError,
    busyId,
    launchState,
    selectedId,
    onResolve,
    onClearLink,
    onSelect,
    onLaunch,
    onRevalidate,
    onEdit,
    onRemove,
    onReorder,
    onAdd,
    onAddLogin,
    loginBusy,
    loginMessage,
  }: {
    accounts: AccountView[];
    store: StoreStatus | null;
    resolved: ResolvedLink | null;
    resolving: boolean;
    linkError: string | null;
    busyId: string | null;
    launchState: Record<string, string>;
    selectedId: string | null;
    onResolve: (input: string) => void;
    onClearLink: () => void;
    onSelect: (id: string) => void;
    onLaunch: (id: string) => void;
    onRevalidate: (id: string) => void;
    onEdit: (id: string) => void;
    onRemove: (id: string) => void;
    onReorder: (order: string[]) => void;
    onAdd: (cookie: string, alias: string) => void;
    onAddLogin: (alias: string) => void;
    loginBusy: boolean;
    loginMessage: string | null;
  } = $props();

  let linkInput = $state("");
  let alias = $state("");
  let cookie = $state("");
  let addMethod = $state<"login" | "token">("login");
  let collapsed = $state<Record<string, boolean>>({});
  let confirmingRemove = $state(false);

  const dateFormat = new Intl.DateTimeFormat("en-US", {
    dateStyle: "short",
    timeStyle: "short",
  });

  // Grouping: named groups (alphabetical) then "Ungrouped", manual order within each group.
  let groups = $derived.by(() => {
    const names = [...new Set(accounts.map((a) => a.group))];
    const named = names.filter((n) => n !== "").sort((a, b) => a.localeCompare(b, "en"));
    const order = [...named, ...(names.includes("") ? [""] : [])];
    return order.map((name) => ({
      name,
      accounts: accounts.filter((a) => a.group === name),
    }));
  });

  let selected = $derived(accounts.find((a) => a.id === selectedId) ?? null);
  let canLaunch = $derived(resolved !== null);

  // The delete confirmation resets when the selected account changes.
  $effect(() => {
    void selectedId;
    confirmingRemove = false;
  });

  function submitLink() {
    if (linkInput.trim()) onResolve(linkInput.trim());
  }

  function move(id: string, dir: "up" | "down") {
    const idx = accounts.findIndex((a) => a.id === id);
    if (idx < 0) return;
    const grp = accounts[idx].group;
    let j = idx + (dir === "up" ? -1 : 1);
    while (j >= 0 && j < accounts.length && accounts[j].group !== grp) {
      j += dir === "up" ? -1 : 1;
    }
    if (j < 0 || j >= accounts.length) return;
    const order = accounts.map((a) => a.id);
    [order[idx], order[j]] = [order[j], order[idx]];
    onReorder(order);
  }

  function canMove(id: string, dir: "up" | "down"): boolean {
    const idx = accounts.findIndex((a) => a.id === id);
    if (idx < 0) return false;
    const grp = accounts[idx].group;
    let j = idx + (dir === "up" ? -1 : 1);
    while (j >= 0 && j < accounts.length && accounts[j].group !== grp) {
      j += dir === "up" ? -1 : 1;
    }
    return j >= 0 && j < accounts.length;
  }

  function submitAdd(event: SubmitEvent) {
    event.preventDefault();
    const value = cookie;
    cookie = "";
    const a = alias;
    alias = "";
    onAdd(value, a);
  }

  function doRemove() {
    if (!selected) return;
    if (!confirmingRemove) {
      confirmingRemove = true;
      return;
    }
    confirmingRemove = false;
    onRemove(selected.id);
  }
</script>

<div class="accounts">
  <fieldset class="group server">
    <legend>Server / link</legend>
    <div class="row">
      <input
        type="text"
        class="grow"
        placeholder="Paste a link: private server, share link, game link, placeId…"
        bind:value={linkInput}
        onkeydown={(e) => e.key === "Enter" && submitLink()}
        disabled={resolving}
      />
      <button onclick={submitLink} disabled={resolving || linkInput.trim() === ""}>
        {resolving ? "Parsing…" : "Parse"}
      </button>
      {#if resolved}
        <button class="small" onclick={onClearLink} title="Forget the target">Clear</button>
      {/if}
    </div>
    {#if resolved}
      <div class="resolved">
        <span class="light"></span>
        <strong>{resolved.gameName ?? "Game"}</strong>
        <span class="muted">· {resolved.serverType}</span>
        {#if resolved.placeId}<span class="muted">· placeId {resolved.placeId}</span>{/if}
      </div>
    {/if}
    {#if linkError}<div class="msgbar error inline"><span>⛔</span><span>{linkError}</span></div>{/if}
    {#if !resolved && !linkError}
      <div class="hint">Parse a link to enable the "Launch" button. Accounts can be managed without one.</div>
    {/if}
  </fieldset>

  <div class="columns">
    <div class="left">
      <fieldset class="group list-group">
        <legend>Accounts ({accounts.length})</legend>
        {#if store?.readOnlyReason}
          <div class="msgbar error inline"><span>⛔</span><span>Read-only: {store.readOnlyReason}</span></div>
        {/if}
        {#if accounts.length === 0}
          <p class="muted empty">No accounts yet. Add one below.</p>
        {:else}
          <div class="listview">
            {#each groups as grp (grp.name)}
              <div
                class="lv-group-header"
                role="button"
                tabindex="0"
                onclick={() => (collapsed[grp.name] = !collapsed[grp.name])}
                onkeydown={(e) => e.key === "Enter" && (collapsed[grp.name] = !collapsed[grp.name])}
              >
                <span class="chev">{collapsed[grp.name] ? "▸" : "▾"}</span>
                {grp.name === "" ? "Ungrouped" : grp.name}
                <span class="muted">({grp.accounts.length})</span>
              </div>
              {#if !collapsed[grp.name]}
                {#each grp.accounts as account (account.id)}
                  <div
                    class="lv-item"
                    class:selected={account.id === selectedId}
                    role="button"
                    tabindex="0"
                    onclick={() => onSelect(account.id)}
                    onkeydown={(e) => e.key === "Enter" && onSelect(account.id)}
                  >
                    <span class="swatch {swatchClass(account.color)}"></span>
                    <span class="who">
                      <span class="alias">{account.alias}</span>
                      {#if account.username}
                        <span class="muted sub">@{account.username}</span>
                      {/if}
                    </span>
                    {#if !account.hasCookie}<span class="tag missing">cookie missing</span>{/if}
                    {#if launchState[account.id]}<span class="ls">{launchState[account.id]}</span>{/if}
                  </div>
                {/each}
              {/if}
            {/each}
          </div>
        {/if}
      </fieldset>

      <fieldset class="group add-group">
        <legend>Add an account</legend>

        <div class="row">
          <input type="text" class="grow" placeholder="Alias (optional)" maxlength="64" bind:value={alias} />
        </div>

        <div class="methods">
          <button
            class:sel={addMethod === "login"}
            onclick={() => (addMethod = "login")}
            disabled={loginBusy}
          >
            Roblox login
          </button>
          <button
            class:sel={addMethod === "token"}
            onclick={() => (addMethod = "token")}
            disabled={loginBusy}
          >
            Paste cookie
          </button>
        </div>

        {#if addMethod === "login"}
          <div class="row">
            <button class="default" onclick={() => onAddLogin(alias)} disabled={loginBusy}>
              {loginBusy ? "Signing in…" : "Open the Roblox login page"}
            </button>
          </div>
          <div class="hint">
            A window shows the <strong>real Roblox page</strong>: username, password, 2FA. RoMulti
            has no access to any of it; it only picks up the session (an encrypted cookie). Your
            password never passes through RoMulti.
          </div>
          {#if loginMessage}<div class="hint login-msg">{loginMessage}</div>{/if}
        {:else}
          <form onsubmit={submitAdd}>
            <div class="row">
              <input
                type="password"
                class="grow"
                placeholder="Cookie .ROBLOSECURITY"
                autocomplete="off"
                spellcheck="false"
                bind:value={cookie}
              />
              <button type="submit" class="default" disabled={cookie.trim() === ""}>Add</button>
            </div>
            <div class="hint">
              The cookie is checked against Roblox, encrypted (DPAPI), then wiped from memory. It is
              never shown again.
            </div>
          </form>
        {/if}
      </fieldset>
    </div>

    <fieldset class="group details">
      <legend>Selected account</legend>
      {#if !selected}
        <p class="muted empty">Select an account from the list.</p>
      {:else}
        <div class="det-head">
          <span class="swatch {swatchClass(selected.color)}"></span>
          <span class="det-alias">{selected.alias}</span>
        </div>
        {#if selected.username}
          <div class="det-id selectable">
            @{selected.username} · {selected.displayName}
            {#if selected.userId}<span class="muted">(id {selected.userId})</span>{/if}
          </div>
        {:else}
          <div class="muted">Identity unknown — click "Revalidate".</div>
        {/if}

        <dl>
          <dt>Group</dt>
          <dd>{selected.group || "—"}</dd>
          <dt>Tags</dt>
          <dd class="tags">
            {#if selected.tags.length}
              {#each selected.tags as t (t)}<span class="tag">{t}</span>{/each}
            {:else}—{/if}
          </dd>
          <dt>Added</dt>
          <dd>{dateFormat.format(selected.createdAt * 1000)}</dd>
          <dt>Cookie</dt>
          <dd>{selected.hasCookie ? "present (encrypted)" : "missing"}</dd>
        </dl>

        {#if selected.notes}
          <div class="notes selectable">{selected.notes}</div>
        {/if}

        {#if launchState[selected.id]}
          <div class="ls-big">{launchState[selected.id]}</div>
        {/if}

        <div class="actions">
          <button
            class="default"
            onclick={() => onLaunch(selected.id)}
            disabled={!canLaunch || !selected.hasCookie || busyId !== null}
            title={canLaunch ? "" : "Parse a server link first"}
          >
            Launch
          </button>
          <button onclick={() => onRevalidate(selected.id)} disabled={busyId !== null}>Revalidate</button>
          <button onclick={() => onEdit(selected.id)}>Edit…</button>
        </div>
        <div class="actions">
          <button class="small" onclick={() => move(selected.id, "up")} disabled={!canMove(selected.id, "up")}>▲ Move up</button>
          <button class="small" onclick={() => move(selected.id, "down")} disabled={!canMove(selected.id, "down")}>▼ Move down</button>
          <span class="grow"></span>
          <button class="small danger" onclick={doRemove}>
            {confirmingRemove ? "Confirm deletion" : "Delete"}
          </button>
        </div>
      {/if}
    </fieldset>
  </div>
</div>

<style>
  .accounts {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    height: 100%;
    overflow: auto;
  }

  .group {
    display: flex;
    flex-direction: column;
  }

  .columns {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    align-items: flex-start;
  }

  .left {
    flex: 1 1 380px;
    min-width: 320px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .details {
    flex: 0 1 330px;
    min-width: 280px;
  }

  .grow {
    flex: 1;
  }

  .resolved {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 8px;
  }

  .light {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--ok);
    flex: none;
  }

  .listview {
    max-height: 340px;
  }

  .chev {
    width: 12px;
  }

  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .alias {
    font-weight: 600;
  }
  .sub {
    font-size: 11px;
  }

  .tag.missing {
    color: var(--warn);
    border-color: var(--warn-border);
    background: var(--warn-bg);
  }

  .ls {
    font-size: 11px;
    color: var(--accent-dark);
  }

  .ls-big {
    margin-top: 8px;
    color: var(--accent-dark);
  }

  .empty {
    padding: 10px 2px;
  }

  .inline {
    margin-top: 8px;
  }

  .det-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .det-alias {
    font-size: 14px;
    font-weight: 600;
  }
  .det-id {
    margin-top: 2px;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 12px;
    margin: 10px 0 0;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
  }
  dd.tags {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
  }

  .notes {
    margin-top: 10px;
    padding: 6px 8px;
    background: #0e0e11;
    border: 1px solid var(--border);
    white-space: pre-wrap;
    max-height: 120px;
    overflow: auto;
  }

  .actions {
    display: flex;
    gap: 6px;
    margin-top: 10px;
    align-items: center;
  }

  button.danger {
    border-color: var(--error-border);
    color: var(--error);
  }
  button.danger:hover:not(:disabled) {
    background: var(--error-bg);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .add-group .row {
    margin-bottom: 6px;
  }

  .methods {
    display: flex;
    margin: 4px 0 8px;
  }
  .methods button {
    border-radius: 0;
    border-right-width: 0;
  }
  .methods button:first-child {
    border-radius: 2px 0 0 2px;
  }
  .methods button:last-child {
    border-radius: 0 2px 2px 0;
    border-right-width: 1px;
  }
  .methods button.sel {
    background: var(--sel-bg);
    border-color: var(--accent);
    color: var(--text);
    font-weight: 600;
  }

  .login-msg {
    margin-top: 6px;
    color: var(--text);
  }

  p {
    margin: 0;
  }
</style>
