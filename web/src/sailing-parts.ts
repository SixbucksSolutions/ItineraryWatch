// The pieces a sailing's page is drawn from (E0.12-T03-S03): a sentence's words and dates, a day
// of an itinerary, and a change as "Was" and "Now". RFC 2119 keywords; the capitals are
// load-bearing. **A date, and a date with its time, MUST be kept whole on their line** (the
// rulings' "Also"), so each is a piece of its own, which the component puts in a `<time>`.
import { type Change, type Chunk, type Place, timesOf, weekdayOf } from "./sailing-changes.ts";
import type { SailingDay } from "./sailing-history.ts";
import { instant, type Zones } from "./time.ts";

/**
 * A piece of a sentence: words, a date (`<time>`), a weekday and its date, or an instant's date and
 * time. A date, and a date with its time, are kept whole on their line (`app.css`).
 */
export type Part =
  | { readonly kind: "text"; readonly text: string }
  | { readonly kind: "date"; readonly date: string }
  | { readonly kind: "day"; readonly weekday: string; readonly date: string }
  | { readonly kind: "instant"; readonly date: string; readonly time: string };

/** A sentence as its pieces. */
export type Words = readonly Part[];

/** A stop of a day, as "Day by day" shows it. */
export type StopView =
  | { readonly kind: "sea" }
  | {
      readonly kind: "port" | "scenic";
      readonly name: string;
      /** Its times; none is "No times given". */
      readonly times: readonly Chunk[];
      /** The stop's class: `stop`, and `ring` for a scenic cruising. */
      readonly className: string;
    };

/** A day of an itinerary, as "Day by day" shows it. */
export interface DayView {
  /** Its number, from 1. */
  readonly number: number;
  readonly weekday: string;
  readonly date: string;
  /** The day's class: its kind, and whether it changed and is news. */
  readonly className: string;
  /** Its tag, "Changed", yellow if news, outlined if not; `null` when it did not change. */
  readonly tag: { readonly className: string; readonly text: string } | null;
  readonly stops: readonly StopView[];
  /** How its changed stops were before. */
  readonly before: readonly Place[];
}

/** A change, as "What changed" shows it: its heading, its day, and "Was" and "Now". */
export interface ChangeView {
  readonly head: string;
  /** The weekday and date it is on, or `null` for a change of the itinerary's name. */
  readonly on: { readonly weekday: string; readonly date: string } | null;
  readonly was: readonly Place[];
  readonly now: readonly Place[];
}

/** Words, as a piece of a sentence. */
export const text = (words: string): Part => ({ kind: "text", text: words });

/** A date, as a piece of a sentence. */
export const date = (day: string): Part => ({ kind: "date", date: day });

/** The UTC day of `iso`, an RFC 3339 instant in UTC. */
export function dayOf(iso: string): string {
  return iso.slice(0, "YYYY-MM-DD".length);
}

/** `iso` in the zones, as a date and a time; were it not one, its UTC day alone. */
export function when(iso: string, zones: Zones): Part {
  const shown = instant(iso, zones);
  if (shown === undefined) {
    return date(dayOf(iso));
  }
  const space = shown.indexOf(" ");
  return { kind: "instant", date: shown.slice(0, space), time: shown.slice(space + 1) };
}

/** `count` and its noun, one or many, joined by a space that does not break. */
export function counted(count: number, one: string): string {
  return `${String(count)}\u00A0${count === 1 ? one : `${one}s`}`;
}

/** The days a change marks in an itinerary, from its changes, each with how it was before. */
export function dayViews(
  days: readonly SailingDay[],
  changes: readonly Change[],
  news: boolean,
): readonly DayView[] {
  return days.map((day, index) => {
    const mine = changes.filter((change) => change.date === day.date);
    const first = day.stops[0]?.kind ?? "port";
    const kind = { port: "port", at_sea: "at-sea", scenic_cruising: "scenic" }[first];
    const changed = mine.length > 0;
    return {
      number: index + 1,
      weekday: weekdayOf(day.date),
      date: day.date,
      className: [
        "day",
        kind,
        ...(changed ? ["changed"] : []),
        ...(changed && news ? ["news"] : []),
      ].join(" "),
      tag: changed ? { className: news ? "tag" : "tag old", text: "Changed" } : null,
      stops: day.stops.map((stop): StopView => {
        if (stop.kind === "at_sea") {
          return { kind: "sea" };
        }
        const scenic = stop.kind === "scenic_cruising";
        return {
          kind: scenic ? "scenic" : "port",
          name: stop.name,
          times: timesOf(stop),
          className: scenic ? "stop ring" : "stop",
        };
      }),
      before: mine.flatMap((change) => change.was),
    };
  });
}

/** A change as "What changed" shows it. */
export function changeView(change: Change): ChangeView {
  return {
    head: change.head,
    on: change.date === null ? null : { weekday: weekdayOf(change.date), date: change.date },
    was: change.was,
    now: change.now,
  };
}
