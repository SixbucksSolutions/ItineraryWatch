<script lang="ts">
  // A sailing's history page at `/sailings/{line}/{ship}/{date}` (E0.8-T03-S02). Markup and wiring
  // only (D120 11): its state is sailing.ts's, and its "Not found" is NotFound.svelte itself.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { LOADING, Sailing, type SailingView } from "../sailing.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: SailingView = $state(LOADING);
  const sailing = new Sailing(context, (next) => {
    view = next;
  });
  void sailing.start();
</script>

{#if view.notFound}
  <NotFound />
{:else}
  <h1>{view.title}</h1>
  {#if view.prompt}
    <p>{view.prompt}</p>
  {/if}
  {#if view.canSignIn}
    <p><button type="button" onclick={sailing.signIn}>Sign in</button></p>
  {/if}
  {#if view.found}
    <h2>Versions, newest first</h2>
    {#each view.versions as version (version.number)}
      <section>
        <h3>{version.heading}</h3>
        <p>{version.itinerary}</p>
        <p>{version.read}</p>
        <p>{version.changesNote}</p>
        <ul>
          {#each version.changes as change, index (index)}
            <li>{change}</li>
          {/each}
        </ul>
        <ul>
          {#each version.days as day, index (index)}
            <li>
              {day.date}
              <ul>
                {#each day.stops as stop, place (place)}
                  <li>{stop}</li>
                {/each}
              </ul>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
    <h2>Your searches that listed it</h2>
    <ul>
      {#each view.listings as listing, index (index)}
        <li>
          {listing.line}: <a href={listing.url} rel="noreferrer">{listing.url}</a>
          <br />{listing.now}
          {listing.days}
        </li>
      {/each}
    </ul>
  {/if}
  {#if view.error}
    <p role="alert">{view.error}</p>
  {/if}
{/if}
