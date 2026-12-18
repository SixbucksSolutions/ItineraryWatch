// The mock's "The first change's Now is whole on a phone's first screen" (`check.mjs`), for a
// sailing's page (E0.12-T03-S03, D257; the mock's notes, call 1; D209). RFC 2119 keywords; the
// capitals are load-bearing.
//
// **On a sailing's page, the first "Now" of the first change MUST end within the first screen**,
// measured from the top of the page: **844px at 390 pixels wide, and 1,300px at 2560**, the mock's
// own numbers, so that an emailed link shows the first change whole, Was and Now, before any
// scrolling. The app has no mock's strip above its header, so nothing is allowed for one. **The
// rule holds at 390 and 2560 alone, and not at 200% text**, as the mock's check has it.
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** Where the first change's "Now" ends, in px from the top of the page, or `null` if none. */
export interface FirstNow {
  readonly bottom: number | null;
}

/** The first screen's height at `width`, where the rule holds there, or `undefined`. */
export function firstScreenOf(width: number): number | undefined {
  return width === 390 ? 844 : width === 2560 ? 1300 : undefined;
}

/** Measures the first change's "Now". Runs in the page: self-contained. */
function measure(): FirstNow {
  const now = document.querySelector("main .head ~ .part .changes > li:first-child dd.now");
  if (now === null || now.getClientRects().length === 0) {
    return { bottom: null };
  }
  return { bottom: now.getBoundingClientRect().bottom + scrollY };
}

/** A first "Now" that ends below the first screen of a sailing's page is a finding. */
export function judge(measured: FirstNow, page: PageSpec, size: Size): readonly string[] {
  const screen = firstScreenOf(size.width);
  if (
    screen === undefined ||
    size.zoom !== 1 ||
    !page.path.startsWith("/sailings/") ||
    measured.bottom === null ||
    measured.bottom <= screen
  ) {
    return [];
  }
  return [
    `The first change's Now ends at ${String(Math.round(measured.bottom))}px, below ${String(screen)}px`,
  ];
}

/** Pushes the first change's "Now" down past any first screen. Runs in the page: self-contained. */
function lower(): void {
  document
    .querySelector<HTMLElement>("main .changes > li:first-child dd.now")
    ?.style.setProperty("margin-top", "1500px", "important");
}

export const rule = ruleOf<FirstNow>({
  name: "first-now",
  measure,
  judge,
  plants: { "first-now": lower },
});
