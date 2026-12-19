// What changed on a watch in the last 7 days, and each sailing's row in its lists (E0.12-T03-S02,
// E0.12-T04-S01, D247, D266, D269, the mock's rulings 7 and 8 and its "What earns yellow"). RFC
// 2119 keywords; the capitals are load-bearing.
//
// - **"In the last 7 days" is the API's own window**, each listed sailing's `changes`: today and
//   the six UTC days before it (D247), so that the page and the API never disagree on it. **The
//   news MUST be drawn from `changes` alone**, never from `changeDays` (D269).
// - **Each change is told apart by its word and its icon**: New, Changed or No longer listed (the
//   mock's tie 2), **from the kind the API gives each change** (`changes`, D269), its `removed`
//   being "No longer listed". No history is read for it.
// - **A changed sailing's lines are the API's own words**, `summary::differences`' (D97), and **a
//   new one's is its itinerary's title**, with a period added unless it ends in one, `!` or `?`. A
//   sailing no longer listed has none.
// - **Every sailing's link MUST be by its id** (D140), and **one whose id is `null` MUST be shown
//   with no link** (D143 6), with its kind and its words all the same.
// - **The rows of one day are in the order of their sailings' dates**, then their ships', and the
//   days newest first (the mock's rulings).
import { sailingPath } from "./sailing-history.ts";
import type { ListedSailing, SearchSailings } from "./watch-api.ts";
import type { SailingChange } from "./watch-changes.ts";
import { date, type Words, weekday, words } from "./watch-words.ts";

/** What happened to a sailing on a day: it appeared, its itinerary changed, or it went. */
export type NewsKind = "new" | "changed" | "gone";

/** The word each kind of news is told by, beside its icon of the same name. */
export const KIND_WORDS: Readonly<Record<NewsKind, string>> = {
  new: "New",
  changed: "Changed",
  gone: "No longer listed",
};

/** A tag of news: yellow, its kind's icon and its words. */
export interface NewsTag {
  readonly kind: NewsKind;
  readonly words: Words;
}

/** A sailing's row: the whole row is the link, when it has one (the mock's agreed 8). */
export interface RowView {
  /** The row's key in its list, and the start of its elements' ids. */
  readonly id: string;
  /** Its history page's path, or `null` for a sailing with no id, which has no link. */
  readonly href: string | null;
  /** The ship's name, the row's accessible name. */
  readonly name: string;
  /** "Departs" and the date. */
  readonly departs: Words;
  readonly tag: NewsTag | null;
  /** A quiet line, such as when it last changed, or `null`. */
  readonly soft: Words | null;
  /** What changed, in the API's words, or a new sailing's itinerary. */
  readonly lines: readonly string[];
}

/** The rows of one day in "What changed". */
export interface NewsDay {
  readonly day: string;
  readonly heading: Words;
  readonly rows: readonly RowView[];
}

/** The page's kind of `change`: the API's, its `removed` being "gone" (No longer listed). */
export function kindOf(change: SailingChange): NewsKind {
  return change.kind === "removed" ? "gone" : change.kind;
}

/**
 * The lines of `change`: a changed sailing's words as the API gives them, a new one's title with a
 * period added unless it ends in one, `!` or `?`, and none for a sailing no longer listed.
 */
export function linesOf(change: SailingChange): readonly string[] {
  if (change.kind === "new") {
    return change.words.map((line) => (/[.!?]$/u.test(line) ? line : `${line}.`));
  }
  return change.kind === "changed" ? change.words : [];
}

/** A sailing's key: its id, or its line, ship and date for one with none. */
export function sailingKey(sailing: ListedSailing): string {
  return sailing.id ?? `${sailing.line}|${sailing.ship}|${sailing.date}`;
}

/** What every row of `sailing` holds: its link, its name and when it departs. */
function rowOf(
  sailing: ListedSailing,
  id: string,
  more: Pick<RowView, "tag" | "soft" | "lines">,
): RowView {
  return {
    id,
    href: sailing.id === null ? null : sailingPath(sailing.id),
    name: sailing.ship,
    departs: words("Departs ", weekday(sailing.date)),
    tag: more.tag,
    soft: more.soft,
    lines: more.lines,
  };
}

/** The quiet line of a sailing with no news: no page yet, its last listing, or its last change. */
function softOf(sailing: ListedSailing): Words | null {
  if (sailing.id === null) {
    return words("Its page is not ready yet.");
  }
  if (!sailing.listed && sailing.lastListed !== null) {
    return words("Last listed ", date(sailing.lastListed), ".");
  }
  if (sailing.lastChangeDay !== null) {
    return words("Last changed ", date(sailing.lastChangeDay), ".");
  }
  return null;
}

/**
 * `sailing`'s row in its line's full list, `id` its key: its newest change in the last 7 days as a
 * tag of its kind with its day, or else a quiet line, and no words of the change (the mock's
 * `line`).
 */
export function listRow(sailing: ListedSailing, id: string): RowView {
  const [newest] = sailing.changes;
  if (newest === undefined) {
    return rowOf(sailing, id, { tag: null, soft: softOf(sailing), lines: [] });
  }
  const kind = kindOf(newest);
  const tag = { kind, words: words(`${KIND_WORDS[kind]} on `, date(newest.day)) };
  return rowOf(sailing, id, { tag, soft: null, lines: [] });
}

/** One change and its sailing. */
interface Change {
  readonly sailing: ListedSailing;
  readonly change: SailingChange;
}

/** Whether `a` comes before `b` in a day's rows: by the sailing's date, then its ship. */
function earlier(a: Change, b: Change): number {
  if (a.sailing.date !== b.sailing.date) {
    return a.sailing.date < b.sailing.date ? -1 : 1;
  }
  return a.sailing.ship.localeCompare(b.sailing.ship, "en");
}

/**
 * "What changed" in the last 7 days over `searches`' sailings: one group a day, newest first, each
 * row with its kind and its words, from each sailing's `changes`.
 */
export function newsDays(searches: readonly SearchSailings[]): readonly NewsDay[] {
  const changes: readonly Change[] = searches.flatMap((search) =>
    search.sailings.flatMap((sailing) =>
      sailing.changes.map((change): Change => ({ sailing, change })),
    ),
  );
  const days = [...new Set(changes.map(({ change }) => change.day))].toSorted().toReversed();
  return days.map((day, group) => ({
    day,
    heading: words("On ", weekday(day)),
    rows: changes
      .filter(({ change }) => change.day === day)
      .toSorted(earlier)
      .map(({ sailing, change }, index) => {
        const kind = kindOf(change);
        return rowOf(sailing, `news-${String(group)}-${String(index)}`, {
          tag: { kind, words: words(KIND_WORDS[kind]) },
          soft: null,
          lines: linesOf(change),
        });
      }),
  }));
}
