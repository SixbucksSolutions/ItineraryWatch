// The mock's "The first change's Now is whole on a phone's first screen" (`check.mjs`), for a
// sailing's page (E0.12-T03-S03, D257; the mock's notes, call 1; D209). RFC 2119 keywords; the
// capitals are load-bearing.
//
// **On a sailing's page, the first "Now" of the first change MUST end within the first screen**,
// measured from the top of the page: **844px at 390 pixels wide, and 1,300px at 2560**, the mock's
// own numbers, so that an emailed link shows the first change whole, Was and Now, before any
// scrolling. The app has no mock's strip above its header, so nothing is allowed for one. **The
// rule holds at 390 and 2560 alone, and not at 200% text**, as the mock's check has it.
//
// **A sailing no longer listed shows that part first** (D265), as the bigger news, so on its page
// the rule checks instead that **the "No longer listed" part starts within the first screen**, at
// the same limits.
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/**
 * Where the first change's "Now" ends, and where the "No longer listed" part starts, each in px
 * from the top of the page, or `null` where the page has none.
 */
export interface FirstNow {
  readonly bottom: number | null;
  readonly gone: number | null;
}

/** The first screen's height at `width`, where the rule holds there, or `undefined`. */
export function firstScreenOf(width: number): number | undefined {
  return width === 390 ? 844 : width === 2560 ? 1300 : undefined;
}

/** Measures the first "Now" and the "No longer listed" part. Runs in the page: self-contained. */
function measure(): FirstNow {
  const now = document.querySelector("main .head ~ .part .changes > li:first-child dd.now");
  const gone = document.querySelector("main .head ~ .part.gone");
  return {
    bottom:
      now !== null && now.getClientRects().length > 0
        ? now.getBoundingClientRect().bottom + scrollY
        : null,
    gone:
      gone !== null && gone.getClientRects().length > 0
        ? gone.getBoundingClientRect().top + scrollY
        : null,
  };
}

/**
 * A first "Now" that ends below the first screen of a sailing's page is a finding; on a sailing no
 * longer listed, a "No longer listed" part that starts below it is instead.
 */
export function judge(measured: FirstNow, page: PageSpec, size: Size): readonly string[] {
  const screen = firstScreenOf(size.width);
  if (screen === undefined || size.zoom !== 1 || !page.path.startsWith("/sailings/")) {
    return [];
  }
  const limit = String(screen);
  if (measured.gone !== null) {
    return measured.gone <= screen
      ? []
      : [
          `The "No longer listed" part starts at ${String(Math.round(measured.gone))}px, below ${limit}px`,
        ];
  }
  if (measured.bottom === null || measured.bottom <= screen) {
    return [];
  }
  return [
    `The first change's Now ends at ${String(Math.round(measured.bottom))}px, below ${limit}px`,
  ];
}

/**
 * Pushes the first change's "Now", and any "No longer listed" part, down past any first screen.
 * Runs in the page: self-contained.
 */
function lower(): void {
  for (const selector of ["main .changes > li:first-child dd.now", "main .part.gone"]) {
    document
      .querySelector<HTMLElement>(selector)
      ?.style.setProperty("margin-top", "1500px", "important");
  }
}

export const rule = ruleOf<FirstNow>({
  name: "first-now",
  measure,
  judge,
  plants: { "first-now": lower },
});
