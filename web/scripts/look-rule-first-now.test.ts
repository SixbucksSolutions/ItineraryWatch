import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { firstScreenOf, judge, rule } from "./look-rule-first-now.ts";

const SAILING: PageSpec = { path: "/sailings/x", signedIn: true, nav: [], rebuilt: true };
const PHONE = { width: 390, zoom: 1 };
const WIDE = { width: 2560, zoom: 1 };

describe("first-now", () => {
  it("holds a phone's first screen to 844px and 2560's to 1,300px, and no other width", () => {
    expect(firstScreenOf(390)).toBe(844);
    expect(firstScreenOf(2560)).toBe(1300);
    expect(firstScreenOf(1280)).toBeUndefined();
  });

  it("passes a first Now that ends within the first screen, or a page with none", () => {
    expect(judge({ bottom: 844 }, SAILING, PHONE)).toStrictEqual([]);
    expect(judge({ bottom: 1300 }, SAILING, WIDE)).toStrictEqual([]);
    expect(judge({ bottom: null }, SAILING, PHONE)).toStrictEqual([]);
  });

  it("finds a first Now that ends below the first screen, at 390 and 2560", () => {
    expect(judge({ bottom: 844.6 }, SAILING, PHONE)).toStrictEqual([
      "The first change's Now ends at 845px, below 844px",
    ]);
    expect(judge({ bottom: 1301 }, SAILING, WIDE)).toStrictEqual([
      "The first change's Now ends at 1301px, below 1300px",
    ]);
  });

  it("holds at neither 1280 nor 200% text, nor on a page that is not a sailing's", () => {
    expect(judge({ bottom: 5000 }, SAILING, { width: 1280, zoom: 1 })).toStrictEqual([]);
    expect(judge({ bottom: 5000 }, SAILING, { width: 390, zoom: 2 })).toStrictEqual([]);
    expect(judge({ bottom: 5000 }, { ...SAILING, path: "/watches/x" }, PHONE)).toStrictEqual([]);
  });

  it("plants its own fault, by its name", () => {
    expect(rule.name).toBe("first-now");
    expect(Object.keys(rule.plants)).toStrictEqual(["first-now"]);
  });
});
