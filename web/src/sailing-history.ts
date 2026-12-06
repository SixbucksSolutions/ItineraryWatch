// A sailing's history (E0.8-T03-S02): `GET /sailings/{line}/{ship}/{date}?user={id}`'s answer,
// read for `api.ts`' client. RFC 2119 keywords; the capitals are load-bearing.
//
// - **Its shape is `crates/README.md`'s (`api-lambda`)**: each record the `sailing` crate's JSON
//   (D57, D59), its days `YYYY-MM-DD`, its times `HH:MM` or `null`, a version's reads RFC 3339 in
//   UTC with `Z`, and a listing's spans UTC days (D76).
// - **The reader MUST check it whole**: an answer any part of which is not of this shape is
//   `WORDS.unexpected`, never shown in part.
// - **The ship MUST be encoded by D124's rule** (`sailingPath`), never `encodeURIComponent`; the
//   user's id, the one `POST /login` returned (D125), is one encoded query value.
import { sailingPath } from "./sailing-path.ts";

/** The API's path and query for `line`'s `ship` on `date`, for the caller's own user `user`. */
export function sailingHistoryPath(line: string, ship: string, date: string, user: string): string {
  return `${sailingPath(line, ship, date)}?user=${encodeURIComponent(user)}`;
}

/** A stop of a sailing's day (D59): a port, scenic cruising, or a day at sea. */
export type Stop =
  | {
      readonly kind: "port";
      readonly name: string;
      readonly arrival: string | null;
      readonly departure: string | null;
    }
  | {
      readonly kind: "scenic_cruising";
      readonly name: string;
      readonly start: string | null;
      readonly end: string | null;
    }
  | { readonly kind: "at_sea" };

/** A day of a sailing: its date and its stops, in the line's order. */
export interface SailingDay {
  readonly date: string;
  readonly stops: readonly Stop[];
}

/** A sailing's record, the `sailing` crate's JSON. */
export interface SailingRecord {
  readonly cruiseLine: string;
  readonly ship: string;
  readonly departure: string;
  readonly itinerary: { readonly code: string; readonly title: string };
  readonly days: readonly SailingDay[];
}

/** One version of a sailing: its record, when it was first and last read, and what changed. */
export interface SailingVersion {
  readonly number: number;
  readonly sailing: SailingRecord;
  readonly firstRead: string;
  readonly lastRead: string;
  readonly changes: readonly string[];
}

/** A span of UTC days a search listed a sailing, first to last. */
export interface Span {
  readonly first: string;
  readonly last: string;
}

/** One of the caller's searches' listings of a sailing. */
export interface SailingListing {
  readonly cruiseLine: string;
  readonly url: string;
  readonly listed: boolean;
  readonly spans: readonly Span[];
}

/** A sailing's history: its versions, oldest first, and the caller's listings of it. */
export interface SailingHistory {
  readonly line: string;
  readonly ship: string;
  readonly date: string;
  readonly versions: readonly SailingVersion[];
  readonly listings: readonly SailingListing[];
}

/** `value`'s fields, or none when it is not a JSON object. */
function fieldsOf(value: unknown): Readonly<Record<string, unknown>> {
  return isRecord(value) ? value : {};
}

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const DATE = /^\d{4}-\d{2}-\d{2}$/u;
const TIME_OF_DAY = /^(?:[01]\d|2[0-3]):[0-5]\d$/u;
const UTC_INSTANT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/u;

function isText(value: unknown): value is string {
  return typeof value === "string" && value !== "";
}

function isDate(value: unknown): value is string {
  return typeof value === "string" && DATE.test(value);
}

function isTimeOrNull(value: unknown): value is string | null {
  return value === null || (typeof value === "string" && TIME_OF_DAY.test(value));
}

function isInstant(value: unknown): value is string {
  return typeof value === "string" && UTC_INSTANT.test(value) && !Number.isNaN(Date.parse(value));
}

