// A sailing that was read, as its page shows it (E0.12-T03-S03, the mock, D209, D210). RFC 2119
// keywords; the capitals are load-bearing.
// - **The page answers "what changed?" first** (the mock): its heading is the ship, then when it
//   departs and returns, then **whether it is listed now, in words** (the rulings, tie 5). Then
//   **the latest change as "Was" and "Now" pairs, from the two newest versions' records**
//   (`sailing-changes.ts`), with its date, **yellow for 7 days and plain after** (the rulings, "What
//   earns yellow" 2): "in the last 7 days" is today and the six UTC days before it. A sailing no
//   longer listed says so first, yellow for 7 days from the day it went.
// - **"Day by day" is open**, its changed days marked, with how they were before (the rulings,
//   agreed 1 to 3); **"Earlier changes" and "More about this sailing" are folded** (ruling 9).
import { type Change, differences, isNews, plusDays, weekdayOf } from "./sailing-changes.ts";
import type { SailingHistory, SailingListing, SailingVersion, Span } from "./sailing-history.ts";
import {
  type ChangeView,
  changeView,
  counted,
  date,
  dayOf,
  type DayView,
  dayViews,
  type Part,
  text,
  when,
  type Words,
} from "./sailing-parts.ts";
import type { Zones } from "./time.ts";
import { lineName as nameOfLine, lineOf } from "./watch-api.ts";

/** The part that comes first, under the page's head. */
export type TopView =
  | {
      readonly kind: "changed";
      /** The part's class: a yellow panel while the change is news, plain after. */
      readonly className: string;
      readonly date: string;
      readonly changes: readonly ChangeView[];
    }
  | { readonly kind: "same"; readonly from: string; readonly to: string };

/** A version before the newest, inside "Earlier changes". */
export interface EarlierView {
  readonly number: number;
  /** "Changed on", or "First seen on" for the first version. */
  readonly heading: string;
  readonly date: string;
  /** What changed from the version before it; empty for the first, which shows its title. */
  readonly changes: readonly ChangeView[];
  readonly title: string;
  /** The fold that holds the whole itinerary. */
  readonly fold: string;
  readonly read: Words;
  readonly days: readonly DayView[];
}

/** The versions before the newest: none, the one before the change, or several. */
export type EarlierFold =
  | { readonly kind: "none" }
  | {
      readonly kind: "one";
      readonly summary: string;
      readonly read: Words;
      readonly days: readonly DayView[];
    }
  | { readonly kind: "many"; readonly summary: string; readonly versions: readonly EarlierView[] };

/** One of the caller's searches that has listed the sailing, inside "More about this sailing". */
export interface SearchLinkView {
  readonly words: string;
  readonly url: string;
}

/** A sailing that was read, as its page shows it. */
export interface FoundView {
  readonly kind: "found";
  readonly ship: string;
  readonly departs: { readonly weekday: string; readonly date: string };
  /** The last day's weekday and date, or `null` for an itinerary with no days. */
  readonly returns: { readonly weekday: string; readonly date: string } | null;
  /** Whether it is listed now, in words. */
  readonly status: Words;
  /** The part that says it is no longer listed, or `null` while it is. */
  readonly gone: { readonly className: string; readonly words: Words } | null;
  readonly top: TopView | null;
  /** "Celebrity Cruises. 7 Night Western Mediterranean." */
  readonly itinerary: string;
  readonly days: readonly DayView[];
  readonly earlier: EarlierFold;
  /** "Listed …", the days its searches listed it. */
  readonly listed: Words;
  /** "Celebrity Cruises calls this itinerary …", or `null` when the API gives no code. */
  readonly code: string | null;
  readonly searches: readonly SearchLinkView[];
}

/** The short names of the lines this page knows, as "See this search on …'s site" says them. */
const SHORT: Readonly<Record<string, string>> = { celebrity: "Celebrity", norwegian: "Norwegian" };

/** The line's name for a person, or its own name for a line this page does not know. */
export function lineName(line: string): string {
  const known = lineOf(line);
  return known === undefined ? line : nameOfLine(known);
}

/** The later of two days, `YYYY-MM-DD`. */
function laterOf(one: string, other: string): string {
  if (one > other) {
    return one;
  }
  return other;
}

/** The spans of all the listings, in order, each overlapping or adjoining pair made one. */
export function mergedSpans(listings: readonly SailingListing[]): readonly Span[] {
  const sorted = listings
    .flatMap((listing) => listing.spans)
    .toSorted((a, b) => (a.first < b.first ? -1 : a.first > b.first ? 1 : 0));
  const merged: Span[] = [];
  for (const span of sorted) {
    const last = merged.at(-1);
    if (last !== undefined && span.first <= plusDays(last.last, 1)) {
      merged[merged.length - 1] = {
        first: last.first,
        last: laterOf(span.last, last.last),
      };
    } else {
      merged.push(span);
    }
  }
  return merged;
}

/** "Listed on 2027-11-09" or "Listed 2027-11-01 to 2027-11-05 and …", with its full stop. */
function listedWords(spans: readonly Span[]): Words {
  const parts: Part[] = [text("Listed ")];
  spans.forEach((span, index) => {
    if (index > 0) {
      parts.push(text(index === spans.length - 1 ? " and " : ", "));
    }
    if (span.first === span.last) {
      parts.push(text("on "), date(span.first));
    } else {
      parts.push(date(span.first), text(" to "), date(span.last));
    }
  });
  parts.push(text("."));
  return parts;
}

