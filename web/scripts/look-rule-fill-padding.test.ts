import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { judge, rule } from "./look-rule-fill-padding.ts";

const PAGE: PageSpec = { path: "/", signedIn: false, nav: [], rebuilt: true };

describe("fill-padding", () => {
  it("passes a page whose words keep inside their fills' padding", () => {
    expect(judge([], PAGE, { width: 390, zoom: 1 })).toEqual([]);
  });

  it("finds each line that runs into its fill's padding", () => {
    expect(judge([{ text: "Planted words", by: 12.34 }], PAGE, { width: 390, zoom: 1 })).toEqual([
      'Words run 12.3px into their fill\'s padding: "Planted words"',
    ]);
  });

  it("has its own fault", () => {
    expect(Object.keys(rule.plants)).toEqual(["fill-padding"]);
  });
});
