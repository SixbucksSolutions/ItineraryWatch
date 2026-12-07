<script lang="ts">
  // The admin page at `/admin` (E0.9-T03-S01). Markup and wiring only (D120 11): its state is
  // admin.ts's, and its "Not found" is NotFound.svelte itself. Nothing is drawn while it loads.
  import { untrack } from "svelte";

  import { Admin, type AdminView, LOADING } from "../admin.ts";
  import type { Context } from "../context.ts";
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

{#if view.notFound}
  <NotFound />
{:else if !view.loading}
  <h1>Admin</h1>
  {#if view.ready}
    <h2>Searches, failing first</h2>
    {#if view.emptySearches}
      <p>{view.emptySearches}</p>
    {/if}
    <ul>
      {#each view.searches as search (search.key)}
        <li>
          {search.line}: <a href={search.url} rel="noreferrer">{search.url}</a>
          {#if search.failing}<br /><strong>{search.failing}</strong>{/if}
          {#if search.paused}<br />{search.paused}{/if}
          <br />{search.check}
          <br />{search.lastRead}
        </li>
      {/each}
    </ul>
    <h2>Each cruise line's use on {view.day} (UTC)</h2>
    {#each view.lines as line (line.cruiseLine)}
      <section>
        <h3>{line.name}</h3>
        <p>{line.state}</p>
        <p>{line.use}</p>
        {#if line.time}
          <p>{line.time}</p>
        {/if}
        <ul>
          {#each line.caps as cap, index (index)}
            <li>{cap}</li>
          {/each}
        </ul>
        <p>
          <button
            type="button"
            disabled={view.busy}
            onclick={() => admin.togglePause(line.cruiseLine)}
          >
            {line.toggle}
          </button>
        </p>
      </section>
    {/each}
    <h2>Reminders</h2>
    <p>While a search keeps failing, the admins are reminded: {view.reminder}.</p>
    <form onsubmit={admin.saveReminder}>
      <label for="reminder">Remind the admins</label>
      <select
        id="reminder"
        name="reminder"
        value={view.reminderChoice}
        onchange={(event) => admin.chooseReminder(event.currentTarget.value)}
      >
        {#each view.reminderChoices as choice (choice.value)}
          <option value={choice.value}>{choice.label}</option>
        {/each}
      </select>
      <button type="submit" disabled={view.busy}>Set</button>
    </form>
  {/if}
  {#if view.canSignIn}
    <p><button type="button" onclick={admin.signIn}>Sign in</button></p>
  {/if}
  {#if view.notice}
    <p role="status">{view.notice}</p>
  {/if}
  {#if view.error}
    <p role="alert">{view.error}</p>
  {/if}
{/if}
