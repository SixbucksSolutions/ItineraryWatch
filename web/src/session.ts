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
import type { Api, User } from "./api.ts";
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
  | { readonly kind: "signedIn"; readonly auth: Auth; readonly api: Api; readonly user: User };

/**
 * Start the session: wait for `loading()`, Clerk loaded, and log in through the API when it reports
 * a signed-in user. The API's client is built over `auth`'s tokens by `apiOf`.
 */
export async function startSession(
  loading: () => Promise<Auth>,
  apiOf: (auth: Auth) => Api,
): Promise<Session> {
  let auth: Auth;
  try {
    auth = await loading();
  } catch {
    return { kind: "unavailable", error: UNAVAILABLE };
  }
  if (!auth.isSignedIn()) {
    return { kind: "signedOut", auth };
  }
  const api = apiOf(auth);
  const login = await api.login();
  return login.ok
    ? { kind: "signedIn", auth, api, user: login.value }
    : { kind: "failed", auth, error: login.error, signIn: login.signIn };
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
