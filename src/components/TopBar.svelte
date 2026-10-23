<script lang="ts">
  import type { MultiStatus } from "../lib/types";

  let { status }: { status: MultiStatus | null } = $props();
</script>

<header class="topbar">
  <span class="brand">RoMulti</span>
  <span class="spacer"></span>
  {#if status}
    <span class="pill" class:on={status.active}>
      <span class="dot"></span>
      Multi-instance : {status.active ? "actif" : "inactif"}
    </span>
  {/if}
</header>

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: var(--gap);
    padding: 10px 16px;
    background: var(--surface);
    border-bottom: 1px solid var(--border);
  }

  .brand {
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .spacer {
    flex: 1;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 3px 12px;
    border-radius: 999px;
    border: 1px solid var(--border);
    color: var(--text-muted);
    font-size: 13px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--warn);
  }

  .pill.on {
    color: var(--text);
  }

  .pill.on .dot {
    background: var(--ok);
  }
</style>
