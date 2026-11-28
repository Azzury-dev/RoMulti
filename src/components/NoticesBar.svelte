<script lang="ts">
  import type { MultiStatus, Notice } from "../lib/types";

  let {
    status,
    retrying,
    onRetry,
  }: { status: MultiStatus | null; retrying: boolean; onRetry: () => void } = $props();

  // Status warnings (background process, autostart…); the "ok" level needs no bar.
  let shown = $derived((status?.notices ?? []).filter((n: Notice) => n.level !== "ok"));
  const icon: Record<string, string> = { ok: "ℹ", warn: "⚠", error: "⛔" };
</script>

{#if shown.length > 0}
  <div class="notices">
    {#each shown as notice (notice.title + notice.detail)}
      <div class="msgbar {notice.level}">
        <span class="icon">{icon[notice.level]}</span>
        <div class="body">
          <div class="title">{notice.title}</div>
          <div class="detail">{notice.detail}</div>
          {#if notice.steps.length > 0}
            <ol>
              {#each notice.steps as step (step)}
                <li>{step}</li>
              {/each}
            </ol>
          {/if}
        </div>
        {#if status && !status.active}
          <button class="small" onclick={onRetry} disabled={retrying}>
            {retrying ? "Retrying…" : "Retry"}
          </button>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .notices {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px 0;
  }

  .icon {
    font-size: 14px;
    line-height: 1.2;
  }

  .body {
    flex: 1;
    -webkit-user-select: text;
    user-select: text;
  }

  .title {
    font-weight: 600;
  }

  .detail {
    margin-top: 1px;
  }

  ol {
    margin: 6px 0 0;
    padding-left: 20px;
  }

  li + li {
    margin-top: 1px;
  }

  button {
    align-self: flex-start;
  }
</style>
