// What `measure.ts`' cells say of the fonts Chrome drew their text in, and their table
// (E0.12-T04-S02, D253). RFC 2119 keywords; the capitals are load-bearing. The readings and the
// swaps are `measure-fonts.ts`'; the target is judged in `measure-report.ts`, which imports this
// module and is imported by none of it.
import type { PlatformFonts } from "./measure-fonts.ts";
import { LABELS, type PageId } from "./measure-plan.ts";
import type { Sample } from "./measure-run.ts";
import { cellText, format, MISSING, some, summarize, type Summary } from "./measure-stats.ts";

/** What a cell's runs say of the fonts Chrome drew its text in (`measure-fonts.ts`). */
export interface CellFonts {
  /** The swaps of drawn text in each run. */
  readonly swaps: Summary;
  /** How many runs drew some text in a web font in their first reading, and at rest. */
  readonly webAtFirst: number;
  readonly webAtRest: number;
  /** How many runs read the fonts. */
  readonly runs: number;
  /**
   * How many runs read no font at rest: a reading that failed, or a page with no drawn text. **Such
   * a run MUST NOT pass the font target**, since a reading that always fails would see no swap.
   */
  readonly emptyAtRest: number;
  /**
   * How many runs drew no text in a web font at their first reading and some at rest: a swap seen
   * on the page as a whole, whichever nodes carried it, such as a node replaced by one with the
   * same words in the web font, which `swapsOf` does not follow from one node to another.
   */
  readonly webArrived: number;
  /** The fonts the drawn text used at rest, over every run, sorted and each once. */
  readonly atRest: readonly string[];
  /** Milliseconds from the first contentful paint to the first reading, in each run. */
  readonly firstLag: Summary | null;
}

/** Whether `fonts` holds a web font, which `fontName` marks "(web)". */
function hasWebFont(fonts: readonly string[]): boolean {
  return fonts.some((name) => name.endsWith(" (web)"));
}

/** What `samples` say of fonts, or `null` when none of them read the fonts. */
export function fontsOfCell(samples: readonly Sample[]): CellFonts | null {
  const read = samples
    .map(({ platformFonts }) => platformFonts)
    .filter((fonts): fonts is PlatformFonts => fonts !== undefined);
  if (read.length === 0) {
    return null;
  }
  return {
    swaps: summarize(read.map(({ swaps }) => swaps.length)),
    webAtFirst: read.filter(({ atFirst }) => hasWebFont(atFirst)).length,
    webAtRest: read.filter(({ atRest }) => hasWebFont(atRest)).length,
    runs: read.length,
    emptyAtRest: read.filter(({ atRest }) => atRest.length === 0).length,
    webArrived: read.filter(({ atFirst, atRest }) => !hasWebFont(atFirst) && hasWebFont(atRest))
      .length,
    atRest: [...new Set(read.flatMap(({ atRest }) => atRest))].toSorted(),
    firstLag: some(read.map(({ firstLagMs }) => firstLagMs)),
  };
}

/**
 * The fonts' table: one row a cell, with its swaps, how many runs drew in a web font at their first
 * reading and at rest, the fonts at rest, and how long after the first paint the first reading was.
 */
export function fontTableMarkdown(
  cells: readonly {
    readonly page: PageId;
    readonly width: number;
    readonly mode: "cold" | "warm";
    readonly fonts: CellFonts | null;
  }[],
): string {
  const header = [
    "| Page | Width | Visit | Font swaps | Web font at first paint | Web font at rest | Fonts at rest | First reading after the first paint (ms) |",
    "| --- | --- | --- | --- | --- | --- | --- | --- |",
  ];
  const rows = cells.map(({ page, width, mode, fonts }) =>
    [
      LABELS[page],
      String(width),
      mode === "cold" ? "Cold" : "Warm",
      fonts === null ? MISSING : format(fonts.swaps, 0),
      fonts === null ? MISSING : `${String(fonts.webAtFirst)} of ${String(fonts.runs)}`,
      fonts === null ? MISSING : `${String(fonts.webAtRest)} of ${String(fonts.runs)}`,
      fonts === null ? MISSING : fonts.atRest.join(", "),
      cellText(fonts?.firstLag ?? null, 0),
    ].join(" | "),
  );
  return [...header, ...rows.map((row) => `| ${row} |`)].join("\n");
}
