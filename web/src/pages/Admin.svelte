<script lang="ts">
  // The admin page at `/admin` (E0.9-T03-S01; the design, E0.12-T03-S04). Markup and wiring only
  // (D120 11): its state is admin.ts's, its words are admin-view.ts's, and its "Not found" is
  // NotFound.svelte itself. While it loads it draws only the mock's generic shapes, which say
  // "Loading" and nothing that names or hints at an admin page.
  import { untrack } from "svelte";

  import ActAs from "../ActAs.svelte";
  import { Admin, type AdminView, FAILED_TITLE, LOADING, LOADING_WORDS } from "../admin.ts";
  import { NOT_SAVED } from "../admin-lead.ts";
  import type { Piece } from "../admin-view.ts";
  import type { Context } from "../context.ts";
  import Icon from "../Icon.svelte";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: AdminView = $state(LOADING);
  const admin = new Admin(context, (next) => {
    view = next;
  });
  void admin.start();
</script>

{#snippet pieces(list: readonly Piece[])}
  <!-- prettier-ignore -->
  {#each list as piece, index (index)}{#if piece.kind === "day"}<time datetime={piece.text}>{piece.text}</time>{:else if piece.kind === "clock"}<span class="nb">{piece.text}</span>{:else}{piece.text}{/if}{/each}
{/snippet}

{#snippet said(key: string)}
  {#if view.said !== null && view.said.key === key}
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
          </div>
        </div>
      </div>
    {/if}
  {/if}
{/snippet}

{#if view.phase === "notFound"}
  <NotFound {context} />
{:else if view.phase === "loading"}
  <div class="head">
    <p class="hidden-text" role="status">{LOADING_WORDS}</p>
    <div class="bone title waiting" aria-hidden="true"></div>
  </div>
  <div class="waiting loading" aria-hidden="true">
    {#each [0, 1, 2, 3] as shape (shape)}
      <div class="bones">
        <div class="bone"></div>
        <div class="bone short"></div>
      </div>
    {/each}
  </div>
{:else if view.phase === "failed"}
  <div class="head">
    <h1 tabindex="-1">Admin</h1>
    <div role="alert">
      <div class="note bad">
        <Icon name="bad" />
        <div>
          <strong>{FAILED_TITLE}</strong>
          <p>{view.error}</p>
        </div>
      </div>
    </div>
    <button class="button main" type="button" onclick={admin.tryAgain}>Try again</button>
  </div>
{:else}
  <div class="head">
    <h1 tabindex="-1">Admin</h1>
    {#if view.stopped !== null}
      <p class="tag plain"><Icon name="bad" /><span>{@render pieces(view.stopped)}</span></p>
    {/if}
    <p class="lead">{view.lead}</p>
  </div>
  {#if view.canSignIn}
    <div role="alert" class="top-note">
      <div class="note bad">
        <Icon name="bad" />
        <div>
          <strong>{view.error}</strong>
          <button class="button main" type="button" onclick={admin.signIn}>Sign in</button>
        </div>
      </div>
    </div>
  {/if}
  <section class="part">
    <h2>Failing searches</h2>
    <div class="stack">
      {#if view.failing.length > 0}
        <ul class="searches">
          {#each view.failing as search (search.key)}
            {@render searchItem(search)}
          {/each}
        </ul>
      {:else}
        <p>{@render pieces(view.noFailing)}</p>
      {/if}
    </div>
  </section>
  <!-- Whom to act as, under what is failing (E0.12-T03-S05, the mock). -->
  <ActAs people={view.people} {context} lost={admin.lost} />
  {#if view.others.length > 0 || view.emptySearches !== null}
    <section class="part">
      <h2>Other searches</h2>
      <div class="stack">
        {#if view.emptySearches !== null}
          <p>{view.emptySearches}</p>
        {/if}
        {#if view.others.length > 0}
          <ul class="searches">
            {#each view.others as search (search.key)}
              {@render searchItem(search)}
            {/each}
          </ul>
        {/if}
      </div>
    </section>
  {/if}
  <section class="part">
    <h2>Cruise lines</h2>
    <div class="stack">
      <p class="soft">{@render pieces(view.use)}</p>
      <ul class="searches">
        {#each view.lines as line (line.cruiseLine)}
          <li>
            <h3>{line.name}</h3>
            <p><strong>{@render pieces(line.state)}</strong></p>
            <ul class="plain-list">
              {#each line.facts as fact, index (index)}
                <li>{fact}</li>
              {/each}
            </ul>
            {@render said(line.cruiseLine)}
            <button
              class="button"
              type="button"
              aria-disabled={view.busy === line.cruiseLine ? "true" : undefined}
              onclick={() => admin.togglePause(line.cruiseLine)}
            >
              {view.busy === line.cruiseLine ? "Saving" : line.toggle}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  </section>
  <section class="part">
    <h2>Reminders</h2>
    <div class="stack">
      <p>While a search keeps failing, the admins are reminded by email.</p>
      <form class="form" onsubmit={admin.saveReminder}>
        <div class="field">
          <label for="reminder">Remind the admins</label>
          <span class="choose">
            <select
              id="reminder"
              name="reminder"
              value={view.reminderChoice}
              onchange={(event) => admin.chooseReminder(event.currentTarget.value)}
            >
              {#each view.reminderChoices as choice (choice.value)}
                <option value={choice.value} selected={choice.value === view.reminderChoice}>
                  {choice.label}
                </option>
              {/each}
            </select>
            <Icon name="down" />
          </span>
        </div>
        {@render said("reminder")}
        <div>
          <button
            class="button main"
            type="submit"
            aria-disabled={view.busy === "reminder" ? "true" : undefined}
          >
            {view.busy === "reminder" ? "Saving" : "Save the reminder"}
          </button>
        </div>
      </form>
    </div>
  </section>
{/if}

{#snippet searchItem(search: AdminView["failing"][number])}
  <li>
    <h3>{search.line}</h3>
    {#if search.failing !== null}
      <p class="tag plain"><Icon name="bad" /><span>{@render pieces(search.failing)}</span></p>
    {/if}
    {#if search.paused !== null}
      <p>{search.paused}</p>
    {/if}
    <p>{@render pieces(search.status)}</p>
    <div class="tight wide">
      <p><a class="outside" href={search.url} rel="noreferrer">{search.outside}</a></p>
      <details>
        <summary><Icon name="next" /><span>Show the search's address</span></summary>
        <div class="inside"><p class="address">{search.url}</p></div>
      </details>
    </div>
  </li>
{/snippet}
