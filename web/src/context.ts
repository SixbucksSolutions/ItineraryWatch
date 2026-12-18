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
  /** The app's own origin, such as `https://example.com`. */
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

/** A link in the header's navigation, and whether it is the page shown. */
export interface NavLink {
  readonly href: string;
  readonly text: string;
  /** `"page"` on the link to the page shown, for `aria-current`, and `undefined` on the others. */
  readonly current: "page" | undefined;
}

/**
 * The header's links for a signed-in user on `pathname` (E0.12-T02-S02, the mock): "Your watches"
 * and "Settings", and "Admin" for an admin alone, as `/` showed it before (E0.9-T03-S01). The link
 * to the page shown is marked as the current one.
 */
export function navLinks(pathname: string, admin: boolean): readonly NavLink[] {
  const link = (href: string, text: string): NavLink => ({
    href,
    text,
    current: href === pathname ? "page" : undefined,
  });
  const links = [link("/", "Your watches"), link("/settings", "Settings")];
  return admin ? [...links, link("/admin", "Admin")] : links;
}

/**
 * The links whose space the header holds from the start, drawn but not seen (D262): an admin's, the
 * most a header holds. So the header's height is the signed-in one before the session is known, at
 * every width and text size, and stays so for anyone signed out or not an admin: nothing moves.
 */
export function reservedLinks(pathname: string): readonly NavLink[] {
  return navLinks(pathname, true);
}

/** The header's state: its links, whether to offer signing out, and the last failure, in words. */
export interface HeaderView {
  /**
   * Whether the session is known. Until it is, the shell draws neither the page nor the footer
   * (E0.12-T03-S01, D260): the header's links, which take a second row on a phone, would otherwise
   * push a page already drawn down the screen, a layout shift.
   */
  readonly known: boolean;
  readonly signedIn: boolean;
  readonly links: readonly NavLink[];
  readonly error: string | null;
}

/** The header before the session is known: the wordmark alone, so that nothing is drawn twice. */
export const HEADER_LOADING: HeaderView = { known: false, signedIn: false, links: [], error: null };

/** The header of a visitor who is not signed in: the wordmark alone. */
export const HEADER_SIGNED_OUT: HeaderView = {
  known: true,
  signedIn: false,
  links: [],
  error: null,
};

/** The header's state for `session` on `pathname`. */
export function headerOf(session: Session, pathname: string): HeaderView {
  if (session.kind === "signedIn") {
    return {
      known: true,
      signedIn: true,
      links: navLinks(pathname, session.user.admin),
      error: null,
    };
  }
  if (session.kind === "failed") {
    return { known: true, signedIn: true, links: navLinks(pathname, false), error: null };
  }
  return HEADER_SIGNED_OUT;
}

/**
 * The header: its links, and signing out, once a user is signed in, whether or not their login
 * worked; "Admin" only once the login said the user is an admin.
 */
export class Header {
  readonly #context: Context;
  readonly #show: (view: HeaderView) => void;

  public constructor(context: Context, show: (view: HeaderView) => void) {
    this.#context = context;
    this.#show = show;
  }

  /** Shows the header for the session, once it is known. */
  public async start(): Promise<void> {
    this.#show(headerOf(await this.#context.session(), this.#context.pathname));
  }

  /** Signs out; shows the failure, if any. */
  public readonly signOut = async (): Promise<void> => {
    const error = await signOut(this.#context);
    if (error !== null) {
      this.#show({ ...headerOf(await this.#context.session(), this.#context.pathname), error });
    }
  };
}
