<script lang="ts">
  // A watch's page at `/watches/{id}` (E0.8-T03-S01). Markup and wiring only (D120 11): its state
  // is watch-page.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { LOADING, WatchPage, type WatchPageView } from "../watch-page.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: WatchPageView = $state(LOADING);
  const page = new WatchPage(context, (next) => {
    view = next;
  });
  void page.start();
</script>

{#if view.notFound}
  <NotFound />
{:else}
  {#if view.ready}
    <h1>{view.title}</h1>
    <p>
      <a href={view.changeHref}>Change</a>
      <button type="button" disabled={view.busy || view.confirming} onclick={page.askToRemove}>
        Remove
      </button>
    </p>
    {#if view.confirming}
      <div role="alertdialog" aria-labelledby="confirm-remove">
        <p id="confirm-remove">{view.confirmText}</p>
        <p>
          <button type="button" disabled={view.busy} onclick={page.remove}>Yes, remove</button>
          <button type="button" disabled={view.busy} onclick={page.cancelRemove}>Cancel</button>
        </p>
      </div>
    {/if}
    {#each view.searches as search (search.line)}
      <section>
        <h2>{search.line}</h2>
        <p><a href={search.url} rel="noreferrer">{search.url}</a></p>
        {#if search.check}
          <p>{search.check}</p>
        {/if}
        {#if search.empty}
          <p>{search.empty}</p>
        {/if}
        <ul>
          {#each search.sailings as sailing, index (index)}
            <li>
              {#if sailing.href}<a href={sailing.href}>{sailing.text}</a>{:else}{sailing.text}{/if}.
              {sailing.listing}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {:else}
    <h1>Watch</h1>
  {/if}
  {#if view.prompt}
    <p>{view.prompt}</p>
  {/if}
  {#if view.canSignIn}
    <p><button type="button" onclick={page.signIn}>Sign in</button></p>
  {/if}
  {#if view.error}
    <p role="alert">{view.error}</p>
  {/if}
{/if}
