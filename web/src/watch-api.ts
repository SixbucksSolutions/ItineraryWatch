// The API's watch routes and `GET /sailings?watch={id}`, for the watch pages (E0.8-T03-S01, D2,
// D113, D120). RFC 2119 keywords; the capitals are load-bearing.
//
// - **Each answer's shape MUST be checked before a page reads it**, as `api.ts`' `userOf` and
//   `watchesOf` do: an answer of another shape is the client's "unexpected" failure, in words.
// - **A search's line MUST be one this module names** (`LINES`): a watch holding a line it does
//   not know is refused whole, so that the change page can never send back a list without it.
// - **Only what a page shows is kept from an answer**: a watch's id, title and searches, and each
//   search's latest check and listed sailings, never a sailing's latest version's number.
// - **A listed sailing's `id` MUST be a UUIDv4 or `null`** (D140, D143 6): a sailing with none is
//   shown with no link, and an answer holding any other id is refused whole.
// - **Every answer of `GET /watches` and `GET /sailings?watch=` MUST hold the checks' two facts**
//   (E0.12-T02-S03, D247), `lastCheckDay` (a `YYYY-MM-DD` day or `null`) and `checksStopped` (a
//   boolean), and **an answer without either, or with one of another shape, is refused whole**, as
//   the client's "unexpected" failure. **So MUST an answer of `GET /sailings?watch=` whose search
//   lacks `lastReadDay` (a day or `null`), or whose sailing lacks `changeDays` (a list of days,
//   each once, newest first) or `lastChangeDay` (a day or `null`)**. No page shows them yet.
import type { Result } from "./api.ts";
import { type ChecksFacts, changeDaysOf, checksFactsOf, DATE, dayOrNull } from "./checks-facts.ts";
import { isUuidV4 } from "./uuid.ts";

/** A cruise line, as the API's `cruiseLine` names it (the `watch` crate's JSON). */
export type CruiseLine = "celebrity" | "norwegian";

/** Each supported line, in the order a form offers them, with its name as a person reads it. */
export const LINES: readonly { readonly cruiseLine: CruiseLine; readonly name: string }[] = [
  { cruiseLine: "celebrity", name: "Celebrity Cruises" },
  { cruiseLine: "norwegian", name: "Norwegian Cruise Line" },
];

/** One of a watch's searches: its line and its search URL (D2). */
export interface Search {
  readonly cruiseLine: CruiseLine;
  readonly url: string;
}

/** A watch as `GET`, `POST` and `PATCH /watches/{id}` answer it. */
export interface Watch {
  readonly id: string;
  readonly title: string;
  readonly searches: readonly Search[];
}

/** What `POST /watches` and `PATCH /watches/{id}` are sent: a title and the whole list. */
export interface WatchInput {
  readonly title: string;
  readonly searches: readonly Search[];
}

/** A search's latest check: read, with its count of sailings, or failed, with its D9 reason. */
export type LatestCheck =
  | {
      readonly day: string;
      readonly readAt: string;
      readonly outcome: "read";
      readonly sailings: number;
    }
  | {
      readonly day: string;
      readonly readAt: string;
      readonly outcome: "failed";
      readonly reason: string;
    };

/** A sailing a search has a listing of, and the days it was first and last listed. */
export interface ListedSailing {
  /** The sailing's id, a UUIDv4 (D140), or `null` for a sailing that has none. */
  readonly id: string | null;
  readonly line: CruiseLine;
  readonly ship: string;
  readonly date: string;
  readonly listed: boolean;
  readonly firstListed: string | null;
  readonly lastListed: string | null;
  /**
   * The UTC days, `YYYY-MM-DD`, of the sailing's changes in the last 7 UTC days (today and the 6
   * before), newest first, each once (E0.12-T02-S03, D247).
   */
  readonly changeDays: readonly string[];
  /** The day of the sailing's newest change, of any age, or `null` for none (D247). */
  readonly lastChangeDay: string | null;
}

