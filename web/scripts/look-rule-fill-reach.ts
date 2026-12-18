// The look check's rule of a fill's reach (E0.12-T03-S01, D257), ported from the mock's
// `check.mjs`: its "panel reach" line and "Every fill reaches past its column by one amount, on
// both sides". RFC 2119 keywords; the capitals are load-bearing.
//
// - **A panel (`.panel`) MUST reach past the column by the same amount on its left and its right**
//   (within 0.6px), so that its text lines up with the text outside it.
// - **Every fill, a panel or a changed day (`.day.changed`), MUST reach past its own column by one
//   amount**, the same on both sides and for every fill on the page (to 0.1px).
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** What the page's fills reach past their columns by. */
export interface Reach {
  /** Each panel's reach past `main`'s column, on its left and its right, in px. */
  readonly panels: readonly { readonly left: number; readonly right: number }[];
  /** Every fill's reach past its parent's column, on each side, to 0.1px, each once. */
  readonly reaches: readonly string[];
}

/** Each fill's reach. Runs in the page: self-contained. */
function measure(): Reach {
  const main = document.querySelector("main");
  if (main === null) {
    return { panels: [], reaches: [] };
  }
  const style = getComputedStyle(main);
  const box = main.getBoundingClientRect();
  const left = box.left + Number(style.paddingLeft.slice(0, -2));
  const right = box.right - Number(style.paddingRight.slice(0, -2));
  const panels: { left: number; right: number }[] = [];
  const reaches = new Set<string>();
  for (const fill of main.querySelectorAll(".panel, .day.changed")) {
    const parent = fill.parentElement;
    if (fill.getClientRects().length > 0 && parent !== null) {
      const at = fill.getBoundingClientRect();
      if (fill.matches(".panel")) {
        panels.push({ left: left - at.left, right: at.right - right });
      }
      const up = parent.getBoundingClientRect();
      const ups = getComputedStyle(parent);
      reaches.add((up.left + Number(ups.paddingLeft.slice(0, -2)) - at.left).toFixed(1));
      reaches.add((at.right - up.right + Number(ups.paddingRight.slice(0, -2))).toFixed(1));
    }
  }
  return { panels, reaches: [...reaches] };
}

/** A panel whose reach differs on its two sides, and fills that reach by more than one amount. */
export function judge(reach: Reach, _page: PageSpec, _size: Size): readonly string[] {
  const found = reach.panels
    .filter((panel) => Math.abs(panel.left - panel.right) > 0.6)
    .map(
      (panel) =>
        `A panel reaches ${panel.left.toFixed(1)}px past the column's left and ${panel.right.toFixed(1)}px past its right`,
    );
  if (reach.reaches.length > 1) {
    found.push(`Fills reach past their column by ${reach.reaches.join(" and ")}px`);
  }
  return found;
}

/** A panel that reaches past the column on its left alone. Runs in the page: self-contained. */
function plantFillReach(): void {
  const main = document.querySelector("main");
  main?.insertAdjacentHTML("beforeend", '<div class="panel"><p>Planted panel</p></div>');
  const panel = main?.lastElementChild;
  if (panel instanceof HTMLElement) {
    panel.style.setProperty("margin-right", "0px", "important");
  }
}

export const rule = ruleOf<Reach>({
  name: "fill-reach",
  measure,
  judge,
  plants: { "fill-reach": plantFillReach },
});
