<!-- The one "Not found" page, for every path the router does not know (E0.8-T01-S01, E0.12-T03-S01).
     Markup and wiring only (D120 11): its state is not-found.ts's. -->
<script lang="ts">
  import { untrack } from "svelte";

  import { firstView, type NotFoundView, startNotFound } from "../not-found.ts";
  import type { PageProps } from "../pages.ts";

  // `pages.ts` gives every page a context; Admin, Sailing, Watch and WatchForm MAY draw this page
  // with none, and it then offers the home page. The context never changes, so its first is kept.
  const props: Partial<PageProps> = $props();
  const context = untrack(() => props.context);
  let view: NotFoundView = $state(firstView(context));
  void startNotFound(context, (next) => {
    view = next;
  });
</script>

<div class="head">
  <h1>There is no page here</h1>
  <p class="lead">The address may be mistyped, or the page may be gone.</p>
  <!-- The way back's words depend on the session, so its space is held until the session is
       known (D262), and the page is drawn at once. -->
  <div class="way-back">
    {#if view.kind === "known"}
      <a class="button main" href="/">{view.back}</a>
    {/if}
  </div>
</div>
