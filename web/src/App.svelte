<script lang="ts">
  // The shell every page is drawn in (E0.12-T02-S02, the mock): the skip link, the header with the
  // wordmark and its links, the page, and the footer with the privacy policy. Markup and wiring only
  // (D120 11): the page is chosen by router.ts, in main.ts, and the header's state is context.ts's.
  import { type Component, untrack } from "svelte";

  import {
    type Context,
    Header,
    HEADER_LOADING,
    type HeaderView,
    type NavLink,
    reservedLinks,
  } from "./context.ts";
  import Icon from "./Icon.svelte";
  import type { PageProps } from "./pages.ts";

  // The page and the context are the page load's, and never change, so their first values are kept.
  // `waits` is `shell.ts`' `waitsForSession` of the page: a page that waits is not laid out until
  // the session is known, and one that does not is drawn at once.
  const props: { page: Component<PageProps>; context: Context; waits: boolean } = $props();
  const Page = $derived(props.page);
  const context = untrack(() => props.context);
  const waits = untrack(() => props.waits);
  let view: HeaderView = $state(HEADER_LOADING);
  const header = new Header(context, (next) => {
    view = next;
  });
  void header.start();
</script>

<!-- The header's links and "Sign out"; in the reserve, with no `signOut`, its links go nowhere, so
     that nothing can follow one that is not seen. -->
{#snippet items(links: readonly NavLink[], signOut: (() => void) | undefined)}
  {#each links as link (link.href)}
    <a href={signOut === undefined ? undefined : link.href} aria-current={link.current}>
      {link.text}
    </a>
  {/each}
  <button type="button" class="signout" onclick={signOut}>Sign out</button>
{/snippet}

<div class="app" class:unknown={waits && !view.known}>
  <a class="skip" href="#main">Skip to the content</a>
  <header class="site">
    <a class="brand" href="/"><Icon name="brand" />Itinerary<wbr />Watch</a>
    <!-- The header holds the space of an admin's links from the start, drawn but not seen, under
         the links themselves (D262): its height never changes, so nothing below it moves. -->
    <div class="links">
      <div class="reserve" aria-hidden="true" inert>
        {@render items(reservedLinks(context.pathname), undefined)}
      </div>
      {#if view.signedIn}
        <nav aria-label="Pages">{@render items(view.links, header.signOut)}</nav>
      {/if}
    </div>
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
