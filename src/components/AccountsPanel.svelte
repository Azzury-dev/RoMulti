<script lang="ts">
  // Version minimale de l'étape 2 (ajout par cookie, liste, suppression). L'interface complète
  // des comptes arrive aux étapes 5 et 6.
  import { onMount } from "svelte";
  import { accountAddCookie, accountRemove, accountsList, vaultStatus } from "../lib/api";
  import type { AccountView, StoreStatus } from "../lib/types";

  let accounts = $state<AccountView[]>([]);
  let store = $state<StoreStatus | null>(null);
  let alias = $state("");
  let cookie = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let confirmingId = $state<string | null>(null);

  const dateFormat = new Intl.DateTimeFormat("fr-FR", { dateStyle: "short", timeStyle: "short" });

  async function reload() {
    [accounts, store] = await Promise.all([accountsList(), vaultStatus()]);
  }

  onMount(() => {
    reload().catch((e) => (error = String(e)));
  });

  async function add(event: SubmitEvent) {
    event.preventDefault();
    // Le champ est vidé avant même l'envoi : le cookie ne reste pas affiché ni dans l'état.
    const value = cookie;
    cookie = "";
    busy = true;
    error = null;
    try {
      await accountAddCookie(value, alias);
      alias = "";
      await reload();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function remove(id: string) {
    if (confirmingId !== id) {
      confirmingId = id;
      return;
    }
    confirmingId = null;
    error = null;
    try {
      await accountRemove(id);
      await reload();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<section class="panel">
  <header>
    <h2>Comptes</h2>
    {#if store}
      <span class="muted">
        Coffre : {store.cookies} cookie{store.cookies > 1 ? "s" : ""} chiffré{store.cookies > 1
          ? "s"
          : ""} (DPAPI)
      </span>
    {/if}
  </header>

  {#if store?.readOnlyReason}
    <p class="banner error">
      Stockage en lecture seule : {store.readOnlyReason}
    </p>
  {/if}

  {#if accounts.length === 0}
    <p class="muted">Aucun compte enregistré.</p>
  {:else}
    <ul class="list">
      {#each accounts as account (account.id)}
        <li>
          <div class="who">
            <span class="alias">{account.alias}</span>
            <span class="muted small">ajouté le {dateFormat.format(account.createdAt * 1000)}</span>
          </div>
          <span class="badge" class:missing={!account.hasCookie}>
            {account.hasCookie ? "cookie chiffré" : "cookie manquant"}
          </span>
          <button class:danger={confirmingId === account.id} onclick={() => remove(account.id)}>
            {confirmingId === account.id ? "Confirmer la suppression" : "Supprimer"}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <form onsubmit={add}>
    <h3>Ajouter un compte (coller le cookie, mode avancé)</h3>
    <div class="row">
      <input
        type="text"
        placeholder="Alias (facultatif)"
        maxlength="64"
        bind:value={alias}
        disabled={busy}
      />
      <input
        type="password"
        placeholder="Cookie .ROBLOSECURITY"
        autocomplete="off"
        spellcheck="false"
        bind:value={cookie}
        disabled={busy}
      />
      <button type="submit" disabled={busy || cookie.trim() === ""}>
        {busy ? "Chiffrement…" : "Ajouter"}
      </button>
    </div>
    <p class="muted small">
      Le cookie est envoyé une seule fois au cœur de l'app, chiffré avec DPAPI, puis effacé. Il
      n'est jamais réaffiché.
    </p>
  </form>

  {#if error}
    <p class="banner error">{error}</p>
  {/if}

  {#if store}
    <p class="muted small">Dossier de données : <code>{store.dir}</code></p>
  {/if}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    max-width: 820px;
    margin-top: 24px;
  }

  header {
    display: flex;
    align-items: baseline;
    gap: var(--gap);
  }

  h2 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
  }

  h3 {
    margin: 0 0 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .list li {
    display: flex;
    align-items: center;
    gap: var(--gap);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 14px;
  }

  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
  }

  .alias {
    font-weight: 600;
  }

  .badge {
    font-size: 12px;
    padding: 2px 10px;
    border-radius: 999px;
    border: 1px solid var(--ok);
    color: var(--ok);
  }

  .badge.missing {
    border-color: var(--warn);
    color: var(--warn);
  }

  form {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 12px 14px;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  input {
    font: inherit;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 6px 10px;
    min-width: 0;
  }

  input[type="text"] {
    flex: 1;
  }

  input[type="password"] {
    flex: 2;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  button.danger {
    border-color: var(--danger);
    color: var(--danger);
  }

  .banner.error {
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--radius);
    border: 1px solid var(--danger);
    color: var(--danger);
  }

  .muted {
    color: var(--text-muted);
  }

  .small {
    font-size: 12px;
    margin: 6px 0 0;
  }

  p {
    margin: 0;
  }
</style>
