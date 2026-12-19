// Turns the samples of `measure.ts` into cells, the record's tables, the epic's targets and the
// comparison of two runs (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are load-bearing.
//
// **A cell is a page, a width and a visit, cold or warm; its numbers are each run's, summarized as
// the median and the range** (`measure-stats.ts`).
import type { Sample } from "./measure-run.ts";
import { LABELS, type PageId } from "./measure-plan.ts";
import { agrees, cellText, format, some, summarize, type Summary } from "./measure-stats.ts";
import { type CellFonts, fontsOfCell } from "./measure-report-fonts.ts";

/** A sample and the run it came from, as the results file holds it. */
export type Recorded = Sample & { readonly run: number };

/** One cell's summaries. */
export interface Cell {
  readonly page: PageId;
  readonly width: number;
  readonly mode: "cold" | "warm";
  readonly lcp: Summary | null;
  readonly clsLoad: Summary;
  readonly clsLeave: Summary | null;
  readonly replaced: Summary;
  readonly fontChanges: Summary;
  readonly webFonts: Summary;
  /** What Chrome drew the text in, or `null` when no run of the cell read it (`fontsOfCell`). */
  readonly fonts: CellFonts | null;
  readonly bytesApp: Summary;
  readonly bytesApi: Summary;
  readonly bytesClerk: Summary;
  readonly bytesOther: Summary;
  readonly lastText: Summary | null;
}

const PAGE_ORDER: readonly PageId[] = [
  "home",
  "watch",
  "sailing",
  "new",
  "change",
  "settings",
  "admin",
  "privacy",
  "notFound",
];

/** The cells of `samples`, pages in the walk's order, then widths, cold before warm. */
export function cellsOf(samples: readonly Recorded[]): readonly Cell[] {
  const groups = new Map<string, Recorded[]>();
  for (const sample of samples) {
    const key = `${sample.page}|${String(sample.width)}|${sample.mode}`;
    groups.set(key, [...(groups.get(key) ?? []), sample]);
  }
  const cells = [...groups.values()].map((group: readonly Recorded[]): Cell => {
    const [first] = group;
    if (first === undefined) {
      throw new Error("A cell has no sample.");
    }
    return {
      page: first.page,
      width: first.width,
      mode: first.mode,
      lcp: some(group.map(({ lcpMs }) => lcpMs)),
      clsLoad: summarize(group.map(({ clsLoad }) => clsLoad)),
      clsLeave: some(group.map(({ clsLeave }) => clsLeave)),
      replaced: summarize(group.map(({ replaced }) => replaced.length)),
      fontChanges: summarize(group.map(({ fontChanges }) => fontChanges.length)),
      webFonts: summarize(group.map(({ webFonts }) => webFonts.length)),
      fonts: fontsOfCell(group),
      bytesApp: summarize(group.map(({ bytes }) => bytes.app)),
      bytesApi: summarize(group.map(({ bytes }) => bytes.api)),
      bytesClerk: summarize(group.map(({ bytes }) => bytes.clerk)),
      bytesOther: summarize(group.map(({ bytes }) => bytes.other)),
      lastText: some(group.map(({ lastTextMs }) => lastTextMs)),
    };
  });
  return cells.toSorted(
    (a, b) =>
      PAGE_ORDER.indexOf(a.page) - PAGE_ORDER.indexOf(b.page) ||
      a.width - b.width ||
      (a.mode === b.mode ? 0 : a.mode === "cold" ? -1 : 1),
  );
}

/** The baseline table: one row a cell. Times are milliseconds, bytes the wire's, CLS unitless. */
export function tableMarkdown(cells: readonly Cell[]): string {
  const header = [
    "| Page | Width | Visit | LCP (ms) | CLS at load | CLS through leaving | Text replaced | Text settled (ms) | App bytes | API bytes | Clerk bytes |",
    "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
  ];
  const rows = cells.map((cell) =>
    [
      LABELS[cell.page],
      String(cell.width),
      cell.mode === "cold" ? "Cold" : "Warm",
      cellText(cell.lcp, 0),
      cellText(cell.clsLoad, 4),
      cellText(cell.clsLeave, 4),
      cellText(cell.replaced, 0),
      cellText(cell.lastText, 0),
      cellText(cell.bytesApp, 0),
      cellText(cell.bytesApi, 0),
      cellText(cell.bytesClerk, 0),
    ].join(" | "),
  );
  return [...header, ...rows.map((row) => `| ${row} |`)].join("\n");
}