/** "Read from … to …." for a version, its instants in the zones. */
function readWords(version: SailingVersion, zones: Zones): Words {
  return [
    text("Read from "),
    when(version.firstRead, zones),
    text(" to "),
    when(version.lastRead, zones),
    text("."),
  ];
}

/** The versions before the newest, and what each changed, for "Earlier changes". */
function earlierFold(
  versions: readonly SailingVersion[],
  steps: readonly (readonly Change[])[],
  zones: Zones,
): EarlierFold {
  const past = versions.slice(0, -1);
  const [only] = past;
  if (only === undefined) {
    return { kind: "none" };
  }
  if (past.length === 1) {
    return {
      kind: "one",
      summary: "The itinerary before that change",
      read: readWords(only, zones),
      days: dayViews(only.sailing.days, [], false),
    };
  }
  return {
    kind: "many",
    summary: counted(past.length - 1, "earlier change"),
    versions: past
      .map((version, index): EarlierView => {
        const changes = steps[index] ?? [];
        return {
          number: version.number,
          heading: index === 0 ? "First seen on" : "Changed on",
          date: dayOf(version.firstRead),
          changes: index === 0 ? [] : changes.map((change) => changeView(change)),
          title: `${version.sailing.itinerary.title}.`,
          fold:
            index === 0
              ? "The whole itinerary as first seen"
              : "The whole itinerary after that change",
          read: readWords(version, zones),
          days: dayViews(version.sailing.days, changes, false),
        };
      })
      .toReversed(),
  };
}

/** The first part under the head: the latest change, or that the itinerary stayed the same. */
function topView(
  latest: readonly Change[],
  changedOn: string,
  today: string,
  stayed: { readonly listed: boolean; readonly from: string; readonly to: string },
): TopView | null {
  if (latest.length > 0) {
    return {
      kind: "changed",
      className: isNews(changedOn, today) ? "part panel news" : "part",
      date: changedOn,
      changes: latest.map((change) => changeView(change)),
    };
  }
  // "New on …" is not drawn (the brief's report, a question for the architect): this route cannot
  // tell a sailing newly listed from one a search's first check listed.
  return stayed.listed ? { kind: "same", from: stayed.from, to: stayed.to } : null;
}

/** What the listings say of the sailing: whether it is listed now, and its first and last days. */
interface Listing {
  readonly listed: boolean;
  readonly spans: readonly Span[];
  readonly first: string;
  readonly last: string;
}

/** Whether it is listed now, in words: no longer, as last checked before today, or now. */
function statusWords(listing: Listing, newest: SailingVersion, zones: Zones, today: string): Words {
  const seen = dayOf(newest.lastRead);
  if (!listing.listed) {
    return [text("No longer listed. Last listed "), date(listing.last), text(".")];
  }
  return seen < today
    ? [text("Listed when it was last checked, on "), date(seen), text(".")]
    : [text("Listed now. Last checked "), when(newest.lastRead, zones), text(".")];
}

/** The part that says it is no longer listed, yellow for 7 days from the day it went. */
function goneView(listing: Listing, line: string, today: string): FoundView["gone"] {
  if (listing.listed) {
    return null;
  }
  return {
    className: isNews(plusDays(listing.last, 1), today) ? "part panel news" : "part",
    words: [
      text(`${line} stopped listing this sailing in your search. It was last listed on `),
      date(listing.last),
      text("."),
    ],
  };
}

/** The page's state for `history`, its times in `zones`, on the UTC day `today`. */
export function historyView(history: SailingHistory, zones: Zones, today: string): FoundView {
  const { versions, listings } = history;
  const [oldest] = versions;
  const newest = versions.at(-1);
  if (oldest === undefined || newest === undefined) {
    throw new Error("The reader gives a history with at least one version.");
  }
  const steps = versions.map((version, index) => {
    const before = versions[index - 1];
    return before === undefined ? [] : differences(before.sailing, version.sailing);
  });
  const latest = steps.at(-1) ?? [];
  const spans = mergedSpans(listings);
  const listing: Listing = {
    listed: listings.some((one) => one.listed),
    spans,
    first: spans[0]?.first ?? dayOf(oldest.firstRead),
    last: spans.at(-1)?.last ?? dayOf(newest.lastRead),
  };
  const line = lineName(history.line);
  const lastDay = newest.sailing.days.at(-1)?.date;
  const changedOn = dayOf(newest.firstRead);
  const { code, title } = newest.sailing.itinerary;
  const stayed = { listed: listing.listed, from: listing.first, to: dayOf(newest.lastRead) };
  return {
    kind: "found",
    ship: history.ship,
    departs: { weekday: weekdayOf(history.date), date: history.date },
    returns: lastDay === undefined ? null : { weekday: weekdayOf(lastDay), date: lastDay },
    status: statusWords(listing, newest, zones, today),
    gone: goneView(listing, line, today),
    top: topView(latest, changedOn, today, stayed),
    itinerary: `${line}. ${title}.`,
    days: dayViews(newest.sailing.days, latest, latest.length > 0 && isNews(changedOn, today)),
    earlier: earlierFold(versions, steps, zones),
    listed: listedWords(spans),
    code: code.trim() === "" ? null : `${line} calls this itinerary ${code}.`,
    searches: listings.map((one) => ({
      words: `See this search on ${SHORT[one.cruiseLine] ?? lineName(one.cruiseLine)}'s site`,
      url: one.url,
    })),
  };
}
