// The look check's rule of the column's edges (E0.12-T03-S01, D257, D259), ported from the mock's
// `check.mjs`, "Edges: everything that starts a line in the column starts on it". RFC 2119
// keywords; the capitals are load-bearing.
//
// - **Everything that starts a line in the column MUST start on its edge, to the pixel** (0.6px):
//   the page's `h1`, a `.head`'s lines and its note, each `.part`'s `h2`, the foot's pieces, and
//   home's rows (`.watches > li`, on both edges) and their names.
// - **A back link's arrow (`.back svg`) MUST start its ink on the column's edge**, to 1px: its
//   stroke's left side, half a stroke left of its path (1.25 units of 24), as the mock has it.
// - **At 1280 pixels and wider, without 200% text**, home's "Make a new watch" (`.split >
//   .button`) MUST end on the right edge; each part's content (`.part > .stack > *`, a name in a
//   stack, a change's `h3`, a day's rail) and each fold (`.folds > details`) MUST start on the first
//   part's content edge; and a day's "Departs" (`.chunk.out`) MUST end on the right edge.
// - **The wordmark, the footer's link and the header's last item are `look.ts`' own**, and are not
//   measured twice.
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** One edge measured: what it is, where it stands, where it is meant to, and when it counts. */
export interface Edge {
  readonly what: string;
  readonly side: "left" | "right";
  readonly at: number;
  readonly want: number;
  /** Whether it counts only at 1280 pixels and wider, without 200% text. */
  readonly wide: boolean;
  /** Whether it is an icon's ink, held to `INK_SLACK` rather than `SLACK`. */
  readonly ink: boolean;
}

/** The furthest an edge MAY stand from where it is meant to, in px. */
export const SLACK = 0.6;

/** The furthest an icon's ink MAY stand from where it is meant to, in px, as the mock has it. */
export const INK_SLACK = 1;

/** Every edge of the column in the page. Runs in the page: self-contained. */
// oxlint-disable-next-line max-lines-per-function -- Self-contained: it is sent to the browser whole.
function measure(): readonly Edge[] {
  const main = document.querySelector("main");
  if (main === null) {
    return [];
  }
  const style = getComputedStyle(main);
  const box = main.getBoundingClientRect();
  const left = box.left + Number(style.paddingLeft.slice(0, -2));
  const right = box.right - Number(style.paddingRight.slice(0, -2));
  const edges: Edge[] = [];
  const at = (
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
    element: Element,
    side: "left" | "right",
    want: number,
    wide: boolean,
  ): void => {
    if (element.getClientRects().length > 0 && element.closest("[hidden], .hidden-text") === null) {
      const what = [element.tagName.toLowerCase(), ...element.classList].join(".");
      edges.push({ what, side, at: element.getBoundingClientRect()[side], want, wide, ink: false });
    }
  };
  const each = (selector: string, side: "left" | "right", want: number, wide = false): void => {
    for (const element of main.querySelectorAll(selector)) {
      if (!wide || element.closest(".inside, .note, .steps") === null) {
        at(element, side, want, wide);
      }
    }
  };
  each(
    "h1, main > .head p:not(.tag, .note p), main > .head .note, main > .part > h2, main > .foot > *, .watches > li",
    "left",
    left,
  );
  each(".watches > li", "right", right);
  each(".watches .name", "left", left);
  const arrow = main.querySelector(".back svg");
  const strokes = [...(arrow?.querySelectorAll("path, use") ?? [])].map(
    // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
    (path) => path.getBoundingClientRect().left,
  );
  if (arrow !== null && arrow.getClientRects().length > 0 && strokes.length > 0) {
    const half = (1.25 / 24) * arrow.getBoundingClientRect().width;
    const ink = Math.min(...strokes) - half;
    edges.push({
      what: "The back link's arrow",
      side: "left",
      at: ink,
      want: left,
      wide: false,
      ink: true,
    });
  }
  each(".split > .button", "right", right, true);
  const content = main.querySelector(".part > .stack")?.getBoundingClientRect().left;
  if (content !== undefined) {
    each(".part > .stack > *, .stack .name, .changes h3, .days .rail", "left", content, true);
    each(".folds > details", "left", content, true);
  }
  each(".stack > .days > li > .body > .stop > .times > .chunk.out", "right", right, true);
  return edges;
}

/** Each edge off its place by more than `SLACK`; the wide ones only at 1280 and wider, at 100%. */
export function judge(edges: readonly Edge[], _page: PageSpec, size: Size): readonly string[] {
  const wide = size.width >= 1280 && size.zoom === 1;
  return edges
    .filter(
      (edge) =>
        (wide || !edge.wide) && Math.abs(edge.at - edge.want) > (edge.ink ? INK_SLACK : SLACK),
    )
    .map(
      (edge) =>
        `${edge.what}'s ${edge.side} edge is ${(edge.at - edge.want).toFixed(1)}px off the column's`,
    );
}

/** The page's `h1`, moved off the column's edge. Runs in the page: self-contained. */
function plantColumnEdge(): void {
  const heading = document.querySelector<HTMLElement>("main h1");
  heading?.style.setProperty("margin-left", "6px", "important");
}

export const rule = ruleOf<readonly Edge[]>({
  name: "column-edges",
  measure,
  judge,
  plants: { "column-edge": plantColumnEdge },
});
