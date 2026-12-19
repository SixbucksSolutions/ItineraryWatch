// A watch's page's words for each cruise line, and for "What changed" when nothing is news
// (E0.12-T03-S02, D67, D247), from `GET /sailings?watch=`'s answer. RFC 2119 keywords; the capitals
// are load-bearing.
//
// - **A search that could not be read says so, with its last read day, and is never said to have
//   "Nothing changed"**; "Nothing changed" always carries its date.
// - **A failed check's reason is a sentence, never its code**, and a reason this page does not know
//   is said as such.
// - **A check's time is `time.ts`' `instant`**, in the user's stored zone or the browser's (D67).
import { instant, type Zones } from "./time.ts";
import {
  type CruiseLine,
  type LatestCheck,
  lineName,
  type SearchSailings,
  type WatchSailings,
} from "./watch-api.ts";
import { listRow, type RowView } from "./watch-news.ts";
import { count, date, moment, type Words, words } from "./watch-words.ts";

/** A fold of a line's block, by the name its open state is kept under. */
export interface FoldView {
  readonly name: string;
  readonly label: string;
}

/** One cruise line's block. */
export interface LineView {
  readonly cruiseLine: CruiseLine;
  /** The line's name, such as "Celebrity Cruises". */
  readonly name: string;
  /** One sentence on its last check and its count, or `null` when the sailings were not read. */
  readonly state: Words | null;
  /** Whether its last check failed: its sentence is marked `.failed-check` (S01's look rule). */
  readonly failed: boolean;
  /** The fold that holds its sailings, its link and its address. */
  readonly fold: FoldView;
  readonly rows: readonly RowView[];
  /** The fold of its sailings no longer listed, inside the first, or `null` for none. */
  readonly gone: (FoldView & { readonly rows: readonly RowView[] }) | null;
  /** The link to the search on the line's own site. */
  readonly url: string;
  readonly outside: string;
  /** The fold that shows the search's address. */
  readonly address: FoldView;
}

/** A sentence on one search, and whether it says that the search's last check failed. */
export interface SaidLine {
  readonly words: Words;
  readonly failed: boolean;
}

/** "What changed" when nothing is news: what is known of each search, and the last change. */
export interface AnswerView {
  /** Whether a check failed or could not be read: the answer is a calm, outlined note. */
  readonly calm: boolean;
  readonly lines: readonly SaidLine[];
  /** "The last change was on …", or `null`. */
  readonly last: Words | null;
}

/** Each line's short name, as "See this search on Celebrity's site" says it. */
const SHORT: Readonly<Record<CruiseLine, string>> = {
  celebrity: "Celebrity",
  norwegian: "Norwegian",
};

/** A few words for each D9 reason, as the summaries word them (`summary`'s `failure_words`). */
export const REASONS: ReadonlyMap<string, string> = new Map([
  ["unreachable", "The site could not be reached"],
  ["refused", "The site refused the request"],
  ["challenge", "The site answered with a bot challenge"],
  ["maintenance_page", "The site showed a maintenance page"],
  ["http_status", "The site answered with an error"],
  ["not_json", "The site's answer could not be read"],
  ["unexpected_shape", "The site's answer was not in the expected form"],
  ["filters_not_echoed", "The site's answer did not match the search"],
  ["incomplete", "The site's answer was incomplete"],
  ["other_market", "The site answered for another market"],
  ["empty_unconfirmed", "The site listed no sailings without saying there were none"],
  ["not_implemented", "This cruise line cannot be read yet"],
  ["browser_error", "The browser reading the site failed"],
]);

/** The sentence for a search that has not been checked yet, in `checkSentence`'s words. */
export const NOT_CHECKED = "Not checked yet.";

/**
 * A latest check in words, its read time in `zones`, or that there has been none: `/admin`'s words
 * for a search's check (`admin-view.ts`), which a watch's page wrote before E0.12-T03-S02.
 */
export function checkSentence(check: LatestCheck | null, zones: Zones): string {
  if (check === null) {
    return NOT_CHECKED;
  }
  const when = instant(check.readAt, zones);
  const read = when === undefined ? "" : `, read ${when}`;
  if (check.outcome === "failed") {
    const reason = REASONS.get(check.reason);
    const why =
      reason === undefined
        ? "for a reason this page does not know"
        : `${reason.charAt(0).toLowerCase()}${reason.slice(1)}`;
    return `Checked for ${check.day}${read}: it could not be read: ${why}.`;
  }
  const sailings = check.sailings === 1 ? "1 sailing" : `${String(check.sailings)} sailings`;
  return `Checked for ${check.day}${read}: ${sailings} found.`;
}

/** A failed check's reason as a sentence, never its code. */
export function reasonSentence(reason: string): string {
  return `${REASONS.get(reason) ?? "The search could not be read, for a reason this page does not know"}.`;
}

/**
 * What the page says where a search that could not be read would have its answer: the day it
 * failed and, when it has one, the last day it was read (the mock's "A page that does not know").
 */
export function notChecked(search: SearchSailings, check: LatestCheck): Words {
  const name = lineName(search.cruiseLine);
  const tomorrow = " It will try again tomorrow.";
  return search.lastReadDay === null
    ? words(`ItineraryWatch could not check ${name} on `, date(check.day), `.${tomorrow}`)
    : words(
        `ItineraryWatch could not check ${name} on `,
        date(check.day),
        ", and last checked it on ",
        date(search.lastReadDay),
        `.${tomorrow}`,
      );
}

