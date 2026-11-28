<script lang="ts">
  export type MenuItem =
    | { label: string; action: () => void; disabled?: boolean; checked?: boolean }
    | { separator: true };
  export interface Menu {
    label: string;
    items: MenuItem[];
  }

  let { menus }: { menus: Menu[] } = $props();

  let openIndex = $state<number | null>(null);

  function toggle(i: number) {
    openIndex = openIndex === i ? null : i;
  }
  function over(i: number) {
    // If a menu is already open, hovering another title opens it (classic behavior).
    if (openIndex !== null) openIndex = i;
  }
  function run(item: MenuItem) {
    if ("separator" in item || item.disabled) return;
    openIndex = null;
    item.action();
  }
  function closeOnOutside(event: MouseEvent) {
    if (!(event.target as HTMLElement).closest(".menubar")) openIndex = null;
  }
</script>

<svelte:window onclick={closeOnOutside} />

<div class="menubar" role="menubar">
  {#each menus as menu, i (menu.label)}
    <div class="menu">
      <button
        class="menu-top"
        class:open={openIndex === i}
        onclick={() => toggle(i)}
        onmouseenter={() => over(i)}
      >
        {menu.label}
      </button>
      {#if openIndex === i}
        <div class="menu-drop" role="menu">
          {#each menu.items as item, j (j)}
            {#if "separator" in item}
              <div class="menu-sep"></div>
            {:else}
              <button
                class="menu-item"
                role="menuitem"
                disabled={item.disabled}
                onclick={() => run(item)}
              >
                <span class="check">{item.checked ? "✔" : ""}</span>
                <span>{item.label}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .menubar {
    display: flex;
    background: var(--chrome);
    border-bottom: 1px solid var(--border);
    padding: 0 2px;
  }

  .menu {
    position: relative;
  }

  .menu-top {
    border: none;
    background: transparent;
    border-radius: 0;
    padding: 4px 10px;
    min-height: 24px;
  }
  .menu-top:hover,
  .menu-top.open {
    background: var(--sel-bg);
    border: none;
  }

  .menu-drop {
    position: absolute;
    top: 100%;
    left: 0;
    min-width: 210px;
    background: var(--client);
    border: 1px solid var(--border-strong);
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.22);
    padding: 2px;
    z-index: 50;
  }

  .menu-item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    text-align: left;
    border: none;
    background: transparent;
    border-radius: 0;
    padding: 4px 10px 4px 4px;
    min-height: 22px;
  }
  .menu-item:hover:not(:disabled) {
    background: var(--sel-bg);
    border: none;
  }

  .check {
    width: 14px;
    text-align: center;
    color: var(--accent-dark);
  }

  .menu-sep {
    height: 1px;
    background: var(--border);
    margin: 3px 2px;
  }
</style>
