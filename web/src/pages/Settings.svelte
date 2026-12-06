<script lang="ts">
  // The settings page at `/settings` (E0.8-T02-S01, D120 6). Markup and wiring only (D120 11): its
  // state is settings.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { LOADING, Settings, type SettingsView } from "../settings.ts";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: SettingsView = $state(LOADING);
  let entry = $state("");
  const settings = new Settings(context, (next) => {
    view = next;
  });
  void settings.start();
</script>

<h1>Settings</h1>
{#if view.prompt}
  <p>{view.prompt}</p>
{/if}
{#if view.canSignIn}
  <p><button type="button" onclick={settings.signIn}>Sign in</button></p>
{/if}
{#if view.ready}
  <h2>Time zone</h2>
  <p>{view.stored}</p>
  <form onsubmit={(event) => settings.submit(event, entry)}>
    <label for="zone">Time zone, such as Europe/Lisbon</label>
    <input id="zone" name="zone" autocomplete="off" bind:value={entry} />
    <button type="submit" disabled={view.busy}>Set</button>
  </form>
  {#if view.browserZone}
    <p>
      <button type="button" disabled={view.busy} onclick={settings.useBrowserZone}>
        Use your browser's time zone, {view.browserZone}
      </button>
    </p>
  {/if}
  {#if view.canClear}
    <p>
      <button type="button" disabled={view.busy} onclick={settings.clear}>Clear</button>
    </p>
  {/if}
{/if}
{#if view.notice}
  <p role="status">{view.notice}</p>
{/if}
{#if view.error}
  <p role="alert">{view.error}</p>
{/if}
