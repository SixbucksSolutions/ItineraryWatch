<script lang="ts">
  // The note that acting ended because the API could not find the acted user (E0.12-T03-S05,
  // D264): a calm note at the top of the page drawn next, shown once. Markup and wiring only
  // (D120 11): the flag and its words are acting-ended.ts', and it is taken through acting.ts.
  import { onDestroy, untrack } from "svelte";

  import { addressPieces } from "./acting.ts";
  import { ENDED_AFTER, ENDED_BEFORE } from "./acting-ended.ts";
  import { type Context } from "./context.ts";
  import Icon from "./Icon.svelte";

  // The context is the page load's, and never changes, so its first value is the one kept.
  const props: { context: Context } = $props();
  const context = untrack(() => props.context);
  let email: string | null = $state(context.acting.takeEnded());
  const pieces = $derived(email === null ? [] : addressPieces(email));
  // Acting lost while this page is drawn, as when the session's own read is the 404, is said here.
  onDestroy(
    context.acting.listen(() => {
      email = context.acting.takeEnded() ?? email;
    }),
  );
</script>

{#if email !== null}
  <div class="top-note">
    <div class="note calm" role="status">
      <Icon name="bad" />
      <div>
        <p>
          {ENDED_BEFORE}{#each pieces as piece, index (index)}{#if index > 0}<wbr
              />{/if}{piece}{/each}{ENDED_AFTER}
        </p>
      </div>
    </div>
  </div>
{/if}