/** One of a watch's searches, as `GET /sailings?watch={id}` answers it. */
export interface SearchSailings {
  readonly cruiseLine: CruiseLine;
  readonly url: string;
  /** Its latest check, or `null` before its first. */
  readonly latestCheck: LatestCheck | null;
  /** The day of its latest check that read, or `null` for none (E0.12-T02-S03, D247). */
  readonly lastReadDay: string | null;
  readonly sailings: readonly ListedSailing[];
}

/** `GET /sailings?watch={id}`'s answer: each search's sailings, and the checks' two facts. */
export interface WatchSailings extends ChecksFacts {
  readonly searches: readonly SearchSailings[];
}

/** The watch routes the client calls. */
export interface WatchApi {
  /** `GET /watches/{id}`: one of the caller's watches. */
  readonly watch: (id: string) => Promise<Result<Watch>>;
  /** `POST /watches`: makes a watch, and answers it with its new id. */
  readonly createWatch: (input: WatchInput) => Promise<Result<Watch>>;
  /** `PATCH /watches/{id}`: sets the title and replaces the searches whole. */
  readonly changeWatch: (id: string, input: WatchInput) => Promise<Result<Watch>>;
  /** `DELETE /watches/{id}`: removes the watch; its searches' history is kept. */
  readonly removeWatch: (id: string) => Promise<Result<true>>;
  /** `GET /sailings?watch={id}`: each search's latest check and the sailings it has listed. */
  readonly watchSailings: (id: string) => Promise<Result<WatchSailings>>;
}

/** The client's one way to send a call and read its answer with `read` (`api.ts`). */
export type Call = <T>(
  method: string,
  path: string,
  body: unknown,
  read: (value: unknown) => T | undefined,
) => Promise<Result<T>>;

const INSTANT = /^\d{4}-\d{2}-\d{2}T[^\s]+$/u;

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `value`'s fields, or none when it is not a JSON object. */
function fieldsOf(value: unknown): Readonly<Record<string, unknown>> {
  return isRecord(value) ? value : {};
}

/** Each of `value`'s items read by `read`, or `undefined` when it is not a list or one is not. */
function listOf<T>(value: unknown, read: (item: unknown) => T | undefined): T[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  const found: T[] = [];
  for (const item of value as readonly unknown[]) {
    const one = read(item);
    if (one === undefined) {
      return undefined;
    }
    found.push(one);
  }
  return found;
}

/** The line `value` names, or `undefined` when it is not one this module knows. */
export function lineOf(value: unknown): CruiseLine | undefined {
  return LINES.find(({ cruiseLine }) => cruiseLine === value)?.cruiseLine;
}

/** The name a person reads for `line`, such as "Celebrity Cruises". */
export function lineName(line: CruiseLine): string {
  return LINES.find(({ cruiseLine }) => cruiseLine === line)?.name ?? line;
}

/**
 * A search from `value`, or `undefined` when it is not one. **Its URL MUST be `https://`**: the
 * watch's page puts it in a link's `href`, which Svelte does not sanitise. The API already refuses
 * any other (`Search::new`), so this is defence in depth.
 */
export function searchOf(value: unknown): Search | undefined {
  const { cruiseLine, url } = fieldsOf(value);
  const line = lineOf(cruiseLine);
  return line === undefined || typeof url !== "string" || !url.startsWith("https://")
    ? undefined
    : { cruiseLine: line, url };
}

/** A watch from `value`, an answer's JSON, or `undefined` when it is not one. */
export function watchOf(value: unknown): Watch | undefined {
  const { id, title, searches } = fieldsOf(value);
  const read = listOf(searches, searchOf);
  if (typeof id !== "string" || id === "" || typeof title !== "string" || read === undefined) {
    return undefined;
  }
  return { id, title, searches: read };
}

