import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { type Edge, judge, rule } from "./look-rule-column-edges.ts";

const PAGE: PageSpec = { path: "/", signedIn: true, nav: [], rebuilt: true };
const ON: Edge = { what: "h1.", side: "left", at: 56, want: 56, wide: false };

describe("column-edges", () => {
  it("passes edges on the column, within 0.6px", () => {
    expect(judge([ON, { ...ON, at: 56.5 }], PAGE, { width: 390, zoom: 1 })).toEqual([]);
  });

  it("finds an edge off the column by more than 0.6px, at any size", () => {
    expect(judge([{ ...ON, at: 62 }], PAGE, { width: 390, zoom: 2 })).toEqual([
      "h1.'s left edge is 6.0px off the column's",
    ]);
  });

  it("counts the wide edges at 1280 and wider, at 100% text, alone", () => {
    const button: Edge = { what: "a.button", side: "right", at: 1100, want: 1104, wide: true };
    expect(judge([button], PAGE, { width: 390, zoom: 1 })).toEqual([]);
    expect(judge([button], PAGE, { width: 390, zoom: 2 })).toEqual([]);
    expect(judge([button], PAGE, { width: 1280, zoom: 1 })).toEqual([
      "a.button's right edge is -4.0px off the column's",
    ]);
  });

  it("has its own fault", () => {
    expect(Object.keys(rule.plants)).toEqual(["column-edge"]);
  });
});
