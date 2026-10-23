<script lang="ts">
  import { onMount } from "svelte";
  import { multiRetry, multiStatus } from "./lib/api";
  import { onMultiStatus } from "./lib/events";
  import type { MultiStatus } from "./lib/types";
  import AccountsPanel from "./components/AccountsPanel.svelte";
  import MultiStatusPanel from "./components/MultiStatusPanel.svelte";
  import TopBar from "./components/TopBar.svelte";

  let status = $state<MultiStatus | null>(null);
  let retrying = $state(false);
  let error = $state<string | null>(null);

  onMount(() => {
    const unlisten = onMultiStatus((s) => (status = s));
    multiStatus()
      .then((s) => (status = s))
      .catch((e) => (error = String(e)));
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  async function retry() {
    retrying = true;
    try {
      status = await multiRetry();
    } catch (e) {
      error = String(e);
    } finally {
      retrying = false;
    }
  }
</script>

<div class="layout">
  <TopBar {status} />

  <main>
    {#if error}
      <p class="error">Erreur : {error}</p>
    {/if}
    {#if status}
      <MultiStatusPanel {status} {retrying} onRetry={retry} />
    {:else if !error}
      <p class="muted">Chargement…</p>
    {/if}
    <AccountsPanel />
  </main>
</div>

<style>
  .layout {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  main {
    flex: 1;
    overflow: auto;
    padding: 16px;
  }

  .muted {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }
</style>
