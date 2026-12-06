<script lang="ts">
  // Markup and wiring only (D120 11): the page is chosen by router.ts, in main.ts.
  import type { Component } from "svelte";

  const { page: Page }: { page: Component } = $props();
</script>

<header class="site">
  <a href="/">ItineraryWatch</a>
</header>
<main>
  <Page />
</main>