/** A latest check from `value`, `null` before the first, or `undefined` when it is neither. */
export function checkOf(value: unknown): LatestCheck | null | undefined {
  if (value === null) {
    return null;
  }
  const { day, readAt, outcome, sailings, reason } = fieldsOf(value);
  if (typeof day !== "string" || !DATE.test(day)) {
    return undefined;
  }
  if (typeof readAt !== "string" || !INSTANT.test(readAt) || Number.isNaN(Date.parse(readAt))) {
    return undefined;
  }
  if (outcome === "read" && typeof sailings === "number" && Number.isSafeInteger(sailings)) {
    return sailings < 0 ? undefined : { day, readAt, outcome, sailings };
  }
  if (outcome === "failed" && typeof reason === "string") {
    return { day, readAt, outcome, reason };
  }
  return undefined;
}

/** A listed sailing from `value`, or `undefined` when it is not one. */
export function listedSailingOf(value: unknown): ListedSailing | undefined {
  const {
    id,
    line: lineText,
    ship,
    date,
    listed,
    firstListed: first,
    lastListed: last,
    changeDays: changed,
    lastChangeDay: lastChange,
  } = fieldsOf(value);
  const line = lineOf(lineText);
  const firstListed = dayOrNull(first);
  const lastListed = dayOrNull(last);
  const changeDays = changeDaysOf(changed);
  const lastChangeDay = dayOrNull(lastChange);
  if (
    (id !== null && !isUuidV4(id)) ||
    line === undefined ||
    typeof ship !== "string" ||
    ship === "" ||
    typeof date !== "string" ||
    !DATE.test(date) ||
    typeof listed !== "boolean" ||
    firstListed === undefined ||
    lastListed === undefined ||
    changeDays === undefined ||
    lastChangeDay === undefined
  ) {
    return undefined;
  }
  return { id, line, ship, date, listed, firstListed, lastListed, changeDays, lastChangeDay };
}

/** One search's sailings from `value`, or `undefined` when it is not that. */
function searchSailingsOf(value: unknown): SearchSailings | undefined {
  const fields = fieldsOf(value);
  const search = searchOf(fields);
  const { latestCheck: check, lastReadDay: read, sailings: listings } = fields;
  const latestCheck = checkOf(check);
  const lastReadDay = dayOrNull(read);
  const sailings = listOf(listings, listedSailingOf);
  if (
    search === undefined ||
    latestCheck === undefined ||
    lastReadDay === undefined ||
    sailings === undefined
  ) {
    return undefined;
  }
  return { ...search, latestCheck, lastReadDay, sailings };
}

/**
 * The searches and the checks' two facts from `value`, `GET /sailings?watch=`'s JSON, or
 * `undefined` when it is not that, **an answer without the facts included**.
 */
export function watchSailingsOf(value: unknown): WatchSailings | undefined {
  const { searches } = fieldsOf(value);
  const read = listOf(searches, searchSailingsOf);
  const facts = checksFactsOf(value);
  return read === undefined || facts === undefined ? undefined : { searches: read, ...facts };
}

/** The API's path of the watch `id`, its id one encoded path segment. */
function watchPath(id: string): string {
  return `/watches/${encodeURIComponent(id)}`;
}

/** Any answer to a removal, which has no body: a 2xx is enough. */
function removed(): true {
  return true;
}

/** The watch routes, each sent and read through `call`. */
export function watchCalls(call: Call): WatchApi {
  return {
    watch: (id) => call("GET", watchPath(id), undefined, watchOf),
    createWatch: (input) => call("POST", "/watches", input, watchOf),
    changeWatch: (id, input) => call("PATCH", watchPath(id), input, watchOf),
    removeWatch: (id) => call("DELETE", watchPath(id), undefined, removed),
    watchSailings: (id) =>
      call("GET", `/sailings?watch=${encodeURIComponent(id)}`, undefined, watchSailingsOf),
  };
}
