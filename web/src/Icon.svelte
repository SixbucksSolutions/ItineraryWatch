<script lang="ts">
  // One of the design's icons (E0.12-T02-S02), hidden from a screen reader: the words beside it say
  // what it means. Markup and wiring only (D120 11): the shapes are icons.ts's.
  import { ICONS, type IconName } from "./icons.ts";

  const props: { name: IconName } = $props();
  const icon = $derived(ICONS[props.name]);
</script>

<svg class="i" viewBox={icon.viewBox} aria-hidden="true" focusable="false">
  {#each icon.paths as d (d)}
    <path {d} />
  {/each}
  {#each icon.dots as dot (`${dot.cx},${dot.cy}`)}
    <circle class="dot" cx={dot.cx} cy={dot.cy} r={dot.r} />
  {/each}
</svg>