/**
 * The "No font swap" target: in no run of any cell did a drawn text change its font, did the page
 * go from no web font at its first reading to one at rest, or did the reading at rest find no font.
 */
function fontTarget(cells: readonly Cell[]): TargetResult {
  const target =
    "No font swap: Inter preloaded with `font-display: optional`, a page drawn once in one font";
  const unread = cells.filter(({ fonts }) => fonts === null);
  if (unread.length > 0) {
    const loaded = cells.filter((cell) => cell.fontChanges.max > 0 || cell.webFonts.max > 0);
    return {
      target,
      met: false,
      detail: `${String(unread.length)} of ${String(cells.length)} cells have no reading of the fonts Chrome drew in (a results file older than E0.12-T04-S02), so a swap could not be seen; ${String(loaded.length)} of ${String(cells.length)} cells loaded a web font or changed the font family of drawn text`,
    };
  }
  const of = (found: readonly Cell[]): string =>
    `${String(found.length)} of ${String(cells.length)}`;
  const swapping = cells.filter(({ fonts }) => (fonts?.swaps.max ?? 0) > 0);
  const empty = cells.filter(({ fonts }) => (fonts?.emptyAtRest ?? 0) > 0);
  const arrived = cells.filter(({ fonts }) => (fonts?.webArrived ?? 0) > 0);
  const inWeb = cells.filter(({ fonts }) => fonts !== null && fonts.webAtRest === fonts.runs);
  const reasons = [
    `${of(swapping)} cells swapped the font of drawn text in some run`,
    `${of(arrived)} cells had a run whose first reading held no web font and whose reading at rest held one`,
    `${of(empty)} cells had a run with no font read at rest, so a swap could not be seen`,
  ];
  return {
    target,
    met: swapping.length === 0 && arrived.length === 0 && empty.length === 0,
    detail: `${reasons.join("; ")}; ${of(inWeb)} cells drew in a web font at rest in every run; ${worst(cells, (cell) => cell.fonts?.swaps.max ?? null)}`,
  };
}

/** The epic's LCP targets, in milliseconds. */
export const LCP_WARM_MS = 1000;
export const LCP_COLD_MS = 2500;

/** One of the epic's targets for item 4 and whether the baseline meets it. */
export interface TargetResult {
  readonly target: string;
  readonly met: boolean;
  readonly detail: string;
}

function worst(cells: readonly Cell[], value: (cell: Cell) => number | null): string {
  let found: { cell: Cell; value: number } | undefined;
  for (const cell of cells) {
    const number = value(cell);
    if (number !== null && (found === undefined || number > found.value)) {
      found = { cell, value: number };
    }
  }
  return found === undefined
    ? "no value"
    : `worst ${found.value.toFixed(found.value < 10 && !Number.isInteger(found.value) ? 4 : 0)} at ${LABELS[found.cell.page]}, ${String(found.cell.width)}px, ${found.cell.mode}`;
}

/**
 * Judge `cells` against the epic's targets for item 4: no layout shift, no font swap, nothing
 * drawn replaced by other words, and Largest Contentful Paint of 1.0s or less warm and 2.5s or
 * less cold. **The LCP targets are judged on every cell's median; layout shift and replaced text
 * on every cell's maximum**, so one run that shifts or replaces text fails them; **and the font
 * target on every run**, since one swap is one too many, and as not met when the cells do not hold
 * the fonts Chrome drew in or a run read none at rest. Each detail names the worst cell.
 */
