// The home page's state at `/` (E0.8-T02-S01): signed out, what ItineraryWatch is and "Sign in";
// signed in, the caller's watches from `GET /watches`, each linked to `/watches/{id}`, and
// "New watch", and for an admin a link to `/admin` (E0.9-T03-S01). RFC 2119 keywords; the capitals
// are load-bearing.
//
// Until the session is known, and whenever no user is signed in, the page says what
// ItineraryWatch is, so that the signed-out page reads the same with or without Clerk. **"Sign in"
// MUST be offered whenever no one is signed in any more**, a sign-in that ended mid-page included.
// **The link to `/admin` MUST be shown only to a user whose login said `admin: true`** (the epic),
// from `POST /login`'s answer, with no second call.
import { type Context, signIn } from "./context.ts";

/** A watch as the home page links it. */
export interface WatchLink {
  readonly title: string;
  readonly href: string;
}

/** The home page's state. */
export interface HomeView {
  /** Whether the session is still being found. */
  readonly loading: boolean;
  /** Whether a user is signed in and logged in: the watches are shown, not what it is. */
  readonly signedIn: boolean;
  /** Whether "Sign in" is offered. */
  readonly canSignIn: boolean;
  /** Whether the link to `/admin` is shown: the caller's login said they are an admin. */
  readonly admin: boolean;
  /** The caller's watches, in the API's order. */
  readonly watches: readonly WatchLink[];
  /** The sentence for a caller with no watches, or `null`. */
  readonly empty: string | null;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The sentence for a signed-in caller with no watches. */
export const NO_WATCHES = "You have no watches yet.";

/** The home page's state before the session is known. */
export const LOADING: HomeView = {
  loading: true,
  signedIn: false,
  canSignIn: false,
  admin: false,
  watches: [],
  empty: null,
  error: null,
};

/** The path of the watch `id`'s page, its id one encoded path segment. */
export function watchHref(id: string): string {
  return `/watches/${encodeURIComponent(id)}`;
}

/** The home page. */
export class Home {
  readonly #context: Context;
  readonly #show: (view: HomeView) => void;
  #view: HomeView = LOADING;

  public constructor(context: Context, show: (view: HomeView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: HomeView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, their watches. */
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
      this.#set({ ...done, canSignIn: true });
      return;
    }
    const watches = await session.api.watches();
    if (!watches.ok) {
      // A sign-in that has ended shows the signed-out page, with "Sign in".
      this.#set({
        ...done,
        signedIn: !watches.signIn,
        canSignIn: watches.signIn,
        admin: !watches.signIn && session.user.admin,
        error: watches.error,
      });
      return;
    }
    const links = watches.value.watches.map(({ id, title }) => ({ title, href: watchHref(id) }));
    this.#set({
      ...done,
      signedIn: true,
      admin: session.user.admin,
      watches: links,
      empty: links.length === 0 ? NO_WATCHES : null,
    });
  }

  /** Sends the browser to sign in; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