/** Each of `value`'s items read by `read`, or `undefined` when it is not a list or one is not. */
function listOf<T>(value: unknown, read: (item: unknown) => T | undefined): T[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  const found: T[] = [];
  for (const item of value as readonly unknown[]) {
    const entry = read(item);
    if (entry === undefined) {
      return undefined;
    }
    found.push(entry);
  }
  return found;
}

function stopOf(value: unknown): Stop | undefined {
  const fields = fieldsOf(value);
  const { kind, name } = fields;
  if (kind === "at_sea") {
    return { kind };
  }
  if (kind === "port") {
    const { arrival, departure } = fields;
    return isText(name) && isTimeOrNull(arrival) && isTimeOrNull(departure)
      ? { kind, name, arrival, departure }
      : undefined;
  }
  if (kind === "scenic_cruising") {
    const { start, end } = fields;
    return isText(name) && isTimeOrNull(start) && isTimeOrNull(end)
      ? { kind, name, start, end }
      : undefined;
  }
  return undefined;
}

function dayOf(value: unknown): SailingDay | undefined {
  const { date, stops } = fieldsOf(value);
  const read = listOf(stops, stopOf);
  return isDate(date) && read !== undefined && read.length > 0 ? { date, stops: read } : undefined;
}

function recordOf(value: unknown): SailingRecord | undefined {
  const { cruiseLine, ship, departure, itinerary, days } = fieldsOf(value);
  const { code, title } = fieldsOf(itinerary);
  const read = listOf(days, dayOf);
  if (!isText(cruiseLine) || !isText(ship) || !isDate(departure) || read === undefined) {
    return undefined;
  }
  return typeof code === "string" && typeof title === "string"
    ? { cruiseLine, ship, departure, itinerary: { code, title }, days: read }
    : undefined;
}

function versionOf(value: unknown): SailingVersion | undefined {
  const { number, sailing, firstRead, lastRead, changes } = fieldsOf(value);
  const record = recordOf(sailing);
  const words = listOf(changes, (item) => (typeof item === "string" ? item : undefined));
  if (typeof number !== "number" || !Number.isInteger(number) || number < 1) {
    return undefined;
  }
  return record !== undefined && isInstant(firstRead) && isInstant(lastRead) && words !== undefined
    ? { number, sailing: record, firstRead, lastRead, changes: words }
    : undefined;
}

function spanOf(value: unknown): Span | undefined {
  const { first, last } = fieldsOf(value);
  return isDate(first) && isDate(last) ? { first, last } : undefined;
}

/**
 * A listing from `value`, or `undefined` when it is not one. **Its URL MUST be `https://`**: the
 * page puts it in a link's `href`, which Svelte does not sanitise, as `watch-api.ts`' `searchOf`
 * holds for a watch's search.
 */
function listingOf(value: unknown): SailingListing | undefined {
  const { cruiseLine, url, listed, spans } = fieldsOf(value);
  const read = listOf(spans, spanOf);
  const https = isText(url) && url.startsWith("https://");
  return isText(cruiseLine) && https && typeof listed === "boolean" && read !== undefined
    ? { cruiseLine, url, listed, spans: read }
    : undefined;
}

/** A sailing's history from `value`, its route's JSON, or `undefined` when it is not that. */
export function sailingOf(value: unknown): SailingHistory | undefined {
  const { line, ship, date, versions, listings } = fieldsOf(value);
  const readVersions = listOf(versions, versionOf);
  const readListings = listOf(listings, listingOf);
  if (!isText(line) || !isText(ship) || !isDate(date)) {
    return undefined;
  }
  // The versions MUST be oldest first, each number greater than the one before: the page keys its
  // list on the number, and a repeat would fail to draw rather than show the words for an answer
  // of the wrong shape.
  const ascending = readVersions?.every(
    (version, index) => index === 0 || version.number > (readVersions[index - 1]?.number ?? 0),
  );
  return readVersions !== undefined &&
    readVersions.length > 0 &&
    ascending === true &&
    readListings !== undefined
    ? { line, ship, date, versions: readVersions, listings: readListings }
    : undefined;
}
