import { describe, expect, it } from "vitest";

import { judge, rule } from "./look-rule-button-edge.ts";

describe("button-edge", () => {
  it("passes a button on the column's edge, or well short of it", () => {
    expect(
      judge([
        { gap: 0, text: "On the edge" },
        { gap: 0.5, text: "Within rounding" },
        { gap: 24, text: "Well short" },
        { gap: 300, text: "Far short" },
        { gap: -2, text: "Past the edge, which the edge rule's to judge" },
      ]),
    ).toStrictEqual([]);
  });

  it("finds each button that ends a little short of the edge, a near miss", () => {
    expect(
      judge([
        { gap: 0.7, text: "Save this watch" },
        { gap: 12, text: "Cancel" },
        { gap: 23.5, text: "Change or remove this watch" },
      ]),
    ).toStrictEqual([
      `A button ends 0.7px short of the column's edge: "Save this watch"`,
      `A button ends 12.0px short of the column's edge: "Cancel"`,
      `A button ends 23.5px short of the column's edge: "Change or remove this watch"`,
    ]);
  });

  it("has its own fault to plant", () => {
    expect(rule.name).toBe("button-edge");
    expect(Object.keys(rule.plants)).toStrictEqual(["button-near-miss"]);
  });
});
