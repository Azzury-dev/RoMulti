<script lang="ts">
  import { untrack } from "svelte";
  import Dialog from "./Dialog.svelte";
  import type { SettingsView } from "../lib/types";

  let {
    settings,
    onSave,
    onClose,
  }: {
    settings: SettingsView;
    onSave: (settings: SettingsView) => Promise<string | null>;
    onClose: () => void;
  } = $props();

  // Initialized once from the current settings (the dialog is recreated on every open).
  let locale = $state(untrack(() => settings.locale));
  let clientPath = $state(untrack(() => settings.clientPath ?? ""));
  let staggerSeconds = $state(untrack(() => settings.launchStaggerMs / 1000));
  let closeToTray = $state(untrack(() => settings.closeToTray));
  let error = $state<string | null>(null);

  async function save() {
    error = await onSave({
      locale: locale.trim() || "en_us",
      clientPath: clientPath.trim() || null,
      launchStaggerMs: Math.max(0, Math.round(staggerSeconds * 1000)),
      closeToTray,
    });
  }
</script>

<Dialog title="Options" {onClose}>
  <div class="field">
    <label for="op-stagger">Delay between launches (seconds)</label>
    <input id="op-stagger" type="number" min="0" max="60" step="0.5" bind:value={staggerSeconds} />
    <span class="hint">
      Applied by "Launch all" so the Roblox clients do not get in each other's way. 0 = no delay.
    </span>
  </div>

  <div class="field">
    <label for="op-locale">Client locale</label>
    <input id="op-locale" type="text" placeholder="en_us" bind:value={locale} />
    <span class="hint">Passed to the Roblox client (e.g. <code>en_us</code>, <code>fr_fr</code>).</span>
  </div>

  <div class="field">
    <label for="op-path">Path to RobloxPlayerBeta.exe (optional)</label>
    <input id="op-path" type="text" placeholder="(auto-detect)" bind:value={clientPath} />
    <span class="hint">
      The <code>RobloxPlayerBeta.exe</code> file or its folder (the quotes added by "Copy as path"
      are accepted). When set, that executable is always the one launched, without comparing its
      version to the current Roblox version. Leave it empty to let RoMulti find the newest version
      itself.
    </span>
  </div>

  {#if error}<div class="msgbar error"><span>⛔</span><span>{error}</span></div>{/if}

  <div class="field">
    <label class="check">
      <input type="checkbox" bind:checked={closeToTray} />
      Minimize to the notification area on close
    </label>
    <span class="hint">
      The close button hides RoMulti near the clock: it keeps running (and keeps multi-instance
      working). To quit: File › Quit, or right-click the tray icon › Quit.
    </span>
  </div>

  {#snippet footer()}
    <button onclick={onClose}>Cancel</button>
    <button class="default" onclick={save}>Save</button>
  {/snippet}
</Dialog>

<style>
  label.check {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: normal;
  }

  label.check input {
    margin: 0;
    accent-color: var(--accent);
  }
</style>
