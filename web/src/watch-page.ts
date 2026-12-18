// A watch's page at `/watches/{id}` (E0.8-T03-S01, D67, D120 6, D140): its title, its searches with
// each one's latest check, the sailings each has listed, each linked to its history, and "Change"
// and "Remove". RFC 2119 keywords; the capitals are load-bearing.
//
// - **The watch is read with `GET /watches/{id}`, and its searches' checks and sailings with
//   `GET /sailings?watch={id}`.** A watch that is not found shows the one "Not found" page; a
//   watch read whose sailings could not be shows its searches, and the failure in words.
// - **A time a person reads is `time.ts`' `instant`**, in the user's stored zone, or the browser's
//   labelled, and a date stays `YYYY-MM-DD` (D67).
// - **Every sailing's link MUST be by its id, `sailingPath`'s `/sailings/{id}`** (D140), and **a
//   sailing whose id is `null` MUST be shown with no link** (D143 6), its words unchanged.
// - **"Remove" removes only after a confirmation on the page**, and the browser goes to `/` on the
//   204. Signed out, the page asks the user to sign in, comes back here after, and calls nothing.
// - **No address and no raw id is shown**: an id is only in a link's path.
import type { Api } from "./api.ts";
import { type Context, signIn } from "./context.ts";
import { watchHref } from "./home.ts";
import { resolve } from "./router.ts";
import { sailingPath } from "./sailing-history.ts";
import { instant, type Zones } from "./time.ts";
import {
  type LatestCheck,
  type ListedSailing,
  lineName,
  type SearchSailings,
  type Watch,
} from "./watch-api.ts";

/** A listed sailing, as the page links it. */
export interface SailingLink {
  /** Its history page's path, or `null` for a sailing with no id, which is shown with no link. */
  readonly href: string | null;
  /** The link's text: the ship and the date. */
  readonly text: string;
  /** Whether it is listed now, and the days it was first and last listed. */
  readonly listing: string;
}

/** One of the watch's searches, as the page shows it. */
export interface SearchView {
  /** The line's name, such as "Celebrity Cruises". */
  readonly line: string;
  readonly url: string;
  /** Its latest check, in words, or `null` when the sailings could not be read. */
  readonly check: string | null;
  readonly sailings: readonly SailingLink[];
  /** The sentence for a search with no sailing listed, or `null`. */
  readonly empty: string | null;
}

/** The watch page's state. */
export interface WatchPageView {
  readonly loading: boolean;
  /** Whether "Sign in" is offered, with `prompt`. */
  readonly canSignIn: boolean;
  /** The sentence that asks a signed-out user to sign in, or `null`. */
  readonly prompt: string | null;
  /** Whether the watch was not found: the "Not found" page is shown. */
  readonly notFound: boolean;
  /** Whether the watch was read: its title, searches, "Change" and "Remove" are shown. */
  readonly ready: boolean;
  /** The watch's title, or `""` until it is read. */
  readonly title: string;
  /** Where "Change" goes. */
  readonly changeHref: string;
  readonly searches: readonly SearchView[];
  /** Whether the removal's confirmation is shown. */
  readonly confirming: boolean;
  /** The confirmation's question. */
  readonly confirmText: string;
  /** Whether the removal is being sent, so that the buttons wait. */
  readonly busy: boolean;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The sentence that asks a signed-out user to sign in. */
export const SIGN_IN_PROMPT = "Sign in to see this watch.";

/** The sentence for a search that has not been checked yet. */
export const NOT_CHECKED = "Not checked yet.";

/** The sentence for a search that has listed no sailing. */
export const NO_SAILINGS = "No sailings listed yet.";

/** The watch page's state before the session is known. */
export const LOADING: WatchPageView = {
  loading: true,
  canSignIn: false,
  prompt: null,
  notFound: false,
  ready: false,
  title: "",
  changeHref: "/",
  searches: [],
  confirming: false,
  confirmText: "",
  busy: false,
  error: null,
};

/** A few words for each D9 reason, as the summaries word them (`summary`'s `failure_words`). */
export const REASONS: ReadonlyMap<string, string> = new Map([
  ["unreachable", "the site could not be reached"],
  ["refused", "the site refused the request"],
  ["challenge", "the site answered with a bot challenge"],
  ["maintenance_page", "the site showed a maintenance page"],
  ["http_status", "the site answered with an error"],
  ["not_json", "the site's answer could not be read"],
  ["unexpected_shape", "the site's answer was not in the expected form"],
  ["filters_not_echoed", "the site's answer did not match the search"],
  ["incomplete", "the site's answer was incomplete"],
  ["other_market", "the site answered for another market"],
  ["empty_unconfirmed", "the site listed no sailings without saying there were none"],
  ["not_implemented", "this cruise line cannot be read yet"],
  ["browser_error", "the browser reading the site failed"],
]);

/** The latest check in words, its read time in `zones`; or that there has been none. */
export function checkSentence(check: LatestCheck | null, zones: Zones): string {
  if (check === null) {
    return NOT_CHECKED;
  }
  const when = instant(check.readAt, zones);
  const read = when === undefined ? "" : `, read ${when}`;
  if (check.outcome === "failed") {
    const why = REASONS.get(check.reason) ?? "for a reason this page does not know";
    return `Checked for ${check.day}${read}: it could not be read: ${why}.`;
  }
  const count = check.sailings === 1 ? "1 sailing" : `${String(check.sailings)} sailings`;
  return `Checked for ${check.day}${read}: ${count} found.`;
}

/** Whether `sailing` is listed now, and the days it was first and last listed. */
export function listingSentence(sailing: ListedSailing): string {
  const now = sailing.listed ? "Listed now." : "No longer listed.";
  const first = sailing.firstListed === null ? "" : ` First listed ${sailing.firstListed}.`;
  const last = sailing.lastListed === null ? "" : ` Last listed ${sailing.lastListed}.`;
  return `${now}${first}${last}`;
}

/** `sailing` as the page links it, to its history page by its id (D140); with no id, no link. */
export function sailingLink(sailing: ListedSailing): SailingLink {
  return {
    href: sailing.id === null ? null : sailingPath(sailing.id),
    text: `${sailing.ship}, ${sailing.date}`,
    listing: listingSentence(sailing),
  };
}

/** The watch's searches, in its own order, each with its checks and sailings, if they were read. */
export function searchViews(
  watch: Watch,
  sailings: readonly SearchSailings[] | undefined,
  zones: Zones,
): readonly SearchView[] {
  return watch.searches.map(({ cruiseLine, url }) => {
    const found = sailings?.find((search) => search.cruiseLine === cruiseLine);
    const links = found?.sailings.map(sailingLink) ?? [];
    return {
      line: lineName(cruiseLine),
      url,
      check: found === undefined ? null : checkSentence(found.latestCheck, zones),
      sailings: links,
      empty: found !== undefined && links.length === 0 ? NO_SAILINGS : null,
    };
  });
}

/** The watch's page. */
export class WatchPage {
  readonly #context: Context;
  readonly #show: (view: WatchPageView) => void;
  readonly #id: string;
  #view: WatchPageView = LOADING;
  #api: Api | undefined;

