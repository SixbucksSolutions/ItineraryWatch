<script lang="ts">
  // The home page at `/` (E0.8-T01-S01, E0.8-T02-S01). Markup and wiring only (D120 11): its state
  // is home.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { Home, type HomeView, LOADING } from "../home.ts";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: HomeView = $state(LOADING);
  const home = new Home(context, (next) => {
    view = next;
  });
  void home.start();
</script>

{#if view.signedIn}
  <h1>Your watches</h1>
  <p>
    <a href="/watches/new">New watch</a> · <a href="/settings">Settings</a>{#if view.admin}
      · <a href="/admin">Admin</a>{/if}
  </p>
  {#if view.empty}
    <p>{view.empty}</p>
  {/if}
  <ul>
    {#each view.watches as watch (watch.href)}
      <li><a href={watch.href}>{watch.title}</a></li>
    {/each}
  </ul>
{:else}
  <h1>ItineraryWatch</h1>
  <p>
    ItineraryWatch watches cruise lines' itinerary searches and emails you when their results
    change.
  </p>
  <p>
    A watch has a title of your choosing and the search you would run on each cruise line's own
    site: Celebrity Cruises and Norwegian Cruise Line, for now. Each search is read once a day.
  </p>
  <p>
    You are emailed when a sailing appears in a search's results, when one that was listed is
    removed, and when a listed sailing changes, such as its ports or its time in a port. Each
    sailing's history is kept, so you can see how its itinerary has changed.
  </p>
  <p>
    ItineraryWatch is open source and self-hosted: each instance is run by its owner for the people
    they give accounts to.
  </p>
  {#if view.canSignIn}
    <p><button type="button" onclick={home.signIn}>Sign in</button></p>
  {/if}
{/if}
{#if view.error}
  <p role="alert">{view.error}</p>
{/if}
