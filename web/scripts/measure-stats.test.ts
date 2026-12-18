import { describe, expect, it } from "vitest";

import { agrees, format, summarize } from "./measure-stats.ts";

describe("summarize", () => {
  it("gives the middle value of an odd count and the mean of the middle two of an even one", () => {
    expect(summarize([5, 1, 3])).toEqual({ median: 3, min: 1, max: 5, runs: 3 });
    expect(summarize([4, 1, 2, 3])).toEqual({ median: 2.5, min: 1, max: 4, runs: 4 });
  });

  it("does not change its argument", () => {
    const values = [3, 1, 2];
    summarize(values);
    expect(values).toEqual([3, 1, 2]);
  });

  it("refuses no value", () => {
    expect(() => summarize([])).toThrow(RangeError);
  });
});

describe("format", () => {
  it("writes median, then min and max in brackets", () => {
    expect(format(summarize([1200, 1100, 1300]), 0)).toBe("1200 [1100–1300]");
    expect(format(summarize([0, 0, 0.0123]), 3)).toBe("0.000 [0.000–0.012]");
  });
});

describe("agrees", () => {
  it("accepts overlapping ranges and near medians, and refuses the rest", () => {
    const first = summarize([100, 110, 120]);
    expect(agrees(first, summarize([115, 125, 135]), 0)).toBe(true);
    expect(agrees(first, summarize([130, 131, 132]), 5)).toBe(false);
    expect(agrees(first, summarize([123, 124, 125]), 15)).toBe(true);
  });
});
