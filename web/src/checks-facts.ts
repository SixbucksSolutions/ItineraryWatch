// What `GET /watches` and `GET /sailings?watch=` say of the checks and of days (E0.12-T02-S03,
// D247), read from an answer's JSON. RFC 2119 keywords; the capitals are load-bearing.
//
// - **A day MUST be `YYYY-MM-DD`**, and a field that may have none MUST be `null`, never missing.
// - **The checks' two facts, `lastCheckDay` and `checksStopped`, MUST both be present** in an
//   answer of either route, the day a day or `null` and the flag a boolean; **an answer without
//   either, or with one of another shape, is refused whole** by the reader that calls this.
// - **A list of days MUST be newest first and hold each day once**, which a day's text orders as
//   the days do.
export const DATE = /^\d{4}-\d{2}-\d{2}$/u;

/**
 * What every check of every unpaused search says (D247): the day of the newest check, or `null`
 * before any, and whether the checks have stopped, which is when that day is before yesterday
 * (UTC).
 */
export interface ChecksFacts {
  readonly lastCheckDay: string | null;
  readonly checksStopped: boolean;
}

/** A day, `YYYY-MM-DD`, or `null`, from `value`; `undefined` when it is neither. */
export function dayOrNull(value: unknown): string | null | undefined {
  if (value === null) {
    return null;
  }
  return typeof value === "string" && DATE.test(value) ? value : undefined;
}

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
export function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The checks' two facts from `value`, an answer's JSON, or `undefined` when either is not right. */
export function checksFactsOf(value: unknown): ChecksFacts | undefined {
  const { lastCheckDay, checksStopped } = isRecord(value) ? value : {};
  const day = dayOrNull(lastCheckDay);
  if (day === undefined || typeof checksStopped !== "boolean") {
    return undefined;
  }
  return { lastCheckDay: day, checksStopped };
}

/** The days from `value`, or `undefined` when it is not days, each once, newest first. */
export function changeDaysOf(value: unknown): readonly string[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  let before = "9999-99-99";
  for (const day of value as readonly unknown[]) {
    if (typeof day !== "string" || !DATE.test(day) || day >= before) {
      return undefined;
    }
    before = day;
  }
  return value as readonly string[];
}
