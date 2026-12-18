// The mock's "A day's heading is one line" (`check.mjs`), for a sailing's days (E0.12-T03-S03,
// D257; the rulings, agreed 1). RFC 2119 keywords; the capitals are load-bearing.
//
// **Each day's heading, "Day 3" then its weekday and date, MUST be one line**, wherever a page
// draws `.day .date`: one taller than one and a half of its own lines is on two. **At 200% text a
// heading MAY take two lines**, as the mock's check allows, since a phone's column then holds about
// 12 of its characters.
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** Each drawn day's heading that takes more than one line, by its words. */
export interface DayHeadings {
  readonly twoLines: readonly string[];
}

/** Measures the page's days' headings. Runs in the page: self-contained. */
function measure(): DayHeadings {
  const twoLines: string[] = [];
  for (const heading of document.querySelectorAll<HTMLElement>("main .day .date")) {
    if (heading.getClientRects().length === 0) {
      continue;
    }
    const line = Number(getComputedStyle(heading).lineHeight.replace("px", ""));
    if (heading.getBoundingClientRect().height > line * 1.5) {
      twoLines.push((heading.textContent ?? "").replaceAll(/\s+/gu, " ").trim());
    }
  }
  return { twoLines };
}

/** A day's heading on two lines is a finding, but at 200% text. */
export function judge(measured: DayHeadings, _page: PageSpec, size: Size): readonly string[] {
  if (size.zoom !== 1 || measured.twoLines.length === 0) {
    return [];
  }
  return [
    `Day headings on two lines: ${String(measured.twoLines.length)}, the first "${measured.twoLines[0] ?? ""}"`,
  ];
}

/** Squeezes the first day's heading into a narrow box. Runs in the page: self-contained. */
function squeeze(): void {
  document
    .querySelector<HTMLElement>("main .day .date")
    ?.style.setProperty("max-width", "5em", "important");
}

export const rule = ruleOf<DayHeadings>({
  name: "day-heading",
  measure,
  judge,
  plants: { "day-heading": squeeze },
});
