<script lang="ts">
  // The note that acting ended because the API could not find the acted user (E0.12-T03-S05,
  // D264): a calm note, at the top of the page drawn next or in the acting bar's place, as App
  // and ActingBar place it. Markup only (D120 11): the flag, its words and where it goes are
  // acting-ended.ts'.
  import { addressPieces } from "./acting.ts";
  import { ENDED_AFTER, ENDED_BEFORE } from "./acting-ended.ts";
  import Icon from "./Icon.svelte";

  // The address acting ended for.
  const props: { email: string } = $props();
  const pieces = $derived(addressPieces(props.email));
</script>

<div class="note calm" role="status">
  <Icon name="bad" />
  <div>
    <p>
      {ENDED_BEFORE}{#each pieces as piece, index (index)}{#if index > 0}<wbr
          />{/if}{piece}{/each}{ENDED_AFTER}
    </p>
  </div>
</div>
