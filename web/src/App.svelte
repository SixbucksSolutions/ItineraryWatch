<script lang="ts">
  // The shell every page is drawn in (E0.12-T02-S02, the mock): the skip link, the header with the
  // wordmark and its links, the page, and the footer with the privacy policy. Markup and wiring only
  // (D120 11): the page is chosen by router.ts, in main.ts, and the header's state is context.ts's.
  import { type Component, untrack } from "svelte";

  import { type Context, Header, HEADER_LOADING, type HeaderView } from "./context.ts";
  import Icon from "./Icon.svelte";
  import type { PageProps } from "./pages.ts";

  // The page and the context are the page load's, and never change, so their first values are kept.
  const props: { page: Component<PageProps>; context: Context } = $props();
  const Page = $derived(props.page);
  const context = untrack(() => props.context);
  let view: HeaderView = $state(HEADER_LOADING);
  const header = new Header(context, (next) => {
    view = next;
  });
  void header.start();
</script>

<div class="app" class:unknown={!view.known}>
  <a class="skip" href="#main">Skip to the content</a>
  <header class="site">
    <a class="brand" href="/"><Icon name="brand" />Itinerary<wbr />Watch</a>
    {#if view.signedIn}
      <nav aria-label="Pages">
        {#each view.links as link (link.href)}
          <a href={link.href} aria-current={link.current}>{link.text}</a>
        {/each}
        <button type="button" class="signout" onclick={header.signOut}>Sign out</button>
      </nav>
    {/if}
  </header>
  {#if view.error}
    <p role="alert">{view.error}</p>
  {/if}
  <main id="main">
    <Page {context} />
  </main>
  <footer>
    <p><a class="link" href="/privacy">Privacy policy</a></p>
  </footer>
</div>
