// What every page is given, and the sign-in and sign-out every page offers (E0.8-T02-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// `main.ts` builds one `Context` for the page load; `App.svelte` and each page wire their state to
// it. **Signing in comes back to the page it started on, and signing out to the signed-out `/`**,
// each on the app's own origin (`auth.ts`' `returnUrl`).
import { returnUrl } from "./auth.ts";
import type { Session } from "./session.ts";

/** What every page is given for one page load. */
export interface Context {
  /**
   * The session, once Clerk is loaded and, if a user is signed in, they are logged in. Each call
   * gives the one session of the page load: Clerk is loaded, and the user logged in, once.
   */
  readonly session: () => Promise<Session>;
  /** The app's own origin, such as `https://itinerarywatch.com`. */
  readonly origin: string;
  /** The page's path, such as `/settings`. */
  readonly pathname: string;
  /** The browser's own time zone, an IANA name, or `undefined` when it gives none. */
  readonly browserZone: () => string | undefined;
  /**
   * Sends the browser to `path` on the app's own origin, as a full page load (E0.8-T03-S01): the
   * app has no navigation of its own. `main.ts` gives `location.assign`; tests record it.
   */
  readonly navigate: (path: string) => void;
}

/** Why a sign-in or sign-out could not start, in words. */
export const SWITCH_FAILED = "That did not work. Reload the page and try again.";

/** Send the browser to sign in, to come back to this page; the failure in words, if any. */
export async function signIn(context: Context): Promise<string | null> {
  const session = await context.session();
  if (session.kind === "unavailable") {
    return session.error;
  }
  try {
    await session.auth.signIn(returnUrl(context.origin, context.pathname));
    return null;
  } catch {
    return SWITCH_FAILED;
  }
}

/** Sign out, and send the browser to the signed-out `/`; the failure in words, if any. */
export async function signOut(context: Context): Promise<string | null> {
  const session = await context.session();
  if (session.kind === "unavailable") {
    return session.error;
  }
  try {
    await session.auth.signOut(returnUrl(context.origin, "/"));
    return null;
  } catch {
    return SWITCH_FAILED;
  }
}

/** The browser's time zone from `Intl`, or `undefined` when it names none. */
export function intlZone(): string | undefined {
  const zone: unknown = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return typeof zone === "string" && zone !== "" ? zone : undefined;
}

/** The header's state: whether to offer signing out, and the last failure, in words. */
export interface HeaderView {
  readonly signedIn: boolean;
  readonly error: string | null;
}

/** The header's state for `session`. */
export function headerOf(session: Session): HeaderView {
  return { signedIn: session.kind === "signedIn" || session.kind === "failed", error: null };
}

/** The header: offers signing out once a user is signed in, whether or not their login worked. */
export class Header {
  readonly #context: Context;
  readonly #show: (view: HeaderView) => void;

  public constructor(context: Context, show: (view: HeaderView) => void) {
    this.#context = context;
    this.#show = show;
  }

  /** Shows the header for the session, once it is known. */
  public async start(): Promise<void> {
    this.#show(headerOf(await this.#context.session()));
  }

  /** Signs out; shows the failure, if any. */
  public readonly signOut = async (): Promise<void> => {
    const error = await signOut(this.#context);
    if (error !== null) {
      this.#show({ signedIn: true, error });
    }
  };
}
