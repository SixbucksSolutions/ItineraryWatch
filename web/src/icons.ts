// The design's icons (E0.12-T02-S02, the mock), drawn by `Icon.svelte` in the text's own color.
// RFC 2119 keywords; the capitals are load-bearing.
//
// **An icon MUST NOT carry meaning alone**: each stands beside the words it illustrates, and is
// hidden from a screen reader. Each is a few strokes on a 24-unit square, but the wordmark's.

/** The name of each icon. */
export type IconName =
  "back" | "next" | "down" | "new" | "changed" | "gone" | "good" | "bad" | "wait" | "brand";

/** A filled dot of an icon. */
export interface Dot {
  readonly cx: number;
  readonly cy: number;
  readonly r: number;
}

/** An icon: its box, its strokes as SVG path data, and its filled dots. */
export interface Icon {
  readonly viewBox: string;
  readonly paths: readonly string[];
  readonly dots: readonly Dot[];
}

const SQUARE = "0 0 24 24";

function strokes(...paths: readonly string[]): Icon {
  return { viewBox: SQUARE, paths, dots: [] };
}

/** Every icon, by name. */
export const ICONS: Readonly<Record<IconName, Icon>> = {
  // Arrows: back to a list, on to a page, and a fold that opens downward.
  back: strokes("M15 5l-7 7 7 7"),
  next: strokes("M9 5l7 7-7 7"),
  down: strokes("M5 9l7 7 7-7"),
  // The marks of news: new, changed, and no longer listed.
  new: strokes("M12 5v14", "M5 12h14"),
  changed: strokes("M4 8h15", "M15 4l4 4-4 4", "M20 16H5", "M9 12l-4 4 4 4"),
  gone: strokes("M5 12h14"),
  // The marks of a message: saved, failed, and waiting.
  good: strokes("M4 12.5l5.5 5.5L20 7"),
  bad: strokes("M12 3.5L22 20.5H2z", "M12 10v5", "M12 17.8v.1"),
  wait: strokes("M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0", "M12 7v5.5l3.5 2"),
  // The wordmark's: a route from one port to the next.
  brand: {
    viewBox: "0 0 28 28",
    paths: ["M6 22C6 13 22 15 22 6"],
    dots: [
      { cx: 6, cy: 22, r: 3.5 },
      { cx: 22, cy: 6, r: 3.5 },
    ],
  },
};
