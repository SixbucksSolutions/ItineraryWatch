<script lang="ts">
  // The shell every page is drawn in (E0.12-T02-S02, the mock): the skip link, the bar while an
  // admin acts as another user (E0.12-T03-S05), the header with the wordmark and its links, the
  // page, under the note that acting ended where it did (E0.12-T03-S05, D264), unless the bar's
  // place holds it, and the footer with
  // the privacy policy. Markup and wiring only (D120 11): the page is chosen by router.ts, in
  // main.ts, and the header's state is context.ts's.
  import { type Component, untrack } from "svelte";

  import ActingBar from "./ActingBar.svelte";
  import { type EndedNote, followEnded } from "./acting-ended.ts";
  import ActingEnded from "./ActingEnded.svelte";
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
  // The note that acting ended, once the session is known, and where it goes (D264).
  let ended: EndedNote | null = $state(null);
  void followEnded(context, (next) => {
    ended = next;
  });
</script>

<div class="app">
  <a class="skip" href="#main">Skip to the content</a>
  <ActingBar {context} ended={ended?.place === "bar" ? ended.email : null} />
  <header class="site">
    <a class="brand" href="/"><Icon name="brand" />Itinerary<wbr />Watch</a>
    {#if view.signedIn}
      <nav aria-label="Pages">
        {#each view.links as link (link.href)}
          <a href={link.href} aria-current={link.current}>{link.text}</a>
        {/each}
      </nav>
    {/if}
  </header>
  <main id="main">
    {#if ended?.place === "top"}
      <div class="top-note"><ActingEnded email={ended.email} /></div>
    {/if}
    <Page {context} />
  </main>
  <footer>
    <p><a class="link" href="/privacy">Privacy policy</a></p>
  </footer>
</div>
