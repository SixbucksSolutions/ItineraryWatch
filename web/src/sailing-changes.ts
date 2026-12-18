// What differs between two versions of a sailing, day by day, as "Was" and "Now" (E0.12-T03-S03,
// the mock's `differences`, D209, D210). RFC 2119 keywords; the capitals are load-bearing.
//
// - **The pairs compare the two records `GET /sailings/{id}` already returns** (the mock's notes,
//   "For the build"): the API's own words for a change (`changes`) are not what the page shows.
// - **A stop is matched by its name**, a scenic cruising's with "(scenic cruising)" after it, so a
//   port that took another's place is "A different port", and the same port at other hours is "A
//   different time". **A change of the itinerary's name or code is said first, with no date; the
//   rest follow in date order** (the rulings' "Also": "The text of changes ... is in date order").
// - **A time is a labelled chunk** (the rulings, agreed 2): "Arrives" and "Departs" for a port,
//   "Starts" and "Ends" for a scenic cruising, each the line's local time with no zone (D57, D67).
//   A time the record does not hold is left out, never guessed.
import type { SailingRecord, Stop } from "./sailing-history.ts";
import { localTime } from "./time.ts";

/** A labelled time: its verb, its time as `h:mmam`, and whether it is the leaving one. */
export interface Chunk {
  readonly verb: string;
  readonly time: string;
  /** Whether it is "Departs" or "Ends", which stands in the second column. */
  readonly out: boolean;
}

/** A place as a change shows it: its name, and its times, or `null` for a day at sea. */
export interface Place {
  readonly name: string;
  readonly times: readonly Chunk[] | null;
}

/** One change between two versions: what it is, its day, and what was and is now. */
export interface Change {
  readonly head: string;
  /** The itinerary's day it is on, `YYYY-MM-DD`, or `null` for the itinerary's name. */
  readonly date: string | null;
  readonly was: readonly Place[];
  readonly now: readonly Place[];
}

/** A stop's name as the page says it: "At sea", or its name, "(scenic cruising)" after one. */
export function nameOf(stop: Stop): string {
  if (stop.kind === "at_sea") {
    return "At sea";
  }
  return stop.kind === "scenic_cruising" ? `${stop.name} (scenic cruising)` : stop.name;
}

/** A stop's times as labelled chunks, in the day's order; none for a day at sea. */
export function timesOf(stop: Stop): readonly Chunk[] {
  if (stop.kind === "at_sea") {
    return [];
  }
  const pairs =
    stop.kind === "port"
      ? ([
          ["Arrives", stop.arrival, false],
          ["Departs", stop.departure, true],
        ] as const)
      : ([
          ["Starts", stop.start, false],
          ["Ends", stop.end, true],
        ] as const);
  const chunks: Chunk[] = [];
  for (const [verb, value, out] of pairs) {
    const time = value === null ? undefined : localTime(value);
    if (time !== undefined) {
      chunks.push({ verb, time, out });
    }
  }
  return chunks;
}

/** A stop as a change shows it whole. */
function placeOf(stop: Stop): Place {
  return { name: nameOf(stop), times: stop.kind === "at_sea" ? null : timesOf(stop) };
}

function sameChunk(a: Chunk, b: Chunk): boolean {
  return a.verb === b.verb && a.time === b.time;
}

function sameTimes(a: readonly Chunk[], b: readonly Chunk[]): boolean {
  return a.length === b.length && a.every((chunk, index) => sameChunk(chunk, b[index] ?? chunk));
}

/** What a day's stops that were taken out and put in are called, by the mock's words. */
function headOf(
  old: readonly Stop[],
  now: readonly Stop[],
  gone: readonly Stop[],
  added: readonly Stop[],
): string {
  if (old.length === 0) {
    return "A day added";
  }
  if (now.length === 0) {
    return "A day taken out";
  }
  if (gone.length === 0) {
    return "A stop added";
  }
  if (added.length === 0) {
    return "A stop taken out";
  }
  if (added.every((stop) => stop.kind === "at_sea")) {
    return "A day at sea instead of a port";
  }
  return gone.every((stop) => stop.kind === "at_sea")
    ? "A port instead of a day at sea"
    : "A different port";
}

