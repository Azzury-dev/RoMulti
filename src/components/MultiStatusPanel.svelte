<script lang="ts">
  import type { LaunchMode, MultiStatus, ObjectState } from "../lib/types";

  let {
    status,
    retrying,
    onRetry,
  }: { status: MultiStatus; retrying: boolean; onRetry: () => void } = $props();

  const stateLabels: Record<ObjectState, string> = {
    pending: "Pas encore tenté",
    held: "Détenu par RoMulti",
    free: "Libre (relâché)",
    alreadyExists: "Déjà créé par un autre programme",
    takenByOtherType: "Pris par un objet d'un autre type (Roblox)",
    failed: "Erreur Windows",
  };

  const modeLabels: Record<LaunchMode, string> = {
    tray: "arrière-plan (--launch-to-tray)",
    normal: "fenêtre normale",
    unknown: "mode inconnu",
  };
</script>

<section class="panel">
  <div class="notices">
    {#each status.notices as notice (notice.title + notice.detail)}
      <article class="notice {notice.level}">
        <h2>{notice.title}</h2>
        <p>{notice.detail}</p>
        {#if notice.steps.length > 0}
          <ol>
            {#each notice.steps as step (step)}
              <li>{step}</li>
            {/each}
          </ol>
        {/if}
      </article>
    {/each}
  </div>

  {#if !status.active}
    <div class="actions">
      <button onclick={onRetry} disabled={retrying}>
        {retrying ? "Nouvelle tentative…" : "Réessayer maintenant"}
      </button>
    </div>
  {/if}

  <details>
    <summary>Détails techniques</summary>

    <h3>Objets nommés</h3>
    <table>
      <thead>
        <tr><th>Nom</th><th>Type créé</th><th>État</th></tr>
      </thead>
      <tbody>
        {#each status.objects as object (object.name)}
          <tr>
            <td><code>{object.name}</code></td>
            <td>{object.kind}</td>
            <td class="state {object.state}">
              {stateLabels[object.state]}{object.errorCode !== null ? ` ${object.errorCode}` : ""}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>

    <h3>Process Roblox détectés</h3>
    {#if status.robloxProcesses.length === 0}
      <p class="muted">Aucun.</p>
    {:else}
      <ul>
        {#each status.robloxProcesses as proc (proc.pid)}
          <li>PID <code>{proc.pid}</code> : {modeLabels[proc.launchMode]}</li>
        {/each}
      </ul>
    {/if}

    <h3>Démarrage automatique de Roblox</h3>
    {#if status.autostart.length === 0}
      <p class="muted">Aucune entrée trouvée.</p>
    {:else}
      <ul>
        {#each status.autostart as entry (entry.location + entry.name)}
          <li>
            <code>{entry.name}</code> ({entry.location}) :
            {entry.enabled ? "activée" : "désactivée"}
          </li>
        {/each}
      </ul>
    {/if}
  </details>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 820px;
  }

  .notices {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }

  .notice {
    background: var(--surface);
    border: 1px solid var(--border);
    border-left: 4px solid var(--border);
    border-radius: var(--radius);
    padding: 12px 16px;
  }

  .notice.ok {
    border-left-color: var(--ok);
  }

  .notice.warn {
    border-left-color: var(--warn);
  }

  .notice.error {
    border-left-color: var(--danger);
  }

  h2 {
    margin: 0 0 4px;
    font-size: 15px;
    font-weight: 600;
  }

  h3 {
    margin: 16px 0 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  p {
    margin: 0;
  }

  ol {
    margin: 8px 0 0;
    padding-left: 22px;
  }

  li + li {
    margin-top: 2px;
  }

  details {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 16px;
  }

  summary {
    cursor: pointer;
    color: var(--text-muted);
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    text-align: left;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
  }

  th {
    color: var(--text-muted);
    font-weight: 500;
  }

  .state.held {
    color: var(--ok);
  }

  .state.alreadyExists,
  .state.takenByOtherType,
  .state.failed {
    color: var(--warn);
  }

  ul {
    margin: 0;
    padding-left: 20px;
  }

  .muted {
    color: var(--text-muted);
  }
</style>
