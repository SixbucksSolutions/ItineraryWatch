import { describe, expect, it } from "vitest";

import type { PlatformFonts } from "./measure-fonts.ts";
import {
  type Cell,
  cellsOf,
  compareRuns,
  evaluateTargets,
  type Recorded,
  tableMarkdown,
} from "./measure-report.ts";
import { fontsOfCell, fontTableMarkdown } from "./measure-report-fonts.ts";

const INTER = "Inter Variable (web)";
const SYSTEM = "DejaVu Sans";

/** A page drawn in `atFirst` and then `atRest`, with `swaps` swaps. */
function drawn(atFirst: string, atRest: string, swaps = 0): PlatformFonts {
  return {
    readings: 3,
    firstLagMs: 14,
    atFirst: [atFirst],
    atRest: [atRest],
    swaps: Array.from({ length: swaps }, () => ({
      text: "A heading",
      from: [atFirst],
      to: [atRest],
      t: 840,
    })),
  };
}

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
    platformFonts: drawn(INTER, INTER),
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
    expect(lines[2]).toMatch(/^\| `\/` \| 1280 \| Cold \|/u);
  });

  it("writes None for a number no run had", () => {
    expect(tableMarkdown([cellOf({ clsLeave: null })])).toContain("| None |");
  });
});

describe("fontsOfCell", () => {
  it("counts the runs drawn in a web font at first and at rest, and sums up the swaps", () => {
    const fonts = fontsOfCell([
      sample({ platformFonts: drawn(INTER, INTER), run: 1 }),
      sample({ platformFonts: drawn(SYSTEM, SYSTEM), run: 2 }),
      sample({ platformFonts: drawn(SYSTEM, INTER, 2), run: 3 }),
    ]);
    expect(fonts).toMatchObject({
      webAtFirst: 1,
      webAtRest: 2,
      runs: 3,
      atRest: [SYSTEM, INTER],
      swaps: { median: 0, min: 0, max: 2 },
      emptyAtRest: 0,
      webArrived: 1,
      firstLag: { median: 14 },
    });
  });

  // A results file older than E0.12-T04-S02, such as the baseline's, did not read the fonts.
  it("is null for runs that did not read the fonts", () => {
    const { platformFonts: _unread, ...older } = sample();
    expect(fontsOfCell([older])).toBeNull();
  });
});

describe("fontTableMarkdown", () => {
  it("writes one row a cell, with its swaps and how many runs drew in a web font", () => {
    const lines = fontTableMarkdown(
      cellsOf([sample({ platformFonts: drawn(SYSTEM, SYSTEM) }), sample({ run: 2 })]),
    ).split("\n");
    expect(lines).toHaveLength(3);
    expect(lines[0]).toMatch(
      /^\| Page \| Width \| Visit \| Font swaps \| Web font at first paint /u,
    );
    expect(lines[2]).toBe(
      `| \`/\` | 1280 | Cold | 0 [0–0] | 1 of 2 | 1 of 2 | ${SYSTEM}, ${INTER} | 14 [14–14] |`,
    );
  });
});

describe("evaluateTargets", () => {
  it("meets every target for a clean page drawn in one font", () => {
    const results = evaluateTargets([cellOf(), cellOf({ mode: "warm", lcpMs: 200 })]);
    expect(results.map(({ met }) => met)).toEqual([true, true, true, true, true]);
    expect(results[1]?.detail).toContain("0 of 2 cells swapped");
    expect(results[1]?.detail).toContain("2 of 2 cells drew in a web font at rest in every run");
  });

  it("fails each target a bad cell breaks, and names the worst cell", () => {
    const results = evaluateTargets([
      cellOf({
        clsLoad: 0.02,
        replaced: [{ before: "a", after: null, t: 1 }],
        lcpMs: 3000,
        platformFonts: drawn(SYSTEM, INTER, 2),
      }),
      cellOf({ mode: "warm", lcpMs: 1500 }),
    ]);
    expect(results.map(({ met }) => met)).toEqual([false, false, false, false, false]);
    expect(results[0]?.detail).toContain("worst 0.0200 at `/`, 1280px, cold");
    expect(results[1]?.detail).toContain("1 of 2 cells swapped");
    expect(results[1]?.detail).toContain("worst 2 at `/`, 1280px, cold");
    expect(results[3]?.detail).toContain("worst 1500");
  });

  // A Chromium where every `CSS.getPlatformFontsForNode` fails would read no font and no swap.
  it("does not meet the font target when a run read no font at rest", () => {
    const [, font] = evaluateTargets([
      cellOf({ platformFonts: { ...drawn(INTER, INTER), atFirst: [], atRest: [] } }),
    ]);
    expect(font?.met).toBe(false);
    expect(font?.detail).toContain("1 of 1 cells had a run with no font read at rest");
  });

  // A node replaced by one with the same words in the web font is no swap of one node.
  it("does not meet the font target when a page went from no web font to one", () => {
    const [, font] = evaluateTargets([cellOf({ platformFonts: drawn(SYSTEM, INTER) })]);
    expect(font?.met).toBe(false);
    expect(font?.detail).toContain(
      "1 of 1 cells had a run whose first reading held no web font and whose reading at rest held one",
    );
  });

  it("meets the font target for a page drawn in the system's font to the end", () => {
    const [, font] = evaluateTargets([cellOf({ platformFonts: drawn(SYSTEM, SYSTEM) })]);
    expect(font?.met).toBe(true);
  });

  // The baseline's results file did not read the fonts, so it cannot meet the font target.
  it("does not meet the font target when a cell did not read the fonts", () => {
    const { platformFonts: _unread, ...older } = sample();
    const [font] = evaluateTargets(cellsOf([older])).slice(1);
    expect(font?.met).toBe(false);
    expect(font?.detail).toContain("1 of 1 cells have no reading of the fonts Chrome drew in");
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
