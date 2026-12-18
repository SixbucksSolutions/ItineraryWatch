// The home page's state at `/` (E0.8-T02-S01, E0.12-T03-S01): signed out, what ItineraryWatch is
// and one "Sign in"; signed in, the caller's watches, each with one answer to "what changed?".
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **Nothing is drawn that depends on the session until the session is known** (the mock's
//   ruling 7): the page is `unknown` until then, and draws nothing.
// - **Home reads `GET /watches`, then each watch's `GET /sailings?watch={id}` at once, and is drawn
//   whole once every row's answer is known** (D259). Until then it is `loading`: its heading,
//   which it keeps, and shapes that the stylesheet shows only after 250ms. **Whether checks have
//   stopped comes from `GET /watches`** (D247), and **a failed read of one watch shows on its own
//   row**, never as the page's failure.
// - **A row holds the watch's title and one answer** (the rulings, 8): its news of the last 7 days,
//   counted and dated, or what is known of it. **"Nothing changed" MUST always carry its date, and
//   MUST NOT be said of a watch with a search that could not be read, nor while checks have
//   stopped** (the rulings, 4 to 6). The order of the watches is the API's, and never moves with
//   the news (the rulings, 10).
// - **"In the last 7 days" is today and the six UTC days before it**: the API's `changeDays`
//   (D247), counted as they come, one change a day a sailing.
// - **"Sign in" MUST be offered whenever no one is signed in any more**, a sign-in that ended
//   mid-page included.
import type { Result, WatchSummary } from "./api.ts";
import { type Context, signIn } from "./context.ts";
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

/** The home page's state. */
export type HomeView =
  /** The session is not known yet: nothing is drawn. */
  | { readonly kind: "unknown" }
  /** No one is signed in: what ItineraryWatch is, "Sign in" if it can be, and a failure, if any. */
  | { readonly kind: "signedOut"; readonly canSignIn: boolean; readonly error: string | null }
  /** Signed in, and the watches are being read: the heading, and shapes after 250ms. */
  | { readonly kind: "loading" }
  /**
   * Signed in, and the page could not be read: the heading kept (D260), the failure, in words, as
   * its lead, and "Try again".
   */
  | { readonly kind: "failed"; readonly error: string }
  /** Signed in, with no watches: how to make the first. */
  | { readonly kind: "empty" }
  /**
   * Signed in, with watches: the day of the last check when checks have stopped, else `null`,
   * and a row for each watch, in the API's order.
   */
  | {
      readonly kind: "watches";
      readonly stoppedSince: string | null;
      readonly rows: readonly HomeRow[];
    };

/** The home page before the session is known. */
export const UNKNOWN: HomeView = { kind: "unknown" };

/** The signed-in page's heading. */
export const HEADING = "Your watches";

/**
 * The heading `view` draws: the signed-in page's in every signed-in state, loading and a failure
 * included, so that it is never replaced (D260); `null` before the session is known, and signed out,
 * which has its own.
 */
export function headingOf(view: HomeView): string | null {
  return view.kind === "unknown" || view.kind === "signedOut" ? null : HEADING;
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

/** A watch, and the read of its sailings. */
interface WatchRead {
  readonly watch: WatchSummary;
  readonly read: Result<WatchSailings>;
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

/**
 * Home with every watch's row, once each one's read is known (D259), checks stopped since
 * `stoppedSince` or not (`null`); or the signed-out page, if any read found the sign-in ended.
 */
function watchesView(reads: readonly WatchRead[], stoppedSince: string | null): HomeView {
  const ended = reads.find(({ read }) => !read.ok && read.signIn)?.read;
  if (ended !== undefined && !ended.ok) {
    return { kind: "signedOut", canSignIn: true, error: ended.error };
  }
  return {
    kind: "watches",
    stoppedSince,
    rows: reads.map(({ watch, read }) => rowOf(watch.id, watch.title, read, stoppedSince !== null)),
  };
}

/** The home page. */
export class Home {
  readonly #context: Context;
  readonly #show: (view: HomeView) => void;
  #view: HomeView = UNKNOWN;

  public constructor(context: Context, show: (view: HomeView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: HomeView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, their watches and each one's sailings. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    if (session.kind === "unavailable") {
      this.#set({ kind: "signedOut", canSignIn: false, error: session.error });
      return;
    }
    if (session.kind === "failed") {
      this.#set(
        session.signIn
          ? { kind: "signedOut", canSignIn: true, error: session.error }
          : { kind: "failed", error: session.error },
      );
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ kind: "signedOut", canSignIn: true, error: null });
      return;
    }
    this.#set({ kind: "loading" });
    const list = await session.api.watches();
    if (!list.ok) {
      // A sign-in that has ended shows the signed-out page, with "Sign in".
      this.#set(
        list.signIn
          ? { kind: "signedOut", canSignIn: true, error: list.error }
          : { kind: "failed", error: list.error },
      );
      return;
    }
    const { watches, checksStopped, lastCheckDay } = list.value;
    if (watches.length === 0) {
      this.#set({ kind: "empty" });
      return;
    }
    const reads = await Promise.all(
      watches.map(async (watch): Promise<WatchRead> => ({
        watch,
        read: await session.api.watchSailings(watch.id),
      })),
    );
    this.#set(watchesView(reads, checksStopped ? lastCheckDay : null));
  }

  /** Sends the browser to sign in; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null && this.#view.kind === "signedOut") {
      this.#set({ ...this.#view, error });
    }
  };

  /** Loads the page again, after a failure. */
  public readonly again = (): void => {
    this.#context.navigate(this.#context.pathname);
  };
}