export function evaluateTargets(cells: readonly Cell[]): readonly TargetResult[] {
  const shifting = cells.filter((cell) => cell.clsLoad.max > 0 || (cell.clsLeave?.max ?? 0) > 0);
  const replacing = cells.filter((cell) => cell.replaced.max > 0);
  const slow = (mode: "cold" | "warm", limit: number): Cell[] =>
    cells.filter((cell) => cell.mode === mode && (cell.lcp?.median ?? 0) > limit);
  const lcp = (cell: Cell): number | null => cell.lcp?.median ?? null;
  const warm = cells.filter((cell) => cell.mode === "warm");
  const cold = cells.filter((cell) => cell.mode === "cold");
  const warmSlow = slow("warm", LCP_WARM_MS);
  const coldSlow = slow("cold", LCP_COLD_MS);
  return [
    {
      target: "No layout shift: CLS of 0 on every page, at load and on going to another page",
      met: shifting.length === 0,
      detail: `${String(shifting.length)} of ${String(cells.length)} cells had a shift in some run; ${worst(cells, (cell) => Math.max(cell.clsLoad.max, cell.clsLeave?.max ?? 0))}`,
    },
    fontTarget(cells),
    {
      target: "Nothing drawn is replaced by other words",
      met: replacing.length === 0,
      detail: `${String(replacing.length)} of ${String(cells.length)} cells replaced drawn text in some run; ${worst(cells, (cell) => cell.replaced.max)}`,
    },
    {
      target: "LCP of 1.0s or less on a page reached by a link, warm",
      met: warmSlow.length === 0,
      detail: `${String(warm.length - warmSlow.length)} of ${String(warm.length)} warm cells at or under 1000ms on their median; ${worst(warm, lcp)}`,
    },
    {
      target: "LCP of 2.5s or less on a first visit, with Lighthouse's desktop throttling",
      met: coldSlow.length === 0,
      detail: `${String(cold.length - coldSlow.length)} of ${String(cold.length)} cold cells at or under 2500ms on their median; ${worst(cold, lcp)}`,
    },
  ];
}

/** The tolerances for two runs of one build, one for each metric: the noise the runs may show. */
export const TOLERANCE = {
  lcpMs: 100,
  cls: 0.005,
  bytesRatio: 0.02,
} as const;

/** One cell's disagreement between two runs. */
export interface Disagreement {
  readonly cell: string;
  readonly metric: string;
  readonly first: string;
  readonly again: string;
}

/**
 * The cells of `again` that disagree with `first`'s, metric by metric: LCP and the shifts within
 * `TOLERANCE` or by overlapping ranges, the bytes within 2%, and the count of replaced texts
 * exactly. **The same build MUST give the same numbers within the noise**, so each disagreement is
 * listed with both values.
 */
export function compareRuns(
  first: readonly Cell[],
  again: readonly Cell[],
): { readonly compared: number; readonly disagreements: readonly Disagreement[] } {
  const disagreements: Disagreement[] = [];
  let compared = 0;
  const check = (
    cell: string,
    metric: string,
    one: Summary | null,
    two: Summary | null,
    tolerance: number,
    digits: number,
  ): void => {
    if (one === null || two === null) {
      return;
    }
    compared += 1;
    if (!agrees(one, two, tolerance)) {
      disagreements.push({
        cell,
        metric,
        first: format(one, digits),
        again: format(two, digits),
      });
    }
  };
  for (const a of first) {
    const b = again.find(
      (cell) => cell.page === a.page && cell.width === a.width && cell.mode === a.mode,
    );
    const name = `${LABELS[a.page]} ${String(a.width)} ${a.mode}`;
    if (b === undefined) {
      disagreements.push({ cell: name, metric: "cell", first: "present", again: "missing" });
      continue;
    }
    check(name, "LCP (ms)", a.lcp, b.lcp, TOLERANCE.lcpMs, 0);
    check(name, "CLS at load", a.clsLoad, b.clsLoad, TOLERANCE.cls, 4);
    check(name, "CLS through leaving", a.clsLeave, b.clsLeave, TOLERANCE.cls, 4);
    check(name, "Text replaced", a.replaced, b.replaced, 0, 0);
    for (const [metric, one, two] of [
      ["App bytes", a.bytesApp, b.bytesApp],
      ["API bytes", a.bytesApi, b.bytesApi],
      ["Clerk bytes", a.bytesClerk, b.bytesClerk],
    ] as const) {
      check(name, metric, one, two, one.median * TOLERANCE.bytesRatio, 0);
    }
  }
  return { compared, disagreements };
}
