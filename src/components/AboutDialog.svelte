<script lang="ts">
  import Dialog from "./Dialog.svelte";

  let { dataDir, onClose }: { dataDir: string | null; onClose: () => void } = $props();
</script>

<Dialog title="About RoMulti" {onClose}>
  <div class="about selectable">
    <div class="name">RoMulti <span class="muted">version 0.1.0</span></div>
    <p>
      Open-source multi-instance Roblox launcher, built to test your own games with your own
      accounts. No telemetry, cookies encrypted with DPAPI, readable and auditable code.
    </p>
    <dl>
      <dt>License</dt>
      <dd>MIT</dd>
      <dt>Repository</dt>
      <dd><code>github.com/Azzury-dev/RoMulti</code></dd>
      {#if dataDir}
        <dt>Data</dt>
        <dd><code>{dataDir}</code></dd>
      {/if}
    </dl>
  </div>

  {#snippet footer()}
    <button class="default" onclick={onClose}>Close</button>
  {/snippet}
</Dialog>

<style>
  .about {
    max-width: 440px;
  }
  .name {
    font-size: 15px;
    font-weight: 600;
    margin-bottom: 6px;
  }
  p {
    margin: 0 0 10px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 12px;
    margin: 0;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
  }
</style>
