import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { judge, rule } from "./look-rule-fill-reach.ts";

const PAGE: PageSpec = { path: "/", signedIn: false, nav: [], rebuilt: true };
const PHONE = { width: 390, zoom: 1 } as const;

describe("fill-reach", () => {
  it("passes panels that reach past the column by one amount on both sides", () => {
    const reach = { panels: [{ left: 16, right: 16.4 }], reaches: ["16.0"] };
    expect(judge(reach, PAGE, PHONE)).toEqual([]);
  });

  it("finds a panel that reaches further on one side than the other", () => {
    const reach = { panels: [{ left: 16, right: 0 }], reaches: ["16.0", "0.0"] };
    expect(judge(reach, PAGE, PHONE)).toEqual([
      "A panel reaches 16.0px past the column's left and 0.0px past its right",
      "Fills reach past their column by 16.0 and 0.0px",
    ]);
  });

  it("finds fills that reach by more than one amount", () => {
    expect(judge({ panels: [], reaches: ["16.0", "40.0"] }, PAGE, PHONE)).toEqual([
      "Fills reach past their column by 16.0 and 40.0px",
    ]);
  });

  it("has its own fault", () => {
    expect(Object.keys(rule.plants)).toEqual(["fill-reach"]);
  });
});
