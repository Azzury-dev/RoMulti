<script lang="ts">
</script>

<div class="layout">
  <header class="topbar">
    <span class="brand">RoMulti</span>
  </header>

  <main>
    <p class="muted">Squelette de l'application. Les fonctionnalités arrivent étape par étape.</p>
  </main>
</div>

<style>
  .layout {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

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

  main {
    flex: 1;
    overflow: auto;
    padding: 16px;
  }

  .muted {
    color: var(--text-muted);
  }
</style>
