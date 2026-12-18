// The look check's rule `button-edge` (E0.12-T03-S02), ported from the mock's `check.mjs`: "A button
// ends on the column's edge or well short of it". RFC 2119 keywords; the capitals are load-bearing.
//
// - **A button in `main` MUST end on the column's right edge, or at least 24px short of it.** One
//   that ends between 0.6px and 24px short is a near miss: it reads as meant to reach the edge and
//   failing to. A button not drawn is not measured.
// - **The column's edge is `main`'s right edge less its right padding**, as `look-measure.ts` has it.
import type { LookRule } from "./look-rule.ts";
import { ruleOf } from "./look-rule.ts";

/** One button drawn in `main`: how far short of the column's right edge it ends, and its words. */
export interface ButtonEnd {
  readonly gap: number;
  readonly text: string;
}

/** The least gap that is no near miss, in px, and the most that is on the edge. */
const WELL_SHORT = 24;
const ON_EDGE = 0.6;

/** Each button drawn in `main`, with its gap. Runs in the page: it MUST be self-contained. */
function measure(): ButtonEnd[] {
  const main = document.querySelector("main");
  if (main === null) {
    return [];
  }
  const right =
    main.getBoundingClientRect().right - Number(getComputedStyle(main).paddingRight.slice(0, -2));
  const ends: ButtonEnd[] = [];
  for (const button of main.querySelectorAll(".button")) {
    if (button.getClientRects().length > 0) {
      ends.push({
        gap: right - button.getBoundingClientRect().right,
        text: (button.textContent ?? "").trim().replaceAll(/\s+/gu, " "),
      });
    }
  }
  return ends;
}

/** A near miss for each button that ends a little short of the column's edge. */
export function judge(ends: readonly ButtonEnd[]): readonly string[] {
  return ends
    .filter(({ gap }) => gap > ON_EDGE && gap < WELL_SHORT)
    .map(
      ({ gap, text }) => `A button ends ${gap.toFixed(1)}px short of the column's edge: "${text}"`,
    );
}

/** The rule's fault: a button in `main` that ends 12px short of the column's edge. */
function plantNearMiss(): void {
  const main = document.querySelector("main");
  if (main === null) {
    return;
  }
  const button = document.createElement("a");
  button.className = "button";
  button.href = "#";
  button.textContent = "Planted";
  main.append(button);
  const right =
    main.getBoundingClientRect().right - Number(getComputedStyle(main).paddingRight.slice(0, -2));
  const width = right - button.getBoundingClientRect().left - 12;
  button.style.setProperty("width", `${String(width)}px`, "important");
  button.style.setProperty("display", "flex", "important");
}

const look: LookRule<ButtonEnd[]> = {
  name: "button-edge",
  measure,
  judge,
  plants: { "button-near-miss": plantNearMiss },
};

/** The rule, as `look-rules.ts` registers it. */
export const rule = ruleOf(look);
