<script lang="ts">
  import { onMount } from "svelte";
  import {
    accountAddCookie,
    accountRemove,
    accountRevalidate,
    accountsList,
    launch,
    linkResolve,
    vaultStatus,
  } from "../lib/api";
  import type { AccountView, ResolvedLink, StoreStatus } from "../lib/types";

  let accounts = $state<AccountView[]>([]);
  let store = $state<StoreStatus | null>(null);

  // Serveur / lien.
  let linkInput = $state("");
  let resolved = $state<ResolvedLink | null>(null);
  let resolving = $state(false);
  let linkError = $state<string | null>(null);

  // Ajout de compte.
  let alias = $state("");
  let cookie = $state("");
  let adding = $state(false);
  let addError = $state<string | null>(null);

  // État par compte (lancement / revalidation / confirmation de suppression).
  let launchState = $state<Record<string, string>>({});
  let busyId = $state<string | null>(null);
  let confirmingId = $state<string | null>(null);

  const dateFormat = new Intl.DateTimeFormat("fr-FR", { dateStyle: "short", timeStyle: "short" });

  async function reload() {
    [accounts, store] = await Promise.all([accountsList(), vaultStatus()]);
  }

  onMount(() => {
    reload().catch((e) => (addError = String(e)));
  });

  async function resolveLink() {
    resolving = true;
    linkError = null;
    resolved = null;
    try {
      resolved = await linkResolve(linkInput);
    } catch (e) {
      linkError = String(e);
    } finally {
      resolving = false;
    }
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const value = cookie;
    cookie = "";
    adding = true;
    addError = null;
    try {
      await accountAddCookie(value, alias);
      alias = "";
      await reload();
    } catch (e) {
      addError = String(e);
    } finally {
      adding = false;
    }
  }

  async function launchOne(id: string) {
    if (!resolved) return;
    busyId = id;
    launchState = { ...launchState, [id]: "Lancement…" };
    try {
      const result = await launch(id, resolved.target);
      launchState = { ...launchState, [id]: `Lancé (PID ${result.pid})` };
    } catch (e) {
      launchState = { ...launchState, [id]: `Échec : ${e}` };
    } finally {
      busyId = null;
    }
  }

  async function launchAll() {
    for (const account of accounts) {
      if (account.hasCookie) {
        // Séquentiel : évite de saturer Roblox (le lancement échelonné configurable viendra plus tard).
        await launchOne(account.id);
      }
    }
  }

  async function revalidate(id: string) {
    busyId = id;
    launchState = { ...launchState, [id]: "Vérification…" };
    try {
      await accountRevalidate(id);
      launchState = { ...launchState, [id]: "Cookie valide" };
      await reload();
    } catch (e) {
      launchState = { ...launchState, [id]: `${e}` };
    } finally {
      busyId = null;
    }
  }

  async function remove(id: string) {
    if (confirmingId !== id) {
      confirmingId = id;
      return;
    }
    confirmingId = null;
    try {
      await accountRemove(id);
      await reload();
    } catch (e) {
      addError = String(e);
    }
  }

  let canLaunch = $derived(resolved !== null);
  let hasCookieAccounts = $derived(accounts.some((a) => a.hasCookie));
</script>

