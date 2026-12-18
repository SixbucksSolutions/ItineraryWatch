<script lang="ts">
  // The bar on every page while an admin acts as another user (E0.12-T03-S05; D212, the mock):
  // whom they act as, and Stop. Markup and wiring only (D120 11): acting is acting.ts's, and the
  // bar's height, which the page's scroll padding follows, is acting-dom.ts'. It is drawn at once
  // from the tab's storage, so that it never moves the page once drawn, and it leaves as soon as
  // acting ends, whatever ended it.
  import { onDestroy, untrack } from "svelte";

  import { ACTING_AS, ACTING_LABEL, type Acting, addressPieces, STOP_HIDDEN } from "./acting.ts";
  import { followBar } from "./acting-dom.ts";
  import { type Context, stopActing } from "./context.ts";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let acting: Acting | null = $state(context.acting.current());
  const pieces = $derived(acting === null ? [] : addressPieces(acting.email));
  onDestroy(
    context.acting.listen((next) => {
      acting = next;
    }),
  );
</script>

{#if acting !== null}
  <aside class="acting" aria-label={ACTING_LABEL} {@attach followBar}>
    <div class="held">
      <p role="status">
        {ACTING_AS}
        <b>
          {#each pieces as piece, index (index)}{#if index > 0}<wbr />{/if}{piece}{/each}
        </b>
      </p>
      <button class="button" type="button" onclick={() => stopActing(context)}>
        Stop<span class="hidden-text">{STOP_HIDDEN}</span>
      </button>
    </div>
  </aside>
{/if}
