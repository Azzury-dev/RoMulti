<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onClose,
    children,
    footer,
  }: {
    title: string;
    onClose: () => void;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  function onKey(event: KeyboardEvent) {
    if (event.key === "Escape") onClose();
  }
</script>

<svelte:window onkeydown={onKey} />

<!-- Modal backdrop: clicking outside closes. -->
<div
  class="dialog-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title}>
    <div class="dialog-title">
      <span>{title}</span>
      <button type="button" aria-label="Close" title="Close" onclick={onClose}>✕</button>
    </div>
    <div class="dialog-body">
      {@render children()}
    </div>
    {#if footer}
      <div class="dialog-footer">{@render footer()}</div>
    {/if}
  </div>
</div>
