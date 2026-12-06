<script lang="ts">
  // The watch's form at `/watches/new` and `/watches/{id}/change` (E0.8-T03-S01). Markup and wiring
  // only (D120 11): its state is watch-form.ts's.
  import { untrack } from "svelte";

  import type { Context } from "../context.ts";
  import { LOADING, WatchForm, type WatchFormView } from "../watch-form.ts";
  import NotFound from "./NotFound.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let view: WatchFormView = $state(LOADING);
  const form = new WatchForm(context, (next) => {
    view = next;
  });
  void form.start();
</script>

{#if view.notFound}
  <NotFound />
{:else}
  <h1>{view.heading}</h1>
  {#if view.prompt}
    <p>{view.prompt}</p>
  {/if}
  {#if view.canSignIn}
    <p><button type="button" onclick={form.signIn}>Sign in</button></p>
  {/if}
  {#if view.ready}
    <form novalidate onsubmit={form.submit}>
      <p>
        <label for="title">Title</label>
        <input
          id="title"
          name="title"
          autocomplete="off"
          value={view.title}
          oninput={(event) => form.setTitle(event.currentTarget.value)}
        />
      </p>
      <p>
        Paste the address of a search on each cruise line's own site. Leave a line empty to skip it.
      </p>
      {#each view.urls as field (field.cruiseLine)}
        <p>
          <label for={field.id}>{field.label}</label>
          <input
            id={field.id}
            name={field.id}
            inputmode="url"
            autocomplete="off"
            spellcheck="false"
            value={field.url}
            oninput={(event) => form.setUrl(field.cruiseLine, event.currentTarget.value)}
          />
        </p>
      {/each}
      <p>
        <button type="submit" disabled={view.busy}>{view.submitLabel}</button>
        <a href={view.cancelHref}>Cancel</a>
      </p>
    </form>
  {/if}
  {#if view.error}
    <p role="alert">{view.error}</p>
  {/if}
{/if}
