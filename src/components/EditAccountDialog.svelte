<script lang="ts">
  import { untrack } from "svelte";
  import Dialog from "./Dialog.svelte";
  import { ACCOUNT_COLORS, type AccountMeta, type AccountView } from "../lib/types";
  import { COLOR_LABELS, swatchClass } from "../lib/colors";

  let {
    account,
    onSave,
    onClose,
  }: {
    account: AccountView;
    onSave: (meta: AccountMeta) => void;
    onClose: () => void;
  } = $props();

  // Form initialized once from the account (the dialog is recreated on every open).
  let alias = $state(untrack(() => account.alias));
  let group = $state(untrack(() => account.group));
  let color = $state<string | null>(untrack(() => account.color));
  let tagsText = $state(untrack(() => account.tags.join(", ")));
  let notes = $state(untrack(() => account.notes));

  function save() {
    const tags = tagsText
      .split(",")
      .map((t) => t.trim())
      .filter((t) => t.length > 0);
    onSave({ alias, group, color, tags, notes });
  }
</script>

<Dialog title="Edit account" {onClose}>
  <div class="field">
    <label for="ed-alias">Alias</label>
    <input id="ed-alias" type="text" maxlength="64" bind:value={alias} />
  </div>

  <div class="field">
    <label for="ed-group">Group</label>
    <input id="ed-group" type="text" maxlength="48" placeholder="(none)" bind:value={group} />
    <span class="hint">Accounts are displayed grouped by this name.</span>
  </div>

  <div class="field">
    <span class="flabel">Color</span>
    <div class="palette">
      <button
        type="button"
        class="chip"
        class:sel={color === null}
        title="None"
        onclick={() => (color = null)}
      >
        <span class="swatch none"></span>
      </button>
      {#each ACCOUNT_COLORS as c (c)}
        <button
          type="button"
          class="chip"
          class:sel={color === c}
          title={COLOR_LABELS[c]}
          onclick={() => (color = c)}
        >
          <span class="swatch {swatchClass(c)}"></span>
        </button>
      {/each}
    </div>
  </div>

  <div class="field">
    <label for="ed-tags">Tags</label>
    <input id="ed-tags" type="text" placeholder="pvp, test, main…" bind:value={tagsText} />
    <span class="hint">Comma-separated (12 at most).</span>
  </div>

  <div class="field">
    <label for="ed-notes">Notes</label>
    <textarea id="ed-notes" rows="4" maxlength="2000" bind:value={notes}></textarea>
  </div>

  {#snippet footer()}
    <button onclick={onClose}>Cancel</button>
    <button class="default" onclick={save}>Save</button>
  {/snippet}
</Dialog>

<style>
  .flabel {
    font-weight: 600;
  }

  .palette {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .chip {
    padding: 3px;
    min-height: 0;
    line-height: 0;
    border: 1px solid var(--border);
    background: #0e0e11;
  }
  .chip.sel {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .chip .swatch {
    width: 16px;
    height: 16px;
  }
</style>
