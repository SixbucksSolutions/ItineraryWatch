import { describe, expect, it } from "vitest";

import {
  type Cell,
  cellsOf,
  compareRuns,
  evaluateTargets,
  type Recorded,
  tableMarkdown,
} from "./measure-report.ts";

function sample(overrides: Partial<Recorded> = {}): Recorded {
  return {
    page: "home",
    width: 1280,
    mode: "cold",
    lcpMs: 400,
    fcpMs: 300,
    lastTextMs: 900,
    clsLoad: 0,
    clsLeave: 0,
    shifts: [],
    replaced: [],
    fontChanges: [],
    webFonts: [],
    bytes: { app: 1000, api: 100, clerk: 50, other: 0 },
    requests: { app: 3, api: 2, clerk: 2, other: 0 },
    calls: ["POST /login"],
    errors: [],
    run: 1,
    ...overrides,
  };
}

function cellOf(overrides: Partial<Recorded> = {}): Cell {
  const [cell] = cellsOf([sample(overrides)]);
  if (cell === undefined) {
    throw new Error("No cell.");
  }
  return cell;
}

describe("cellsOf", () => {
  it("groups runs into a cell and summarizes each number as its median and range", () => {
    const [cell, ...others] = cellsOf([
      sample({ lcpMs: 300, run: 1 }),
      sample({ lcpMs: 500, run: 2 }),
      sample({ lcpMs: 400, run: 3 }),
    ]);
    expect(others).toEqual([]);
    expect(cell?.lcp).toMatchObject({ median: 400, min: 300, max: 500 });
  });

  it("puts pages in the walk's order, then widths, with cold before warm", () => {
    const cells = cellsOf([
      sample({ page: "admin", width: 390, mode: "warm" }),
      sample({ page: "home", width: 1280, mode: "warm" }),
      sample({ page: "home", width: 1280, mode: "cold" }),
      sample({ page: "home", width: 390, mode: "warm" }),
    ]);
    expect(cells.map(({ page, width, mode }) => `${page} ${String(width)} ${mode}`)).toEqual([
      "home 390 warm",
      "home 1280 cold",
      "home 1280 warm",
      "admin 390 warm",
    ]);
  });

  it("counts replaced texts and keeps an unread leaving as none", () => {
    const cell = cellOf({
      clsLeave: null,
      replaced: [{ before: "Sign in", after: "Your watches", t: 700 }],
    });
    expect(cell.replaced.median).toBe(1);
    expect(cell.clsLeave).toBeNull();
  });
});

describe("tableMarkdown", () => {
  it("writes a header, a rule and one row a cell, with `median [min–max]`", () => {
    const lines = tableMarkdown(cellsOf([sample({ lcpMs: 400 })])).split("\n");
    expect(lines).toHaveLength(3);
    expect(lines[0]).toMatch(/^\| Page \| Width \| Visit \| LCP \(ms\) /u);
    expect(lines[2]).toContain("| 400 [400–400] |");
    expect(lines[2]).toMatch(/^\| `\/` \| 1280 \| cold \|/u);
  });

  it("writes none for a number no run had", () => {
    expect(tableMarkdown([cellOf({ clsLeave: null })])).toContain("| none |");
  });
});

describe("evaluateTargets", () => {
  it("meets the shift, text and LCP targets for a clean page, and never the font one", () => {
    const results = evaluateTargets([cellOf(), cellOf({ mode: "warm", lcpMs: 200 })]);
    expect(results.map(({ met }) => met)).toEqual([true, false, true, true, true]);
  });

  it("fails each target a bad cell breaks, and names the worst cell", () => {
    const results = evaluateTargets([
      cellOf({ clsLoad: 0.02, replaced: [{ before: "a", after: null, t: 1 }], lcpMs: 3000 }),
      cellOf({ mode: "warm", lcpMs: 1500 }),
    ]);
    expect(results.map(({ met }) => met)).toEqual([false, false, false, false, false]);
    expect(results[0]?.detail).toContain("worst 0.0200 at `/`, 1280px, cold");
    expect(results[3]?.detail).toContain("worst 1500");
  });
});

describe("compareRuns", () => {
  it("agrees on two runs inside the noise", () => {
    const first = cellsOf([
      sample({ lcpMs: 400, bytes: { app: 1000, api: 0, clerk: 0, other: 0 } }),
    ]);
    const again = cellsOf([
      sample({ lcpMs: 440, bytes: { app: 1010, api: 0, clerk: 0, other: 0 } }),
    ]);
    expect(compareRuns(first, again).disagreements).toEqual([]);
  });

  it("lists a disagreement with both values, and a cell that is missing", () => {
    const first = cellsOf([sample({ lcpMs: 400 }), sample({ page: "admin", lcpMs: 400 })]);
    const again = cellsOf([sample({ lcpMs: 900 })]);
    const { compared, disagreements } = compareRuns(first, again);
    expect(compared).toBeGreaterThan(0);
    expect(disagreements).toContainEqual({
      cell: "`/` 1280 cold",
      metric: "LCP (ms)",
      first: "400 [400–400]",
      again: "900 [900–900]",
    });
    expect(disagreements).toContainEqual({
      cell: "`/admin` 1280 cold",
      metric: "cell",
      first: "present",
      again: "missing",
    });
  });
});
