// A sailing's history page's state at `/sailings/{line}/{ship}/{date}` (E0.8-T03-S02, D120).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **The page's line, ship and date are the router's** (`router.ts`), which decodes the ship's
//   segment once, the inverse of D124's encoding, so a name goes path, page, API path and back
//   unchanged. **The API is called with `sailingPath`**, never `encodeURIComponent` for a ship, and
//   with `?user=` the id `POST /login` returned (D125), which is never logged or shown.
// - **Its versions are shown newest first**, each with its days and stops in D67's form, a port's
//   or a scenic cruising's time the line's local time with no zone (`localTime`), when it was first
//   and last read in the zone D120, 6 sets (`instant`), and what changed from the version before,
//   in the API's words (D97); then each of the caller's searches that has listed the sailing.
// - **A 404 is the one "Not found" page** (D113), the same as for a path the router does not know,
//   and so is a path whose line, ship or date the router refused, which calls nothing. **Every
//   other failure is shown in words** (`api.ts`' `WORDS`), never as the API's JSON.
// - **Signed out, the page asks the user to sign in**, comes back here after, and calls nothing.
//   **"Sign in" MUST also be offered when a call finds no one signed in any more**, mid-page.
import { WORDS } from "./api.ts";
import type {
  SailingHistory,
  SailingListing,
  SailingVersion,
  Span,
  Stop,
} from "./sailing-history.ts";
import { type Context, signIn } from "./context.ts";
import { resolve } from "./router.ts";
import { instant, localTime, type Zones } from "./time.ts";

/** Each line the API knows, by its snake-case name, with the name a person reads. */
export const LINE_NAMES: Readonly<Record<string, string>> = {
  celebrity: "Celebrity Cruises",
  norwegian: "Norwegian Cruise Line",
};

/** A day of a version, as the page shows it. */
export interface DayView {
  readonly date: string;
  readonly stops: readonly string[];
}

/** A version of the sailing, as the page shows it. */
export interface VersionView {
  readonly number: number;
  readonly heading: string;
  readonly itinerary: string;
  readonly read: string;
  /** What changed from the version before, in the API's words; empty for the first. */
  readonly changes: readonly string[];
  /** The sentence before the changes, or the one that says this is the first version. */
  readonly changesNote: string;
  readonly days: readonly DayView[];
}

/** One of the caller's searches that has listed the sailing, as the page shows it. */
export interface ListingView {
  readonly line: string;
  readonly url: string;
  readonly now: string;
  readonly days: string;
}

