<script lang="ts">
  // The settings page at `/settings` (E0.8-T02-S01, D120 6; the design, E0.12-T03-S04). Markup and
  // wiring only (D120 11): its state is settings.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import Icon from "../Icon.svelte";
  import {
    FAILED_TITLE,
    LOADING,
    LOADING_WORDS,
    NOT_SAVED,
    NOT_SIGNED_OUT,
    Settings,
    type SettingsView,
    SIGNED_OUT_HEADING,
    SIGNED_OUT_LEAD,
  } from "../settings.ts";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: SettingsView = $state(LOADING);
  const settings = new Settings(context, (next) => {
    view = next;
  });
  void settings.start();
</script>

{#snippet signOutPart()}
  <section class="part">
    <h2>Sign out</h2>
    <div class="stack">
      <p>
        You do not need to sign out on your own phone or computer. Your emails keep coming either
        way.
      </p>
      {#if view.signOutError !== null}
        <div role="alert">
          <div class="note bad">
            <Icon name="bad" />
            <div>
              <strong>{NOT_SIGNED_OUT}</strong>
              <p>{view.signOutError}</p>
            </div>
          </div>
        </div>
      {/if}
      <button class="button" type="button" onclick={settings.signOut}>Sign out</button>
    </div>
  </section>
{/snippet}

<div class="head">
  <h1 tabindex="-1">Settings</h1>
  {#if view.phase === "loading"}
    <p class="hidden-text" role="status">{LOADING_WORDS}</p>
  {:else if view.phase === "signedOut"}
    <p class="lead">{SIGNED_OUT_HEADING}</p>
    <p>{SIGNED_OUT_LEAD}</p>
    <button class="button main" type="button" onclick={settings.signIn}>Sign in</button>
  {:else if view.phase === "failed"}
    <div role="alert">
      <div class="note bad">
        <Icon name="bad" />
        <div>
          <strong>{FAILED_TITLE}</strong>
          <p>{view.error}</p>
        </div>
      </div>
    </div>
    {#if view.canSignIn}
      <button class="button main" type="button" onclick={settings.signIn}>Sign in</button>
    {:else}
      <button class="button main" type="button" onclick={settings.tryAgain}>Try again</button>
    {/if}
  {/if}
</div>
{#if view.phase === "loading"}
  <div class="waiting loading settings-page" aria-hidden="true">
    <div class="bones">
      <div class="bone"></div>
      <div class="bone short"></div>
    </div>
    <div class="bones">
      <div class="bone"></div>
      <div class="bone short"></div>
    </div>
  </div>
{:else if view.phase === "failed"}
  {#if view.canSignOut}
    {@render signOutPart()}
  {/if}
{:else if view.phase === "ready"}
  <section class="part">
    <h2>Time zone</h2>
    <div class="stack">
      <p>
        ItineraryWatch shows when it last read a search. Choose which clock to use. Times at a port
        are always local to the port.
      </p>
      <form class="form" onsubmit={settings.submit}>
        <fieldset>
          <legend class="hidden-text">Time zone</legend>
          <div class="picks">
            <label class="pick">
              <input
                type="radio"
                name="kind"
                value="device"
                checked={view.kind === "device"}
                onchange={() => settings.chooseKind("device")}
              />
              <span>
                <strong>The same as the device I am using</strong><br />
                <span class="soft">{view.device}</span>
              </span>
            </label>
            <label class="pick">
              <input
                type="radio"
                name="kind"
                value="fixed"
                checked={view.kind === "fixed"}
                onchange={() => settings.chooseKind("fixed")}
              />
              <span>
                <strong>Always the same place</strong><br />
                <span class="soft">Good when you travel and want the time at home.</span>
              </span>
            </label>
          </div>
          <div class="field">
            <label for="zone">Which place</label>
            <span class="choose">
              <select
                id="zone"
                name="zone"
                value={view.zone}
                onchange={(event) => settings.chooseZone(event.currentTarget.value)}
              >
                {#each view.groups as group (group.region)}
                  <optgroup label={group.region}>
                    {#each group.zones as choice (choice.value)}
                      <option value={choice.value} selected={choice.value === view.zone}>
                        {choice.label}
                      </option>
                    {/each}
                  </optgroup>
                {/each}
              </select>
              <Icon name="down" />
            </span>
          </div>
        </fieldset>
        {#if view.said !== null}
          {#if view.said.ok}
            <div role="status">
              <div class="note good">
                <Icon name="good" />
                <div><strong>{view.said.words}</strong></div>
              </div>
            </div>
          {:else}
            <div role="alert">
              <div class="note bad">
                <Icon name="bad" />
                <div>
                  <strong>{NOT_SAVED}</strong>
                  <p>{view.said.words}</p>
                  {#if view.canSignIn}
                    <button class="button" type="button" onclick={settings.signIn}>Sign in</button>
                  {/if}
                </div>
              </div>
            </div>
          {/if}
        {/if}
        <div>
          <button class="button main" type="submit" aria-disabled={view.busy ? "true" : undefined}>
            {view.busy ? "Saving" : "Save the time zone"}
          </button>
        </div>
      </form>
    </div>
  </section>
  {@render signOutPart()}
{/if}
