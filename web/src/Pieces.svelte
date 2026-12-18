<script lang="ts">
  // A sentence in its pieces (E0.12-T03-S02): its dates in `time`, so that none breaks inside where
  // its line could hold it. Markup and wiring only (D120 11): the pieces are watch-words.ts's.
  import type { Words } from "./watch-words.ts";

  const props: { words: Words } = $props();
</script>

<!-- prettier-ignore -->
{#each props.words as piece, index (index)}{#if piece.kind === "text"}{piece.text}{:else if piece.kind === "date"}<time datetime={piece.date}>{piece.date}</time>{:else if piece.kind === "weekday"}<span class="wd">{piece.weekday} <time datetime={piece.date}>{piece.date}</time></span>{:else}<span class="wd"><time datetime={piece.iso}>{piece.date}</time> <span class="nb">{piece.time}</span></span>{/if}{/each}
