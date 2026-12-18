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
import { type HomeRow, rowOf } from "./home-rows.ts";
import type { WatchSailings } from "./watch-api.ts";

// A watch's path, which the watch pages take from here.
export { watchHref } from "./home-rows.ts";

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

/** A watch, and the read of its sailings. */
interface WatchRead {
  readonly watch: WatchSummary;
  readonly read: Result<WatchSailings>;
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
