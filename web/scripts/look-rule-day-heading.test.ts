import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { judge, rule } from "./look-rule-day-heading.ts";

const PAGE: PageSpec = { path: "/sailings/x", signedIn: true, nav: [], rebuilt: true };

describe("day-heading", () => {
  it("passes when every day's heading is one line", () => {
    expect(judge({ twoLines: [] }, PAGE, { width: 390, zoom: 1 })).toStrictEqual([]);
  });

  it("finds a day's heading on two lines, at each size but 200% text", () => {
    const measured = { twoLines: ["Day 10 Wednesday 2028-01-19", "Day 11 Thursday 2028-01-20"] };
    for (const width of [390, 1280, 2560]) {
      expect(judge(measured, PAGE, { width, zoom: 1 })).toStrictEqual([
        'Day headings on two lines: 2, the first "Day 10 Wednesday 2028-01-19"',
      ]);
    }
    expect(judge(measured, PAGE, { width: 390, zoom: 2 })).toStrictEqual([]);
  });

  it("plants its own fault, by its name", () => {
    expect(rule.name).toBe("day-heading");
    expect(Object.keys(rule.plants)).toStrictEqual(["day-heading"]);
  });
});
