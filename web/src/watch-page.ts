// A watch's page at `/watches/{id}` (E0.8-T03-S01, E0.12-T03-S02, E0.12-T04-S01, D67, D120 6,
// D140, D247, D259, D266, D269), opened on its news (the mock's ruling 7). RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **It reads `GET /watches/{id}` and `GET /sailings?watch={id}` at once, then draws the page
//   once** (D259). **It MUST NOT read any sailing's history** (`GET /sailings/{id}`): what each
//   change was, its kind and its words, is in the second answer's `changes` (D266, D269), which
//   took D259's second round of reads away.
// - **Nothing is drawn that depends on the session until the session is known** (the mock's ruling
//   7), and the loading shapes appear only after 250ms, in CSS.
// - **Checks that have stopped are said first** (D247): "ItineraryWatch has not checked since …",
//   and the page then says "Nothing changed" nowhere. **A search that could not be read says so
//   where its answer would be, with its last read day, calm and uncolored, and the page MUST NOT
//   say "Nothing changed" for it.** "Nothing changed" always carries its date.
// - **Each cruise line is one short block**: its name, one sentence on its last check and count,
//   and a fold, always folded at first, holding its sailings, those no longer listed, its link to
//   the line's site and "Show the search's address" (the mock's ruling 7 and tie 4). **The folds a
//   person leaves open are kept in `sessionStorage`** (`watch-folds.ts`).
// - **"Change or remove this watch" is one outlined button at its foot** (the mock's tie 1); the
//   removal itself is on the change page (`watch-form.ts`).
// - **A watch that is not found shows the one "Not found" page** (D113, D137 2), told by
//   `notFound`, never by words. **No address and no raw id is shown**: an id is only in a path.
import { type Context, signIn } from "./context.ts";
import { watchHref } from "./home.ts";
import { resolve } from "./router.ts";
import type { Zones } from "./time.ts";
import type { Watch, WatchSailings } from "./watch-api.ts";
import {
  answerOf,
  type AnswerView,
  type LineView,
  lineView,
  type SaidLine,
  stoppedOf,
  topOf,
} from "./watch-lines.ts";
import { type NewsDay, newsDays } from "./watch-news.ts";
import type { Words } from "./watch-words.ts";

// `/admin` words a search's check as a watch's page did before E0.12-T03-S02 (`admin-view.ts`).
export { checkSentence, NOT_CHECKED } from "./watch-lines.ts";

/** What the page shows: nothing yet, the shapes, a sign-in, a failure, Not found, or the watch. */
export type WatchPhase = "unknown" | "loading" | "signedOut" | "failed" | "notFound" | "ready";

/** The watch page's state. */
export interface WatchPageView {
  readonly phase: WatchPhase;
  /** Whether "Sign in" is offered. */
  readonly canSignIn: boolean;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
  /** The watch's title, or `""` until it is read. */
  readonly title: string;
  /** Where "Change or remove this watch" goes. */
  readonly changeHref: string;
  /** "ItineraryWatch has not checked since …", or `null` while checks run. */
  readonly stopped: Words | null;
  /** The searches that could not be read, said above the news, or none. */
  readonly top: readonly SaidLine[];
  /** "What changed" in the last 7 days, one group a day, or none. */
  readonly news: readonly NewsDay[];
  /** "What changed" when there is no news, or `null` when nothing has been checked. */
  readonly answer: AnswerView | null;
  readonly lines: readonly LineView[];
}

/** The heading of the news. */
export const NEWS_HEADING = "What changed in the last 7\u00A0days";

/** The heading of a page for a visitor who is not signed in. */
export const SIGN_IN_HEADING = "Sign in to see this watch";

/** The words under it. */
export const SIGN_IN_LEAD = "You will come straight back to this page.";

/** The heading of a page that could not be read. */
export const FAILED_HEADING = "This page could not be loaded";

/** The words of a page that is still loading, for a screen reader and after 250ms. */
export const LOADING_WORDS = "Loading this watch";

/** The watch page's state before the session is known: nothing is drawn. */
export const UNKNOWN: WatchPageView = {
  phase: "unknown",
  canSignIn: false,
  error: null,
  title: "",
  changeHref: "/",
  stopped: null,
  top: [],
  news: [],
  answer: null,
  lines: [],
};

/** The page drawn from the watch and its sailings, if they were read. */
export function readyView(
  id: string,
  watch: Watch,
  sailings: WatchSailings | undefined,
  zones: Zones,
): WatchPageView {
  const searches = sailings?.searches ?? [];
  const news = newsDays(searches);
  return {
    ...UNKNOWN,
    phase: "ready",
    title: watch.title,
    changeHref: `${watchHref(id)}/change`,
    stopped: sailings === undefined ? null : stoppedOf(sailings),
    top: news.length === 0 ? [] : topOf(searches),
    news,
    answer: sailings === undefined || news.length > 0 ? null : answerOf(sailings),
    lines: watch.searches.map(({ cruiseLine, url }) =>
      lineView(
        cruiseLine,
        url,
        searches.find((search) => search.cruiseLine === cruiseLine),
        zones,
      ),
    ),
  };
}

/** The watch's page. */
export class WatchPage {
  readonly #context: Context;
  readonly #show: (view: WatchPageView) => void;
  /** The watch's id, from the page's path. */
  public readonly id: string;
  #view: WatchPageView = UNKNOWN;

  public constructor(context: Context, show: (view: WatchPageView) => void) {
    this.#context = context;
    this.#show = show;
    const { id = "" } = resolve(context.pathname).params;
    this.id = id;
  }

  #set(view: WatchPageView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, reads the watch, then draws it once. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    if (session.kind === "unavailable") {
      this.#set({ ...UNKNOWN, phase: "failed", error: session.error });
      return;
    }
    if (session.kind === "failed") {
      const phase = session.signIn ? "signedOut" : "failed";
      this.#set({ ...UNKNOWN, phase, canSignIn: session.signIn, error: session.error });
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ ...UNKNOWN, phase: "signedOut", canSignIn: true });
      return;
    }
    this.#set({ ...UNKNOWN, phase: "loading" });
    const [watch, sailings] = await Promise.all([
      session.api.watch(this.id),
      session.api.watchSailings(this.id),
    ]);
    if (!watch.ok) {
      const { notFound, signIn: offer } = watch;
      const phase = notFound ? "notFound" : offer ? "signedOut" : "failed";
      this.#set({ ...UNKNOWN, phase, canSignIn: offer, error: notFound ? null : watch.error });
      return;
    }
    const read = sailings.ok ? sailings.value : undefined;
    const zones = { stored: session.user.timeZone, browser: this.#context.browserZone() };
    this.#set({
      ...readyView(this.id, watch.value, read, zones),
      canSignIn: sailings.ok ? false : sailings.signIn,
      error: sailings.ok ? null : sailings.error,
    });
  }

  /** Loads the page again, as "Try again" does. */
  public readonly again = (): void => {
    this.#context.navigate(this.#context.pathname);
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