/** The stops of `record`'s day `date`, or none when it has no such day. */
function stopsOn(record: SailingRecord, date: string): readonly Stop[] {
  return record.days.find((day) => day.date === date)?.stops ?? [];
}

/** Whether `list` holds a stop of `stop`'s name. */
function named(list: readonly Stop[], stop: Stop): boolean {
  return list.some((other) => nameOf(other) === nameOf(stop));
}

/** The changes of one day, from its stops before and after. */
function dayChanges(date: string, old: readonly Stop[], now: readonly Stop[]): Change[] {
  const found: Change[] = [];
  const gone = old.filter((stop) => !named(now, stop));
  const added = now.filter((stop) => !named(old, stop));
  if (gone.length > 0 || added.length > 0) {
    found.push({
      head: headOf(old, now, gone, added),
      date,
      was: gone.map((stop) => placeOf(stop)),
      now: added.map((stop) => placeOf(stop)),
    });
  }
  for (const stop of now) {
    const twin = old.find((other) => nameOf(other) === nameOf(stop));
    if (twin === undefined) {
      continue;
    }
    const before = timesOf(twin);
    const after = timesOf(stop);
    if (sameTimes(before, after)) {
      continue;
    }
    // Only the times that moved are shown, each side without the ones the other side holds too;
    // a side whose times did not move, such as a port that lost one of its two, shows the times it
    // has (D265), and "No times given" only when it has none.
    const moved = (list: readonly Chunk[], other: readonly Chunk[]): Place => {
      const changed = list.filter((chunk) => !other.some((that) => sameChunk(that, chunk)));
      return { name: nameOf(stop), times: changed.length > 0 ? changed : list };
    };
    found.push({
      head: after.length > 0 ? "A different time" : "Times taken out",
      date,
      was: [moved(before, after)],
      now: [moved(after, before)],
    });
  }
  return found;
}

/** The itinerary's name and code as one phrase, as a change of them is said; no code, no brackets. */
function itineraryName({ itinerary }: SailingRecord): string {
  const code = itinerary.code.trim();
  return code === "" ? itinerary.title : `${itinerary.title} (${code})`;
}

/** What differs from `before` to `after`, the itinerary's name first, then day by day. */
export function differences(before: SailingRecord, after: SailingRecord): readonly Change[] {
  const found: Change[] = [];
  if (itineraryName(before) !== itineraryName(after)) {
    found.push({
      head: "A different itinerary name",
      date: null,
      was: [{ name: itineraryName(before), times: null }],
      now: [{ name: itineraryName(after), times: null }],
    });
  }
  const dates = [...new Set([...before.days, ...after.days].map((day) => day.date))].toSorted();
  for (const date of dates) {
    found.push(...dayChanges(date, stopsOn(before, date), stopsOn(after, date)));
  }
  return found;
}

const WEEKDAYS = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

/** The weekday of `date`, a `YYYY-MM-DD` day, such as "Friday". */
export function weekdayOf(date: string): string {
  return WEEKDAYS[new Date(`${date}T00:00:00Z`).getUTCDay()] ?? "";
}

/** The `YYYY-MM-DD` day `days` days after `date`, or before it when `days` is negative. */
export function plusDays(date: string, days: number): string {
  return new Date(Date.parse(`${date}T00:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10);
}

/**
 * Whether the day `on` is news on `today`, both `YYYY-MM-DD` UTC days: "in the last 7 days" is
 * today and the six UTC days before it (the brief, D247). A day after today, which a browser whose
 * clock is behind could see, is news too, as in the mock.
 */
export function isNews(on: string, today: string): boolean {
  return on >= plusDays(today, -6);
}
