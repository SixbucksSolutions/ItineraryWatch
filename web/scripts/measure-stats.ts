// The statistics `measure.ts` records for each cell: the median, minimum and maximum of its runs
// (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are load-bearing. **A cell MUST be given
// its runs' values whole**, so that T04 can tell a change from the noise the range shows.

/** The summary of one cell's values. */
export interface Summary {
  readonly median: number;
  readonly min: number;
  readonly max: number;
  readonly runs: number;
}

/** The summary of `values`, which MUST NOT be empty. */
export function summarize(values: readonly number[]): Summary {
  if (values.length === 0) {
    throw new RangeError("A cell has no value to summarize.");
  }
  const sorted = values.toSorted((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  const median =
    sorted.length % 2 === 1
      ? (sorted[middle] ?? Number.NaN)
      : ((sorted[middle - 1] ?? Number.NaN) + (sorted[middle] ?? Number.NaN)) / 2;
  return {
    median,
    min: sorted[0] ?? Number.NaN,
    max: sorted.at(-1) ?? Number.NaN,
    runs: sorted.length,
  };
}

/** A number with `digits` decimals, and no trailing zeros after the point's first digit. */
function plain(value: number, digits: number): string {
  return value.toFixed(digits);
}

/** `median [min-max]` for `summary`, each with `digits` decimals. */
export function format(summary: Readonly<Summary>, digits: number): string {
  const { median, min, max } = summary;
  return `${plain(median, digits)} [${plain(min, digits)}–${plain(max, digits)}]`;
}

/**
 * Whether `again` agrees with `first` within the noise both show: their ranges overlap, or their
 * medians differ by no more than `tolerance`. **This is the test of "the same numbers on the same
 * build within the noise"**, applied to every cell of a second run.
 */
export function agrees(
  first: Readonly<Summary>,
  again: Readonly<Summary>,
  tolerance: number,
): boolean {
  const overlap = first.min <= again.max && again.min <= first.max;
  return overlap || Math.abs(first.median - again.median) <= tolerance;
}

/** The summary of the values that are not `null`, or `null` when none is. */
export function some(values: readonly (number | null)[]): Summary | null {
  const found = values.filter((value): value is number => value !== null);
  return found.length === 0 ? null : summarize(found);
}

/** What a table writes for a number no run had. */
export const MISSING = "None";

/** `summary` as `format` writes it, or `MISSING` for `null`. */
export function cellText(summary: Readonly<Summary> | null, digits: number): string {
  return summary === null ? MISSING : format(summary, digits);
}
