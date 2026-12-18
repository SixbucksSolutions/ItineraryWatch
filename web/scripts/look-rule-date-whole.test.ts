import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { judge, type Parted, rule } from "./look-rule-date-whole.ts";

const PAGE: PageSpec = { path: "/", signedIn: true, nav: [], rebuilt: true };
const DATE: Parted = { text: "2028-01-16", needs: 110, room: 300, weekday: false };

describe("date-whole", () => {
  it("finds a date on two lines where its block could hold it", () => {
    expect(judge([DATE], PAGE, { width: 390, zoom: 1 })).toEqual([
      '"2028-01-16" is on two lines, needing 110px of 300px',
    ]);
  });

  it("passes a date that its block could not hold on one line", () => {
    expect(judge([{ ...DATE, needs: 320 }], PAGE, { width: 390, zoom: 2 })).toEqual([]);
  });

  it("lets a weekday stand above its date at 200% text, and nowhere else", () => {
    const weekday = { ...DATE, text: "Sunday 2028-01-16", weekday: true };
    expect(judge([weekday], PAGE, { width: 390, zoom: 2 })).toEqual([]);
    expect(judge([weekday], PAGE, { width: 390, zoom: 1 })).toHaveLength(1);
  });

  it("has its own fault", () => {
    expect(Object.keys(rule.plants)).toEqual(["date-broken"]);
  });
});
