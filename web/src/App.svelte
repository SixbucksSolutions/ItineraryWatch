<script lang="ts">
  // Markup and wiring only (D120 11): the page is chosen by router.ts, in main.ts, and the header's
  // state is context.ts's.
  import { type Component, untrack } from "svelte";

  import { type Context, Header, type HeaderView } from "./context.ts";
  import type { PageProps } from "./pages.ts";

  // The page and the context are the page load's, and never change, so their first values are kept.
  const props: { page: Component<PageProps>; context: Context } = $props();
  const Page = $derived(props.page);
  const context = untrack(() => props.context);
  let view: HeaderView = $state({ signedIn: false, error: null });
  const header = new Header(context, (next) => {
    view = next;
  });
  void header.start();
</script>

<header class="site">
  <a href="/">ItineraryWatch</a>
  {#if view.signedIn}
    <nav>
      <a href="/settings">Settings</a>
      <button type="button" onclick={header.signOut}>Sign out</button>
    </nav>
  {/if}
</header>
{#if view.error}
  <p role="alert">{view.error}</p>
{/if}
<main>
  <Page {context} />
</main>
<footer class="site">
  <a href="/privacy">Privacy policy</a>
</footer>
