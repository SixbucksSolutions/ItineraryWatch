// What `GET /sailings?watch=` says of a listed sailing's changes (E0.12-T02-S03, E0.12-T04-S01;
// D247, D266, D269), read from its JSON for `watch-api.ts`' `listedSailingOf`. RFC 2119 keywords;
// the capitals are load-bearing.
//
// - **`changeDays` MUST be days, each once, newest first, and `lastChangeDay` a day or `null`**
//   (`checks-facts.ts`).
// - **`changes` MUST be a list of exactly `{day, kind, words}`**: each `day` a `YYYY-MM-DD` day,
//   each `kind` one of `new`, `changed` and `removed`, and each `words` a list of text, **their
//   days exactly `changeDays`, in order**. A sailing without it, or with one of another shape, is
//   refused, and so is the answer that holds it, as the client's "unexpected" failure.
// - **It is what a watch's page says of each change**, its kind and its words, so that the page
//   reads no sailing's history (D266).
import { changeDaysOf, dayOrNull, isRecord } from "./checks-facts.ts";

/** What happened to a sailing in a check, as the `CHANGE#` item's kind names it. */
export type ChangeKind = "new" | "changed" | "removed";

/** The kinds of change, as the API names them. */
const CHANGE_KINDS: readonly ChangeKind[] = ["new", "changed", "removed"];

/**
 * One of a sailing's changes in the last 7 days: the day of the check that reported it, its kind,
 * and its words: a changed sailing's differences in the API's words, a new one's itinerary's title,
 * or none.
 */
export interface SailingChange {
  readonly day: string;
  readonly kind: ChangeKind;
  readonly words: readonly string[];
}

/** A listed sailing's days of change and its changes on them. */
export interface SailingDays {
  /**
   * The UTC days, `YYYY-MM-DD`, of the sailing's changes in the last 7 UTC days (today and the 6
   * before), newest first, each once (E0.12-T02-S03, D247).
   */
  readonly changeDays: readonly string[];
  /** Its changes on those days, newest first, one a day (E0.12-T04-S01, D269). */
  readonly changes: readonly SailingChange[];
  /** The day of the sailing's newest change, of any age, or `null` for none (D247). */
  readonly lastChangeDay: string | null;
}

/** The names of a change's fields, sorted: a change MUST have exactly these. */
const CHANGE_FIELDS = ["day", "kind", "words"].join();

/** `value` as a list of text, or `undefined` when it is not one. */
function textsOf(value: unknown): readonly string[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  const texts = value as readonly unknown[];
  return texts.every((text) => typeof text === "string") ? texts : undefined;
}

/** A change from `value`, exactly `{day, kind, words}`, or `undefined` when it is not one. */
export function changeOf(value: unknown): SailingChange | undefined {
  if (!isRecord(value) || Object.keys(value).toSorted().join() !== CHANGE_FIELDS) {
    return undefined;
  }
  const { day, kind, words } = value;
  const read = dayOrNull(day);
  const known = CHANGE_KINDS.find((each) => each === kind);
  const lines = textsOf(words);
  if (typeof read !== "string" || known === undefined || lines === undefined) {
    return undefined;
  }
  return { day: read, kind: known, words: lines };
}

/**
 * A sailing's changes from `value`, or `undefined` when it is not a list of changes **whose days
 * are exactly `changeDays`, in order**.
 */
export function changesOf(
  value: unknown,
  changeDays: readonly string[],
): readonly SailingChange[] | undefined {
  if (!Array.isArray(value) || value.length !== changeDays.length) {
    return undefined;
  }
  const changes: SailingChange[] = [];
  for (const [index, item] of (value as readonly unknown[]).entries()) {
    const change = changeOf(item);
    if (change === undefined || change.day !== changeDays[index]) {
      return undefined;
    }
    changes.push(change);
  }
  return changes;
}

/**
 * A listed sailing's `changeDays`, `changes` and `lastChangeDay` from those fields' values, or
 * `undefined` when any of them is missing or of another shape.
 */
export function sailingDaysOf(
  changeDays: unknown,
  changes: unknown,
  lastChangeDay: unknown,
): SailingDays | undefined {
  const days = changeDaysOf(changeDays);
  const told = days === undefined ? undefined : changesOf(changes, days);
  const last = dayOrNull(lastChangeDay);
  if (days === undefined || told === undefined || last === undefined) {
    return undefined;
  }
  return { changeDays: days, changes: told, lastChangeDay: last };
}
