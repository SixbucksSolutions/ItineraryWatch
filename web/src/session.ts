// The app's session for one page load: Clerk loaded, then `POST /login` when a user is signed in
// (E0.8-T02-S01, D104). RFC 2119 keywords; the capitals are load-bearing.
//
// - **`POST /login` is called once on each page load on which Clerk reports a signed-in user**,
//   before any other call, since its answer holds the user's id that `/users/{id}` and later
//   `?user=` (D125) need. The app stores nothing of its own (the epic), so the id is not kept
//   between page loads, and every load logs in again. That meets "after each sign-in": the Account
//   Portal returns the user to a page load.
// - **A sign-in that cannot be checked is not a sign-out**: a failed login leaves the user signed
//   in at Clerk, with the failure in words, so they can sign out and in again.
// - **While the tab's admin acts as another user** (E0.12-T03-S05; D212, D238, D252), the session's
//   user is the acted user, as `GET /users/{id}` answers them with `X-Act-As`, never an admin, so
//   that every page is the one they have, in their time zone, and Admin is hidden. **That read is
//   sent at once with `POST /login`, which never carries the header**, so acting adds no round trip
//   before a page's first data (D253). A login that is not an admin's, or a signed-out visit, ends
//   acting, and so does the read's 404 (D256, `api.ts`).
import type { Acting, ActingStore } from "./acting.ts";
import type { Api, Result, User } from "./api.ts";
import type { Auth } from "./auth.ts";

/** Why Clerk could not be loaded, in words. */
export const UNAVAILABLE =
  "Signing in is not available just now. Reload the page, or try again later.";

/** The session as a page sees it. */
export type Session =
  | { readonly kind: "unavailable"; readonly error: string }
  | { readonly kind: "signedOut"; readonly auth: Auth }
  | {
      readonly kind: "failed";
      readonly auth: Auth;
      readonly error: string;
      /** Whether the login failed because no one is signed in any more: "Sign in" is offered. */
      readonly signIn: boolean;
    }
  | {
      readonly kind: "signedIn";
      readonly auth: Auth;
      readonly api: Api;
      /** The user the pages are for: the caller's own, or the user an admin acts as. */
      readonly user: User;
      /** Whom the admin acts as, present only while they do (E0.12-T03-S05). */
      readonly acting?: Acting;
    };

/** The session for a failed login, or a failed read of the user acted as. */
function failedOf(auth: Auth, failed: Extract<Result<unknown>, { ok: false }>): Session {
  return { kind: "failed", auth, error: failed.error, signIn: failed.signIn };
}

/**
 * Start the session: wait for `loading()`, Clerk loaded, and log in through the API when it reports
 * a signed-in user. The API's client is built over `auth`'s tokens by `apiOf`. While `acting` holds
 * a user, the session is theirs, read at once with the login.
 */
export async function startSession(
  loading: () => Promise<Auth>,
  apiOf: (auth: Auth) => Api,
  acting?: ActingStore,
): Promise<Session> {
  let auth: Auth;
  try {
    auth = await loading();
  } catch {
    return { kind: "unavailable", error: UNAVAILABLE };
  }
  if (!auth.isSignedIn()) {
    // Signing out ends acting, wherever it was done.
    acting?.end();
    return { kind: "signedOut", auth };
  }
  const api = apiOf(auth);
  const as = acting?.current() ?? null;
  if (as === null) {
    const login = await api.login();
    return login.ok ? { kind: "signedIn", auth, api, user: login.value } : failedOf(auth, login);
  }
  const [login, acted] = await Promise.all([api.login(), api.user(as.id)]);
  if (!login.ok) {
    return failedOf(auth, login);
  }
  if (!login.value.admin) {
    // Only an admin acts. The acted read's 404 MAY have left the note that acting was lost: a
    // caller who is no admin never sees it, nor the address it holds (D264).
    acting?.end();
    acting?.takeEnded();
    return { kind: "signedIn", auth, api, user: login.value };
  }
  if (!acted.ok && acted.notFound) {
    // The API's one 404 has ended acting already, leaving its note (`api.ts`, D256, D264). The page
    // is drawn as the admin's own, so it takes that as what it is drawn for, and is not reloaded.
    acting?.adopt();
    return { kind: "signedIn", auth, api, user: login.value };
  }
  if (!acted.ok) {
    return failedOf(auth, acted);
  }
  return { kind: "signedIn", auth, api, user: { ...acted.value, admin: false }, acting: as };
}

/** How long a page waits for the session, in milliseconds (D262). */
export const SESSION_WAIT_MS = 10_000;

/**
 * `session`, or, if it has not settled within `wait` milliseconds, Clerk unavailable, with its
 * words (D262): a Clerk that never answers then cannot hide a page and its footer for good, and
 * the page is drawn as when Clerk could not be loaded, with no "Sign in".
 */
export async function boundedSession(
  session: Readonly<Promise<Session>>,
  wait = SESSION_WAIT_MS,
): Promise<Session> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<Session>((settle) => {
    timer = setTimeout(() => {
      settle({ kind: "unavailable", error: UNAVAILABLE });
    }, wait);
  });
  try {
    return await Promise.race([session, late]);
  } finally {
    clearTimeout(timer);
  }
}
