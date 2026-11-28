<script lang="ts">
  import type { Instance } from "../lib/types";

  let {
    instances,
    closingPid,
    ecoPid,
    error,
    onRefresh,
    onClose,
    onCloseAll,
    onSetEco,
  }: {
    instances: Instance[];
    closingPid: number | null;
    ecoPid: number | null;
    error: string | null;
    onRefresh: () => void;
    onClose: (pid: number) => void;
    onCloseAll: () => void;
    onSetEco: (pid: number, eco: boolean) => void;
  } = $props();

  const timeFormat = new Intl.DateTimeFormat("en-US", { timeStyle: "medium" });
  let busy = $derived(closingPid !== null || ecoPid !== null);

  type RenderState = { label: string; detail: string; kind: "normal" | "eco" | "partial" | "none" };

  /** Eco mode = minimized window AND efficiency mode. A partial state comes from an action taken
   *  outside RoMulti (the window reopened by hand, for example). */
  function renderState(inst: Instance): RenderState {
    if (inst.minimized === null) {
      return { label: "—", detail: "The client has no window yet.", kind: "none" };
    }
    const efficiency = inst.efficiencyMode === true;
    if (inst.minimized && efficiency) {
      return { label: "Eco", detail: "Window minimized, efficiency mode on.", kind: "eco" };
    }
    if (!inst.minimized && !efficiency) {
      return { label: "Normal", detail: "Window open, normal priority.", kind: "normal" };
    }
    return {
      label: "Partial",
      detail: inst.minimized
        ? "Window minimized, but normal priority."
        : "Efficiency mode on, but the window is open.",
      kind: "partial",
    };
  }
</script>

<div class="instances">
  <div class="bar">
    <button class="small" onclick={onRefresh} disabled={busy}>Refresh</button>
    <button class="small danger" onclick={onCloseAll} disabled={busy || instances.length === 0}>
      Close all
    </button>
    <span class="grow"></span>
    <span class="muted">{instances.length} client{instances.length > 1 ? "s" : ""}</span>
  </div>

  {#if error}
    <div class="msgbar error"><span>⛔</span><span>{error}</span></div>
  {/if}

  <fieldset class="group">
    <legend>Running Roblox clients</legend>
    {#if instances.length === 0}
      <p class="muted empty">No Roblox client running.</p>
    {:else}
      <table class="grid">
        <thead>
          <tr>
            <th>PID</th>
            <th>Account</th>
            <th>Source</th>
            <th>Launched</th>
            <th>Render</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each instances as inst (inst.pid)}
            {@const render = renderState(inst)}
            <tr class:external={!inst.launchedByRomulti}>
              <td><code>{inst.pid}</code></td>
              <td>
                {#if inst.launchedByRomulti}
                  {inst.alias}
                  {#if inst.placeId}<span class="muted">· placeId {inst.placeId}</span>{/if}
                {:else}
                  <span class="muted">external client (not launched by RoMulti)</span>
                {/if}
              </td>
              <td>{inst.launchedByRomulti ? "RoMulti" : "external"}</td>
              <td>{inst.launchedAt ? timeFormat.format(inst.launchedAt * 1000) : "—"}</td>
              <td class="render {render.kind}" title={render.detail}>{render.label}</td>
              <td>
                <div class="actions">
                  <button
                    class="small"
                    onclick={() => onSetEco(inst.pid, render.kind !== "eco")}
                    disabled={busy || render.kind === "none"}
                  >
                    {ecoPid === inst.pid ? "…" : render.kind === "eco" ? "Normal" : "Eco mode"}
                  </button>
                  <button class="small danger" onclick={() => onClose(inst.pid)} disabled={busy}>
                    {closingPid === inst.pid ? "…" : "Close"}
                  </button>
                </div>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
    <div class="hint">
      "Eco mode" minimizes the client window without activating it and switches the process to
      efficiency mode (low priority + EcoQoS, like the green leaf in Task Manager). Rendering is
      not turned off: Roblox decides whether it keeps drawing a minimized window. Measure the gain
      in Task Manager's GPU column.
    </div>
    <div class="hint">
      "Close" terminates the client (the equivalent of Task Manager's "End task"). RoMulti refuses
      to act on any process that is not a Roblox client.
    </div>
  </fieldset>
</div>

<style>
  .instances {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 10px;
    height: 100%;
    overflow: auto;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .grow {
    flex: 1;
  }

  .grid {
    width: 100%;
    border-collapse: collapse;
    border: 1px solid var(--border-strong);
  }

  .grid th {
    text-align: left;
    font-weight: 600;
    background: var(--chrome);
    border-bottom: 1px solid var(--border-strong);
    padding: 4px 8px;
  }

  /* Column widths (no inline styles: the production CSP would forbid them). */
  .grid th:nth-child(1),
  .grid td:nth-child(1) {
    width: 72px;
  }
  .grid th:nth-child(3),
  .grid td:nth-child(3) {
    width: 92px;
  }
  .grid th:nth-child(4),
  .grid td:nth-child(4) {
    width: 84px;
  }
  .grid th:nth-child(5),
  .grid td:nth-child(5) {
    width: 72px;
  }
  .grid th:nth-child(6),
  .grid td:nth-child(6) {
    width: 150px;
  }

  .actions {
    display: flex;
    gap: 4px;
    justify-content: flex-end;
  }

  .render.eco {
    color: var(--ok);
  }
  .render.partial {
    color: var(--warn);
  }

  .grid td {
    padding: 4px 8px;
    border-bottom: 1px solid var(--divider);
  }

  .grid tbody tr:hover {
    background: var(--row-hover);
  }

  tr.external {
    color: var(--text-muted);
  }

  .empty {
    padding: 10px 2px;
  }

  button.danger {
    border-color: var(--error-border);
    color: var(--error);
  }
  button.danger:hover:not(:disabled) {
    background: var(--error-bg);
  }

  p {
    margin: 0;
  }
</style>
