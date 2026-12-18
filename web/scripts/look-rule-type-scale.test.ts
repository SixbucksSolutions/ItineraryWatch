import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { GROUPS, judge, rule } from "./look-rule-type-scale.ts";

const PAGE: PageSpec = { path: "/", signedIn: true, nav: [], rebuilt: true };

describe("type-scale", () => {
  it("holds the body's texts to 20px on a phone, and 40px at 200% text", () => {
    const main = { group: 0, what: "main", size: 20 };
    expect(judge([main], PAGE, { width: 390, zoom: 1 })).toEqual([]);
    expect(judge([main], PAGE, { width: 390, zoom: 2 })).toEqual(["main is 20px, not 40.00px"]);
    expect(judge([{ ...main, size: 40 }], PAGE, { width: 390, zoom: 2 })).toEqual([]);
  });

  it("leaves the classes' own sizes alone below 60rem of room", () => {
    expect(judge([{ group: 2, what: "p.lead", size: 24 }], PAGE, { width: 390, zoom: 1 })).toEqual(
      [],
    );
  });

  it("holds each class to its size at 1280 and, in proportion, at 2560", () => {
    const at1280 = GROUPS.map((group, n) => ({ group: n, what: group.selector, size: group.wide }));
    expect(judge(at1280, PAGE, { width: 1280, zoom: 1 })).toEqual([]);
    const at2560 = GROUPS.map((group, n) => ({
      group: n,
      what: group.selector,
      size: group.wide * 1.125,
    }));
    expect(judge(at2560, PAGE, { width: 2560, zoom: 1 })).toEqual([]);
    expect(judge([{ group: 3, what: "h2", size: 28 }], PAGE, { width: 1280, zoom: 1 })).toEqual([
      "h2 is 28px, not 30.00px",
    ]);
  });

  it("has its own fault", () => {
    expect(Object.keys(rule.plants)).toEqual(["type-scale"]);
  });
});
