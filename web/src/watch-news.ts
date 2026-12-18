// What changed on a watch in the last 7 days, and each sailing's row in its lists (E0.12-T03-S02,
// D247, D259, the mock's rulings 7 and 8 and its "What earns yellow"). RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **"In the last 7 days" is the API's own window**, each listed sailing's `changeDays`: today
//   and the six UTC days before it (D247), so that the page and the API never disagree on it.
// - **Each change is told apart by its word and its icon**: New, Changed or No longer listed (the
//   mock's tie 2). `GET /sailings?watch=` gives a change's day and not its kind, so the kind is read
//   from the listing and, where it was read, the sailing's history (`kindOn`).
// - **A changed sailing's words are the API's own**, the `changes` of its version in effect that
//   day (`summary::differences`' words, D97), and a new one's are its itinerary's title. **A sailing
//   whose history could not be read keeps its row, its link and its change days, with no words**
//   (D259).
// - **Every sailing's link MUST be by its id** (D140), and **one whose id is `null` MUST be shown
//   with no link** (D143 6).
// - **The rows of one day are in the order of their sailings' dates**, then their ships', and the
//   days newest first (the mock's rulings).
import type { SailingHistory } from "./sailing-history.ts";
import { sailingPath } from "./sailing-history.ts";
import type { ListedSailing, SearchSailings } from "./watch-api.ts";
import { date, type Words, weekday, words } from "./watch-words.ts";

/** What happened to a sailing on a day: it appeared, its itinerary changed, or it went. */
/** The sailings' histories read, by id; one that could not be read is not there. */
export type Histories = Readonly<Partial<Record<string, SailingHistory>>>;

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

/** The UTC day of `iso`, an RFC 3339 time in UTC. */
function dayOfInstant(iso: string): string {
  return iso.slice(0, 10);
}

/**
 * The history's version that `day`'s check read: the first one first read on `day` or after, and
 * before `next`, the sailing's next change day, if it has one. A change day is the check's day
 * (crates/README), and a check for a day can be read after midnight UTC, on the day after, so the
 * version's own day can be later than its change day's. Versions carry no check day to match on.
 */
function versionRead(
  history: SailingHistory,
  day: string,
  next: string | undefined,
): SailingHistory["versions"][number] | undefined {
  return history.versions.find((version) => {
    const read = dayOfInstant(version.firstRead);
    return read >= day && (next === undefined || read < next);
  });
}

/** The history's version in effect on `day`: the newest first read that day or before, else its first. */
function versionOn(
  history: SailingHistory,
  day: string,
): SailingHistory["versions"][number] | undefined {
  const before = history.versions.filter((version) => dayOfInstant(version.firstRead) <= day);
  return before.at(-1) ?? history.versions[0];
}

/** The change day of `days` that follows `day`, if there is one. */
function nextDay(days: readonly string[], day: string): string | undefined {
  return days
    .filter((other) => other > day)
    .toSorted()
    .at(0);
}

/**
 * The kind of `sailing`'s change on `day`, one of its `changeDays`. A day after its last listing,
 * when it is no longer listed, is its removal; its first listed day, or the first day of one of
 * its history's spans, is its listing; any other is a change of its itinerary.
 */
export function kindOn(sailing: ListedSailing, day: string, history?: SailingHistory): NewsKind {
  if (!sailing.listed && sailing.lastListed !== null && day > sailing.lastListed) {
    return "gone";
  }
  if (day === sailing.firstListed) {
    return "new";
  }
  const relisted = history?.listings.some(
    (listing) =>
      listing.cruiseLine === sailing.line && listing.spans.some((span) => span.first === day),
  );
  return relisted === true ? "new" : "changed";
}

/**
 * The words of `kind`'s change on `day`, from `history`; none without it, or for a removal. `next`
 * is the sailing's next change day after `day`, if it has one: the version `day`'s check read is
 * first read before it. A new sailing with no version read then is drawn with the version in effect.
 */
export function linesOn(
  kind: NewsKind,
  day: string,
  history?: SailingHistory,
  next?: string,
): readonly string[] {
  if (history === undefined || kind === "gone") {
    return [];
  }
  const read = versionRead(history, day, next);
  if (kind === "new") {
    const version = read ?? versionOn(history, day);
    const title = version?.sailing.itinerary.title.trim() ?? "";
    return title === "" ? [] : [/[.!?]$/u.test(title) ? title : `${title}.`];
  }
  return read !== undefined && read.number > 1 ? read.changes : [];
}

/** A sailing's key: its id, or its line, ship and date for one with none. */
export function sailingKey(sailing: ListedSailing): string {
  return sailing.id ?? `${sailing.line}|${sailing.ship}|${sailing.date}`;
}

/** The ids of the sailings that changed in the last 7 days, each once: their histories to read. */
export function changedIds(searches: readonly SearchSailings[]): readonly string[] {
  const ids = searches.flatMap((search) =>
    search.sailings.flatMap((sailing) =>
      sailing.changeDays.length > 0 && sailing.id !== null ? [sailing.id] : [],
    ),
  );
  return [...new Set(ids)];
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
 * `sailing`'s row in its line's full list, `id` its key: its newest news in the last 7 days as a
 * tag with its day, or else a quiet line, and no words of the change (the mock's `line`).
 */
export function listRow(sailing: ListedSailing, id: string, histories: Histories): RowView {
  const [newest] = sailing.changeDays;
  if (newest === undefined) {
    return rowOf(sailing, id, { tag: null, soft: softOf(sailing), lines: [] });
  }
  const history = sailing.id === null ? undefined : histories[sailing.id];
  const kind = kindOn(sailing, newest, history);
  const tag = { kind, words: words(`${KIND_WORDS[kind]} on `, date(newest)) };
  return rowOf(sailing, id, { tag, soft: null, lines: [] });
}

/** One change: its sailing and its day. */
interface Change {
  readonly sailing: ListedSailing;
  readonly day: string;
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
 * row with its kind and its words, read from `histories` where a sailing's was read.
 */
export function newsDays(
  searches: readonly SearchSailings[],
  histories: Histories,
): readonly NewsDay[] {
  const changes: readonly Change[] = searches.flatMap((search) =>
    search.sailings.flatMap((sailing) =>
      sailing.changeDays.map((day): Change => ({ sailing, day })),
    ),
  );
  const days = [...new Set(changes.map(({ day }) => day))].toSorted().toReversed();
  return days.map((day, group) => ({
    day,
    heading: words("On ", weekday(day)),
    rows: changes
      .filter((change) => change.day === day)
      .toSorted(earlier)
      .map(({ sailing }, index) => {
        const history = sailing.id === null ? undefined : histories[sailing.id];
        const kind = kindOn(sailing, day, history);
        return rowOf(sailing, `news-${String(group)}-${String(index)}`, {
          tag: { kind, words: words(KIND_WORDS[kind]) },
          soft: null,
          lines: linesOn(kind, day, history, nextDay(sailing.changeDays, day)),
        });
      }),
  }));
}