/** One line's sentence on its last check and its count of sailings listed. */
export function stateOf(search: SearchSailings, listed: number, zones: Zones): Words {
  const check = search.latestCheck;
  if (check === null) {
    return words(
      "Not checked yet. ItineraryWatch reads each search once a day, so its sailings will be here after the first time.",
    );
  }
  if (check.outcome === "failed") {
    const reason = reasonSentence(check.reason);
    return search.lastReadDay === null
      ? words(reason)
      : words(
          `${reason} It listed ${count(listed, "sailing")} when it was last checked, on `,
          date(search.lastReadDay),
          ".",
        );
  }
  const read = moment(check.readAt, zones);
  return listed > 0
    ? words("Last checked ", read, `. ${count(listed, "sailing")} listed.`)
    : words(
        "Last checked ",
        read,
        `. ${SHORT[search.cruiseLine]}'s site listed no sailings. You will get an email when one appears.`,
      );
}

/** The label of a line's fold: all its sailings, its one sailing, or the search alone. */
export function foldLabel(listed: number): string {
  if (listed > 1) {
    return `See all ${count(listed, "sailing")}`;
  }
  return listed === 1 ? "See the sailing" : "More about this search";
}

/** One line's block, from its search's answer, or from the watch alone when that was not read. */
export function lineView(
  cruiseLine: CruiseLine,
  url: string,
  search: SearchSailings | undefined,
  zones: Zones,
): LineView {
  const sailings = search?.sailings ?? [];
  const listed = sailings.filter((sailing) => sailing.listed);
  const gone = sailings.filter((sailing) => !sailing.listed);
  return {
    cruiseLine,
    name: lineName(cruiseLine),
    state: search === undefined ? null : stateOf(search, listed.length, zones),
    failed: search?.latestCheck?.outcome === "failed",
    fold: { name: `${cruiseLine}-sailings`, label: foldLabel(listed.length) },
    rows: listed.map((sailing, n) => listRow(sailing, `${cruiseLine}-${String(n)}`)),
    gone:
      gone.length === 0
        ? null
        : {
            name: `${cruiseLine}-gone`,
            label: `${count(gone.length, "sailing")} no longer listed`,
            rows: gone.map((sailing, n) => listRow(sailing, `${cruiseLine}-gone-${String(n)}`)),
          },
    url,
    outside: `See this search on ${SHORT[cruiseLine]}'s site`,
    address: { name: `${cruiseLine}-address`, label: "Show the search's address" },
  };
}

/** The newest of `days`, or `null` for none. */
function newest(days: readonly (string | null)[]): string | null {
  return days.reduce<string | null>(
    (most, day) => (day !== null && (most === null || day > most) ? day : most),
    null,
  );
}

/** `words`, a sentence on a search whose check did not fail. */
function said(sentence: Words): SaidLine {
  return { words: sentence, failed: false };
}

/** That `search`'s last check failed, marked so. */
function failedLine(search: SearchSailings): readonly SaidLine[] {
  const check = search.latestCheck;
  return check === null ? [] : [{ words: notChecked(search, check), failed: true }];
}

/** That `search` was checked on its day with no changes. */
function quietLine(search: SearchSailings): SaidLine {
  const day = date(search.latestCheck?.day ?? "");
  return said(words(`${lineName(search.cruiseLine)} was checked on `, day, ", with no changes."));
}

/**
 * "What changed" when there is no news (the mock's `answers`): each failed search's words and that
 * each read one had no changes; or no sailings found; or the day the checks last ran, when they
 * have stopped; or "Nothing changed" with its date. `null` when no search has been checked.
 */
export function answerOf(sailings: WatchSailings): AnswerView | null {
  const checked = sailings.searches.filter((search) => search.latestCheck !== null);
  if (checked.length === 0) {
    return null;
  }
  const failed = checked.filter((search) => search.latestCheck?.outcome === "failed");
  const read = checked.filter((search) => search.latestCheck?.outcome === "read");
  const readDay = newest(read.map((search) => search.latestCheck?.day ?? null));
  const all = sailings.searches.flatMap((search) => search.sailings);
  const lastChange = newest(all.map((sailing) => sailing.lastChangeDay));
  const last = lastChange === null ? null : words("The last change was on ", date(lastChange), ".");
  if (failed.length > 0) {
    return {
      calm: true,
      lines: [
        ...failed.flatMap((search) => failedLine(search)),
        ...read.map((search) => quietLine(search)),
      ],
      last,
    };
  }
  const day = readDay ?? "";
  if (all.length === 0) {
    return { calm: false, lines: [said(words("No sailings found on ", date(day), "."))], last };
  }
  if (sailings.checksStopped && sailings.lastCheckDay !== null) {
    return {
      calm: false,
      lines: [said(words("Last checked on ", date(sailings.lastCheckDay), "."))],
      last,
    };
  }
  return { calm: false, lines: [said(words("Nothing changed on ", date(day), "."))], last };
}

/**
 * What stands above the news: each search that could not be read, and that each other one with
 * no news had no changes, so that nothing says "Nothing changed" beside a failure. **A search has
 * no news when none of its sailings has `changes`** (D269), the news's own source.
 */
export function topOf(searches: readonly SearchSailings[]): readonly SaidLine[] {
  const failed = searches.filter((search) => search.latestCheck?.outcome === "failed");
  if (failed.length === 0) {
    return [];
  }
  const quiet = searches.filter(
    (search) =>
      search.latestCheck?.outcome === "read" &&
      search.sailings.every((sailing) => sailing.changes.length === 0),
  );
  return [
    ...failed.flatMap((search) => failedLine(search)),
    ...quiet.map((search) => quietLine(search)),
  ];
}

/** "ItineraryWatch has not checked since …", when the checks have stopped (D247). */
export function stoppedOf(sailings: WatchSailings): Words | null {
  return sailings.checksStopped && sailings.lastCheckDay !== null
    ? words("ItineraryWatch has not checked since ", date(sailings.lastCheckDay), ".")
    : null;
}
