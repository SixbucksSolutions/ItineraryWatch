<!-- The one "Not found" page, for every path the router does not know (E0.8-T01-S01). -->
<script lang="ts">
  import type { PageProps } from "../pages.ts";

  // The page shows nothing from its props, but `pages.ts` gives every page the same ones, and Admin,
  // Sailing, Watch and WatchForm draw it with none.
  const { context: _context }: Partial<PageProps> = $props();
</script>

<h1>Not found</h1>
<p>There is no page at this address. <a href="/">Go to ItineraryWatch's home page.</a></p>