  public constructor(context: Context, show: (view: WatchPageView) => void) {
    this.#context = context;
    this.#show = show;
    const { id = "" } = resolve(context.pathname).params;
    this.#id = id;
  }

  #set(view: WatchPageView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, reads the watch and its sailings. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    const done = { ...LOADING, loading: false };
    if (session.kind === "unavailable") {
      this.#set({ ...done, error: session.error });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ ...done, canSignIn: session.signIn, error: session.error });
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ ...done, canSignIn: true, prompt: SIGN_IN_PROMPT });
      return;
    }
    this.#api = session.api;
    const [watch, sailings] = await Promise.all([
      session.api.watch(this.#id),
      session.api.watchSailings(this.#id),
    ]);
    if (!watch.ok) {
      const { notFound } = watch;
      this.#set({
        ...done,
        notFound,
        canSignIn: watch.signIn,
        error: notFound ? null : watch.error,
      });
      return;
    }
    const zones = { stored: session.user.timeZone, browser: this.#context.browserZone() };
    this.#set({
      ...done,
      ready: true,
      title: watch.value.title,
      changeHref: `${watchHref(this.#id)}/change`,
      searches: searchViews(watch.value, sailings.ok ? sailings.value.searches : undefined, zones),
      confirmText: `Remove “${watch.value.title}”? Its history is kept.`,
      canSignIn: sailings.ok ? false : sailings.signIn,
      error: sailings.ok ? null : sailings.error,
    });
  }

  /** Shows the removal's confirmation. */
  public readonly askToRemove = (): void => {
    this.#set({ ...this.#view, confirming: true, error: null });
  };

  /** Hides the removal's confirmation, removing nothing. */
  public readonly cancelRemove = (): void => {
    this.#set({ ...this.#view, confirming: false });
  };

  /** Removes the watch, once confirmed, and sends the browser to `/`. */
  public readonly remove = async (): Promise<void> => {
    const api = this.#api;
    if (api === undefined || !this.#view.confirming || this.#view.busy) {
      return;
    }
    this.#set({ ...this.#view, busy: true, error: null });
    const removed = await api.removeWatch(this.#id);
    if (!removed.ok) {
      this.#set({
        ...this.#view,
        busy: false,
        confirming: false,
        canSignIn: this.#view.canSignIn || removed.signIn,
        error: removed.error,
      });
      return;
    }
    // The page is left, so the buttons keep waiting.
    this.#context.navigate("/");
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
