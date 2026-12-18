// What every page is given, and the sign-in and sign-out every page offers (E0.8-T02-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// `main.ts` builds one `Context` for the page load; `App.svelte` and each page wire their state to
// it. **Signing in comes back to the page it started on, and signing out to the signed-out `/`**,
// each on the app's own origin (`auth.ts`' `returnUrl`).
import type { Acting, ActingStore } from "./acting.ts";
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
  /**
   * Whom the tab's admin acts as, kept in the tab's `sessionStorage` (E0.12-T03-S05, D238), which
   * the session, the API's client and the bar share.
   */
  readonly acting: ActingStore;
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
    // Signing out ends acting too (D212, D238), once it has worked: a sign-out that failed keeps
    // the page, its bar and its note as they were. Should the browser leave first, the signed-out
    // page ends it (`session.ts`).
    context.acting.end();
    return null;
  } catch {
    return SWITCH_FAILED;
  }
}

/** Act as `user`, for this tab, and open their home (D212, D214): "Act as this person". */
export function actAs(context: Context, user: Acting): void {
  context.acting.start(user);
  context.navigate("/");
}

/** Stop acting, and go back to `/admin` (D212): the bar's Stop. */
export function stopActing(context: Context): void {
  context.acting.end();
  context.navigate("/admin");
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
 * to the page shown is marked as the current one. "Sign out" is not among them (E0.12-T03-S04).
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

/** The header's state: whether its links are drawn, and the links. */
export interface HeaderView {
  readonly signedIn: boolean;
  readonly links: readonly NavLink[];
}

/** The header before the session is known: the wordmark alone, so that nothing is drawn twice. */
export const HEADER_LOADING: HeaderView = { signedIn: false, links: [] };

/** The header's state for `session` on `pathname`. */
export function headerOf(session: Session, pathname: string): HeaderView {
  if (session.kind === "signedIn") {
    return { signedIn: true, links: navLinks(pathname, session.user.admin) };
  }
  if (session.kind === "failed") {
    return { signedIn: true, links: navLinks(pathname, false) };
  }
  return HEADER_LOADING;
}

/**
 * The header: its links, once a user is signed in, whether or not their login worked; "Admin" only
 * once the login said the user is an admin. **It holds no "Sign out"**: that is on `/settings`
 * alone (E0.12-T03-S04, D250).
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
}