/** The sailing page's state. */
export interface SailingView {
  /** Whether the session or the sailing is still being read. */
  readonly loading: boolean;
  /** Whether the page is the one "Not found" page. */
  readonly notFound: boolean;
  /** Whether "Sign in" is offered. */
  readonly canSignIn: boolean;
  /** The sentence that asks a signed-out user to sign in, or `null`. */
  readonly prompt: string | null;
  /** Whether the sailing was read: its versions and listings are shown. */
  readonly found: boolean;
  /** The page's heading: the sailing's ship, line and date once it is read. */
  readonly title: string;
  /** Its versions, newest first. */
  readonly versions: readonly VersionView[];
  /** The caller's searches' listings of it, in the API's order. */
  readonly listings: readonly ListingView[];
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The sentence that asks a signed-out user to sign in. */
export const SIGN_IN_PROMPT = "Sign in to see this sailing's history.";

/** The sentence for the first version, which has nothing before it to differ from. */
export const FIRST_VERSION = "The first version read.";

/** The sailing page's state before the session is known. */
export const LOADING: SailingView = {
  loading: true,
  notFound: false,
  canSignIn: false,
  prompt: null,
  found: false,
  title: "A sailing's history",
  versions: [],
  listings: [],
  error: null,
};

/** The one "Not found" page. */
export const NOT_FOUND: SailingView = { ...LOADING, loading: false, notFound: true };

/** The line's name for a person, or its own name for a line this page does not know. */
export function lineName(line: string): string {
  return LINE_NAMES[line] ?? line;
}

/** `value`, a time of day or `null`, as `h:mmam`, or `undefined` when there is none. */
function clock(value: string | null): string | undefined {
  return value === null ? undefined : localTime(value);
}

/**
 * A stop as a summary words it (D67, D97): "At sea"; a port's name, then "arrives" and "departs"
 * with each time it has; a scenic cruising's name, "(scenic cruising)", then "starts" and "ends".
 * A time the record does not hold is left out, never guessed.
 */
export function stopText(stop: Stop): string {
  if (stop.kind === "at_sea") {
    return "At sea";
  }
  const [name, clauses] =
    stop.kind === "port"
      ? [stop.name, [["arrives", stop.arrival] as const, ["departs", stop.departure] as const]]
      : [
          `${stop.name} (scenic cruising)`,
          [["starts", stop.start] as const, ["ends", stop.end] as const],
        ];
  const parts = [name];
  for (const [verb, value] of clauses) {
    const time = clock(value);
    if (time !== undefined) {
      parts.push(`${verb} ${time}`);
    }
  }
  return parts.join(", ");
}

/** A span of days as "first to last", or the one day when they are the same. */
function spanText({ first, last }: Span): string {
  return first === last ? first : `${first} to ${last}`;
}

/**
 * `iso`, an instant, in the zones. The reader has checked it is one; were it not, its UTC day alone
 * is shown, never ISO 8601's `T` (D67).
 */
function readAt(iso: string, zones: Zones): string {
  return instant(iso, zones) ?? iso.slice(0, "YYYY-MM-DD".length);
}

/**
 * The sentence before a version's changes: the first version's, or what it changed from the one
 * before, followed by the API's words when it gave any.
 */
function changesNote(number: number, changes: readonly string[]): string {
  if (number === 1) {
    return FIRST_VERSION;
  }
  const before = String(number - 1);
  return changes.length === 0
    ? `Changed from version ${before}.`
    : `Changed from version ${before}:`;
}

/** A version as the page shows it, its times in `zones`. */
export function versionView(version: SailingVersion, zones: Zones): VersionView {
  const { number, sailing, firstRead, lastRead, changes } = version;
  return {
    number,
    heading: `Version ${String(number)}`,
    itinerary: `${sailing.itinerary.title} (${sailing.itinerary.code})`,
    read: `First read ${readAt(firstRead, zones)}, last read ${readAt(lastRead, zones)}.`,
    changes,
    changesNote: changesNote(number, changes),
    days: sailing.days.map(({ date, stops }) => ({
      date,
      stops: stops.map((stop) => stopText(stop)),
    })),
  };
}

/** A listing as the page shows it. */
export function listingView(listing: SailingListing): ListingView {
  return {
    line: lineName(listing.cruiseLine),
    url: listing.url,
    now: listing.listed ? "It lists this sailing now." : "It no longer lists this sailing.",
    days:
      listing.spans.length === 0
        ? "No day listed."
        : `Listed ${listing.spans.map((span) => spanText(span)).join("; ")} (UTC days).`,
  };
}

/** The page's state for `history`, its times in `zones`. */
export function historyView(history: SailingHistory, zones: Zones): SailingView {
  return {
    ...LOADING,
    loading: false,
    found: true,
    title: `${history.ship}, ${lineName(history.line)}, departs ${history.date}`,
    versions: history.versions.map((version) => versionView(version, zones)).toReversed(),
    listings: history.listings.map((listing) => listingView(listing)),
  };
}

/** The line, ship and date the page's path names, or `undefined` when it names no sailing. */
export function sailingParams(
  pathname: string,
): { readonly line: string; readonly ship: string; readonly date: string } | undefined {
  const route = resolve(pathname);
  const { line, ship, date } = route.params;
  return route.page === "sailing" && line !== undefined && ship !== undefined && date !== undefined
    ? { line, ship, date }
    : undefined;
}

/** The sailing page. */
export class Sailing {
  readonly #context: Context;
  readonly #show: (view: SailingView) => void;
  #view: SailingView = LOADING;

  public constructor(context: Context, show: (view: SailingView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: SailingView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, reads the sailing's history. */
  public async start(): Promise<void> {
    const sailing = sailingParams(this.#context.pathname);
    if (sailing === undefined) {
      this.#set(NOT_FOUND);
      return;
    }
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
    const { line, ship, date } = sailing;
    const history = await session.api.sailing(line, ship, date, session.user.id);
    if (!history.ok) {
      // A 404 is the only failure `wordsFor` gives `WORDS.notFound`, and it is the one page.
      this.#set(
        history.error === WORDS.notFound
          ? NOT_FOUND
          : { ...done, canSignIn: history.signIn, error: history.error },
      );
      return;
    }
    const zones: Zones = {
      stored: session.user.timeZone,
      browser: this.#context.browserZone(),
    };
    this.#set(historyView(history.value, zones));
  }

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
