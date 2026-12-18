// The rows of the home page at `/` (E0.12-T03-S01): each watch's news of the last 7 days and its
// one answer, which `home.ts` draws. RFC 2119 keywords; the capitals are load-bearing; the rules
// are `home.ts`'.
import type { Result } from "./api.ts";
import {
  type LatestCheck,
  lineName,
  type SearchSailings,
  type WatchSailings,
} from "./watch-api.ts";

/** A part of a sentence: its words, or a day, `YYYY-MM-DD`, which is drawn whole (D67). */
export type Part = string | { readonly day: string };

/** A sentence a person reads, in parts. */
export type Sentence = readonly Part[];

/** A watch's news of the last 7 days: how many changes, and the newest one's day. */
export interface News {
  readonly count: number;
  readonly newest: string;
}

/** One of home's rows: the watch's title and its link, and its one answer. */
export interface HomeRow {
  readonly title: string;
  readonly href: string;
  /** Its news, drawn as a mark with its count, then its newest day; `null` for none. */
  readonly news: News | null;
  /** What else is known of it, one sentence a line; each that tells of a failed check is marked. */
  readonly lines: readonly Line[];
}

/** A line of a row's answer, and whether it says that a check failed. */
export interface Line {
  readonly words: Sentence;
  readonly failed: boolean;
}

/** The path of the watch `id`'s page, its id one encoded path segment. */
export function watchHref(id: string): string {
  return `/watches/${encodeURIComponent(id)}`;
}

/** `n` of a thing, with a space that does not break between them: "1 change", "4 changes". */
export function countOf(n: number, one: string, many = `${one}s`): string {
  return `${String(n)}\u00A0${n === 1 ? one : many}`;
}

/** The words of a watch's mark of news: "4 changes in the last 7 days". */
export function newsWords(news: News): string {
  return `${countOf(news.count, "change")} in the last 7\u00A0days`;
}

/**
 * A watch's news of the last 7 days from its searches: each day a sailing changed is one change
 * (the mock's notes: "where a sailing changed twice in those days, home needs both days"), and the
 * newest is the latest of those days; `null` when there is none.
 */
export function newsOf(searches: readonly SearchSailings[]): News | null {
  const days = searches.flatMap(({ sailings }) => sailings.flatMap(({ changeDays }) => changeDays));
  const newest = days.toSorted().at(-1);
  return newest === undefined ? null : { count: days.length, newest };
}

/** A search whose latest check read it, and that check. */
interface ReadSearch {
  readonly search: SearchSailings;
  readonly check: Extract<LatestCheck, { readonly outcome: "read" }>;
}

/**
 * The sentence for a search that could not be read on its latest check's day. It promises another
 * try tomorrow only while checks run: once they have stopped, nothing will try (D262).
 */
function notChecked(search: SearchSailings, day: string, stopped: boolean): Line {
  const name = lineName(search.cruiseLine);
  const end = stopped ? "." : ". It will try again tomorrow.";
  const words: Sentence =
    search.lastReadDay === null
      ? [`ItineraryWatch could not check ${name} on `, { day }, end]
      : [
          `ItineraryWatch could not check ${name} on `,
          { day },
          ", and last checked it on ",
          { day: search.lastReadDay },
          end,
        ];
  return { words, failed: true };
}

/** Whether any of `search`'s sailings changed on `day`. */
function changedOn(search: SearchSailings, day: string): boolean {
  return search.sailings.some(({ changeDays }) => changeDays.includes(day));
}

/**
 * What is known of a watch beside its news (the mock's `answers`): a search that could not be read
 * says so, with the last day it was read, and its other searches say when they were read; a watch
 * whose searches are not checked yet says so; one whose checks found no sailing says so; and
 * otherwise "Nothing changed", with its day, or, while checks have stopped, the day it was last
 * checked. **"Nothing changed" is never said of a watch with news, or with a failed check.**
 */
export function answerOf(
  searches: readonly SearchSailings[],
  news: News | null,
  stopped: boolean,
): readonly Line[] {
  const failed = searches.flatMap((search) =>
    search.latestCheck?.outcome === "failed"
      ? [notChecked(search, search.latestCheck.day, stopped)]
      : [],
  );
  const read = searches.flatMap((search): readonly ReadSearch[] =>
    search.latestCheck?.outcome === "read" ? [{ search, check: search.latestCheck }] : [],
  );
  if (failed.length > 0) {
    return [
      ...failed,
      ...read.map(({ search, check }): Line => {
        const name = lineName(search.cruiseLine);
        const how = changedOn(search, check.day) ? "." : ", with no changes.";
        return { words: [`${name} was checked on `, { day: check.day }, how], failed: false };
      }),
    ];
  }
  if (news !== null) {
    return [];
  }
  const day = read
    .map(({ check }) => check.day)
    .toSorted()
    .at(-1);
  if (day === undefined) {
    return [{ words: ["Not checked yet."], failed: false }];
  }
  if (read.every(({ check }) => check.sailings === 0)) {
    return [{ words: ["No sailings found on ", { day }, "."], failed: false }];
  }
  const words: Sentence = stopped
    ? ["Last checked on ", { day }, "."]
    : ["Nothing changed on ", { day }, "."];
  return [{ words, failed: false }];
}

/** A row for the watch `id`, `title`, from its sailings' read, or that read's failure. */
export function rowOf(
  id: string,
  title: string,
  sailings: Result<WatchSailings>,
  stopped: boolean,
): HomeRow {
  const href = watchHref(id);
  if (!sailings.ok) {
    return { title, href, news: null, lines: [{ words: [sailings.error], failed: true }] };
  }
  const { searches } = sailings.value;
  const news = newsOf(searches);
  return { title, href, news, lines: answerOf(searches, news, stopped) };
}