<section class="panel">
  <!-- Serveur -->
  <div class="card">
    <h2>Serveur</h2>
    <div class="row">
      <input
        type="text"
        placeholder="Coller un lien (serveur privé, lien de partage, lien de jeu, placeId…)"
        bind:value={linkInput}
        onkeydown={(e) => e.key === "Enter" && linkInput.trim() && resolveLink()}
        disabled={resolving}
      />
      <button onclick={resolveLink} disabled={resolving || linkInput.trim() === ""}>
        {resolving ? "Analyse…" : "Analyser"}
      </button>
    </div>
    {#if resolved}
      <p class="detected">
        <span class="ok-dot"></span>
        {resolved.gameName ?? "Jeu"}
        <span class="muted">· {resolved.serverType}</span>
        {#if resolved.placeId}<span class="muted">· placeId {resolved.placeId}</span>{/if}
      </p>
    {/if}
    {#if linkError}<p class="banner error">{linkError}</p>{/if}
  </div>

  <!-- Comptes -->
  <div class="card">
    <header>
      <h2>Comptes</h2>
      <span class="spacer"></span>
      {#if store}<span class="muted">{store.cookies} cookie(s) chiffré(s) · DPAPI</span>{/if}
      <button onclick={launchAll} disabled={!canLaunch || !hasCookieAccounts || busyId !== null}>
        Lancer tous les comptes
      </button>
    </header>

    {#if store?.readOnlyReason}
      <p class="banner error">Stockage en lecture seule : {store.readOnlyReason}</p>
    {/if}

    {#if accounts.length === 0}
      <p class="muted">Aucun compte. Ajoutez-en un ci-dessous.</p>
    {:else}
      <ul class="list">
        {#each accounts as account (account.id)}
          <li>
            <div class="who">
              <span class="alias">{account.alias}</span>
              {#if account.username}
                <span class="muted small">@{account.username} · {account.displayName}</span>
              {:else}
                <span class="muted small">ajouté le {dateFormat.format(account.createdAt * 1000)}</span>
              {/if}
              {#if launchState[account.id]}
                <span class="launch-state">{launchState[account.id]}</span>
              {/if}
            </div>

            {#if !account.hasCookie}
              <span class="badge missing">cookie manquant</span>
            {/if}
            <button
              class="primary"
              onclick={() => launchOne(account.id)}
              disabled={!canLaunch || !account.hasCookie || busyId !== null}
              title={canLaunch ? "" : "Analysez d'abord un lien de serveur"}
            >
              Lancer
            </button>
            <button onclick={() => revalidate(account.id)} disabled={busyId !== null}>
              Revalider
            </button>
            <button
              class:danger={confirmingId === account.id}
              onclick={() => remove(account.id)}
              disabled={busyId !== null}
            >
              {confirmingId === account.id ? "Confirmer" : "Supprimer"}
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <form onsubmit={add}>
      <h3>Ajouter un compte (coller le cookie)</h3>
      <div class="row">
        <input type="text" placeholder="Alias (facultatif)" maxlength="64" bind:value={alias} disabled={adding} />
        <input
          type="password"
          placeholder="Cookie .ROBLOSECURITY"
          autocomplete="off"
          spellcheck="false"
          bind:value={cookie}
          disabled={adding}
        />
        <button type="submit" disabled={adding || cookie.trim() === ""}>
          {adding ? "Vérification…" : "Ajouter"}
        </button>
      </div>
      <p class="muted small">
        Le cookie est vérifié auprès de Roblox, chiffré avec DPAPI, puis effacé de la mémoire. Il
        n'est jamais réaffiché.
      </p>
      {#if addError}<p class="banner error">{addError}</p>{/if}
    </form>
  </div>

  {#if store}
    <p class="muted small">Dossier de données : <code>{store.dir}</code></p>
  {/if}
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
    max-width: 860px;
    margin-top: 20px;
  }

  .card {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 14px 16px;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--gap);
    margin-bottom: 10px;
  }

  .spacer {
    flex: 1;
  }

  h2 {
    margin: 0 0 10px;
    font-size: 16px;
    font-weight: 600;
  }

  header h2 {
    margin: 0;
  }

  h3 {
    margin: 14px 0 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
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
    padding: 7px 10px;
    min-width: 0;
    flex: 1;
  }

  input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .detected {
    margin: 10px 0 0;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ok-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ok);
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
    gap: 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 12px;
  }

  .who {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .alias {
    font-weight: 600;
  }

  .launch-state {
    font-size: 12px;
    color: var(--accent);
  }

  .badge.missing {
    font-size: 12px;
    padding: 2px 10px;
    border-radius: 999px;
    border: 1px solid var(--warn);
    color: var(--warn);
  }

  button.primary {
    border-color: var(--accent);
    color: var(--accent);
  }

  button.danger {
    border-color: var(--danger);
    color: var(--danger);
  }

  form {
    border-top: 1px solid var(--border);
    margin-top: 14px;
    padding-top: 4px;
  }

  .banner.error {
    margin: 10px 0 0;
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
  }

  p {
    margin: 0;
  }
</style>
