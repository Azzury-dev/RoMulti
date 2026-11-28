<script lang="ts">
  import type { MultiStatus } from "../lib/types";

  let {
    status,
    accountCount,
    instanceCount,
    readOnly,
  }: {
    status: MultiStatus | null;
    accountCount: number;
    instanceCount: number;
    readOnly: string | null;
  } = $props();
</script>

<div class="statusbar">
  <span class="panel" class:on={status?.active} title="Multi-instance state">
    <span class="light" class:ok={status?.active}></span>
    Multi-instance: {#if status}{status.active ? "active" : "inactive"}{:else}…{/if}
  </span>
  <span class="sep"></span>
  <span class="panel">{accountCount} account{accountCount > 1 ? "s" : ""}</span>
  <span class="sep"></span>
  <span class="panel">{instanceCount} client{instanceCount > 1 ? "s" : ""} running</span>
  <span class="grow"></span>
  {#if readOnly}
    <span class="panel warn" title={readOnly}>⚠ Storage is read-only</span>
  {:else}
    <span class="panel muted">Ready</span>
  {/if}
</div>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 0;
    height: 23px;
    background: var(--chrome);
    border-top: 1px solid var(--border);
    padding: 0 4px;
    font-size: 11px;
  }

  .panel {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
    height: 100%;
  }

  .sep {
    width: 1px;
    height: 15px;
    background: var(--border);
  }

  .grow {
    flex: 1;
  }

  .light {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--warn);
    border: 1px solid rgba(0, 0, 0, 0.25);
  }
  .light.ok {
    background: var(--ok);
  }

  .warn {
    color: var(--error);
    font-weight: 600;
  }
</style>
