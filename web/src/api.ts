// The API's client for the web app (E0.8-T02-S01, D104, D106, D113).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **Each call fetches a fresh token first**, from `tokens`, and sends it as
//   `Authorization: Bearer`: a token lives 60 seconds (D106). **This module MUST NOT keep, log or
//   show a token**; it is put in the one request's headers and dropped.
// - **Every failure is a sentence for a person**, never the API's JSON or its own message: the
//   status and the error's code (`{"error", "message"}`, `crates/README.md`) are mapped to words
//   here. A network failure, a refused token and an answer of the wrong shape are too.
// - **A token Clerk does not give, `null` or a rejection, is a sign-in that has ended**, not a
//   network failure: its failure carries `signIn`, so that the page offers "Sign in".
// - **Only what a page shows is kept from an answer**: a user's id, time zone and whether they are
//   an admin, never their address;
//   a watch's id, title and searches; and what `watch-api.ts`' readers keep of its sailings.
// - **While an admin acts as another user, every call but `POST /login` acts as them**
//   (E0.12-T03-S05, D252): `api-send.ts` says how.

import type { ActingStore } from "./acting.ts";
import { type AdminApi, adminCalls } from "./admin-api.ts";
import { type Fetch, initOf, sendOnce } from "./api-send.ts";
import { type ChecksFacts, checksFactsOf } from "./checks-facts.ts";
import { type Call, type WatchApi, watchCalls } from "./watch-api.ts";
import { type SailingHistory, sailingHistoryPath, sailingOfId } from "./sailing-history.ts";

export type { Fetch, Send, SendHeaders } from "./api-send.ts";

/**
 * The caller's own user: its id, the one `POST /login` returns (D104), its time zone, and whether
 * it is an admin (E0.9-T01-S03), which only the JSON value `true` makes it.
 */
export interface User {
  readonly id: string;
  readonly timeZone: string | null;
  readonly admin: boolean;
}

/** A watch as the home page lists it. */
export interface WatchSummary {
  readonly id: string;
  readonly title: string;
}

/** `GET /watches`' answer: the caller's watches, and the checks' two facts (D247). */
export interface WatchList extends ChecksFacts {
  readonly watches: readonly WatchSummary[];
}

/**
 * A call's outcome: its value, or why it failed, in words, with `signIn` set when the failure is
 * that no one is signed in any more, so that the page offers "Sign in", and `notFound` set when
 * the answer was the API's one 404 (D113). **A page MUST tell a 404 by `notFound`, never by its
 * words** (D137 2), so that changing a sentence can never change what a page does.
 */
export type Result<T> =
  | { readonly ok: true; readonly value: T }
  | {
      readonly ok: false;
      readonly error: string;
      readonly signIn: boolean;
      readonly notFound: boolean;
    };

/**
 * The API's routes the web app calls so far, the watches' from `watch-api.ts` (E0.8-T03-S01) and
 * the admin routes from `admin-api.ts` (E0.9-T03-S01).
 */
export interface Api extends WatchApi, AdminApi {
  /** `POST /login`: the caller's user, made on the first login. */
  readonly login: () => Promise<Result<User>>;
  /** `GET /users/{id}`: the caller's own user. */
  readonly user: (id: string) => Promise<Result<User>>;
  /** `PATCH /users/{id}`: sets the caller's time zone, or clears it with `null`. */
  readonly setTimeZone: (id: string, zone: string | null) => Promise<Result<User>>;
  /** `GET /watches`: the caller's watches, and when the checks last ran (E0.12-T02-S03). */
  readonly watches: () => Promise<Result<WatchList>>;
  /**
   * `GET /sailings/{id}?user={userId}` (E0.8-T03-S02, E0.8-T06-S01): the history of the sailing
   * `id`, a UUIDv4 (D140), for the caller's own user `user`, the id `POST /login` returned (D125).
   */
  readonly sailing: (id: string, user: string) => Promise<Result<SailingHistory>>;
}

/** The words for each failure the client can meet. */
export const WORDS = {
  signedOut: "You are signed out. Sign in to continue.",
  sessionEnded: "Your sign-in has ended. Sign in again.",
  network: "ItineraryWatch could not be reached. Check your connection and try again.",
  unauthorized: "Your sign-in could not be checked. Sign out, then sign in again.",
  notFound: "That was not found.",
  noUser: "Your account is not set up yet. Sign out, then sign in again.",
  invalidTimeZone:
    "That is not a time zone ItineraryWatch knows. Use a name from the IANA time zone database, such as Europe/Lisbon.",
  refused: "ItineraryWatch refused that request.",
  busy: "ItineraryWatch is busy. Try again in a moment.",
  server: "ItineraryWatch could not answer just now. Try again later.",
  unexpected: "ItineraryWatch gave an answer this page does not understand. Try again later.",
  // A watch's 400s (E0.8-T03-S01), each a sentence a person can act on.
  invalidBody: "ItineraryWatch could not read that form. Reload the page and try again.",
  invalidTitle:
    "Give the watch a title of 1 to 100 characters that is not only spaces and holds no tab or other control character.",
  noSearches: "Enter a search URL for at least one cruise line.",
  twoSearchesForOneLine: "A watch can hold only one search for each cruise line.",
  unsupportedCruiseLine:
    "ItineraryWatch does not read that cruise line. Use Celebrity Cruises or Norwegian Cruise Line.",
  invalidSearch:
    "One of the search URLs is not a search on its own cruise line's site. Run the search on www.celebritycruises.com for Celebrity Cruises or www.ncl.com for Norwegian Cruise Line, then copy the whole address from your browser.",
  // The admin settings' 400s (E0.9-T03-S01, D150): the page sends only what it read or stored, so
  // each is a sentence that says to reload.
  invalidSettings: "ItineraryWatch could not read those settings. Reload the page and try again.",
  reminderDaysOutOfRange:
    "Choose reminders every day, every 2 to 30 days, or never. Reload the page and try again.",
  unsupportedLine:
    "One of the paused cruise lines is not one ItineraryWatch reads. Reload the page and try again.",
  duplicateLine: "A cruise line can be paused only once. Reload the page and try again.",
} as const;

/**
 * The words for each 400 a watch's body (E0.8-T03-S01) or the admin settings' (E0.9-T03-S01) can
 * get, by its error's code. The API's own message MUST NOT be shown.
 */
const REFUSALS: ReadonlyMap<string, string> = new Map([
  ["invalid_body", WORDS.invalidBody],
  ["invalid_title", WORDS.invalidTitle],
  ["no_searches", WORDS.noSearches],
  ["two_searches_for_one_line", WORDS.twoSearchesForOneLine],
  ["unsupported_cruise_line", WORDS.unsupportedCruiseLine],
  ["invalid_search", WORDS.invalidSearch],
  // `PATCH /admin/settings`' (E0.9-T02-S01): `invalid_body` is the watches' too.
  ["missing_field", WORDS.invalidSettings],
  ["unknown_field", WORDS.invalidSettings],
  ["wrong_type", WORDS.invalidSettings],
  ["invalid_settings", WORDS.invalidSettings],
  ["reminder_days_out_of_range", WORDS.reminderDaysOutOfRange],
  ["unsupported_line", WORDS.unsupportedLine],
  ["duplicate_line", WORDS.duplicateLine],
]);

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `value`'s fields, or none when it is not a JSON object. */
function fieldsOf(value: unknown): Readonly<Record<string, unknown>> {
  return isRecord(value) ? value : {};
}

/**
 * A user from `value`, an answer's JSON, or `undefined` when it is not one. **Only `admin: true`
 * makes an admin**: a missing `admin`, `false`, `null` or any other value is not one (the epic).
 */
export function userOf(value: unknown): User | undefined {
  const { id, timeZone = null, admin } = fieldsOf(value);
  if (typeof id !== "string" || id === "") {
    return undefined;
  }
  if (timeZone !== null && typeof timeZone !== "string") {
    return undefined;
  }
  return { id, timeZone, admin: admin === true };
}

/**
 * The watches and the checks' two facts from `value`, `GET /watches`' JSON, or `undefined` when it
 * is not that, **an answer without the facts included** (E0.12-T02-S03, D247).
 */
export function watchesOf(value: unknown): WatchList | undefined {
  const { watches } = fieldsOf(value);
  const facts = checksFactsOf(value);
  if (!Array.isArray(watches) || facts === undefined) {
    return undefined;
  }
  const found: WatchSummary[] = [];
  for (const watch of watches as readonly unknown[]) {
    const { id, title } = fieldsOf(watch);
    if (typeof id !== "string" || typeof title !== "string") {
      return undefined;
    }
    found.push({ id, title });
  }
  return { watches: found, ...facts };
}

/** The words for a failed answer's `status` and its error's `code`, if its body named one. */
export function wordsFor(status: number, code: string | undefined): string {
  if (status === 401) {
    return WORDS.unauthorized;
  }
  if (status === 404) {
    return WORDS.notFound;
  }
  if (status === 400 && code === "invalid_time_zone") {
    return WORDS.invalidTimeZone;
  }
  const refusal = status === 400 && code !== undefined ? REFUSALS.get(code) : undefined;
  if (refusal !== undefined) {
    return refusal;
  }
  if (status === 409 && code === "no_user") {
    return WORDS.noUser;
  }
  if (status === 429) {
    return WORDS.busy;
  }
  if (status >= 500) {
    return WORDS.server;
  }
  return WORDS.refused;
}

/** The path of the user `id`, its id one encoded path segment. */
function userPath(id: string): string {
  return `/users/${encodeURIComponent(id)}`;
}

/** The outcome of an answer with `status` and `json`, its body's JSON, which `read` reads. */
function outcomeOf<T>(
  status: number,
  json: unknown,
  read: (value: unknown) => T | undefined,
): Result<T> {
  if (status < 200 || status > 299) {
    const { error } = fieldsOf(json);
    return {
      ok: false,
      error: wordsFor(status, typeof error === "string" ? error : undefined),
      signIn: false,
      notFound: status === 404,
    };
  }
  const value = read(json);
  return value === undefined
    ? { ok: false, error: WORDS.unexpected, signIn: false, notFound: false }
    : { ok: true, value };
}

/** A call as the client makes it: `Call`'s, with whom it acts as, or `null` for nobody. */
type Request = <T>(
  method: string,
  path: string,
  body: unknown,
  read: (value: unknown) => T | undefined,
  actAs: string | null,
) => Promise<Result<T>>;

/**
 * The client's one way to call the API at `origin`, with a fresh token from `tokens`, through
 * `send`; a 404 to a call that acted as someone ends `acting` (D256).
 */
function requestOf(
  origin: string,
  tokens: () => Promise<string | null>,
  send: Fetch,
  acting: ActingStore | undefined,
): Request {
  return async (method, path, body, read, actAs) => {
    const sent = await sendOnce(`${origin}${path}`, tokens, send, initOf(method, body, actAs));
    if (sent.kind !== "answer") {
      const signIn = sent.kind !== "network";
      return { ok: false, error: WORDS[sent.kind], signIn, notFound: false };
    }
    if (actAs !== null && sent.status === 404) {
      acting?.lose();
    }
    return outcomeOf(sent.status, sent.json, read);
  };
}

/**
 * Return the client of the API at `origin`, which gets each call's token from `tokens` just
 * before it is sent, and sends it with `send`. While `acting` holds a user, each call but
 * `POST /login` acts as them.
 */
export function apiClient(
  origin: string,
  tokens: () => Promise<string | null>,
  send: Fetch,
  acting?: ActingStore,
): Api {
  const request = requestOf(origin, tokens, send, acting);
  /** The id of the user acted as, read once for the one call; `null` when not acting. */
  const actedId = (): string | null => acting?.current()?.id ?? null;
  const call: Call = (method, path, body, read) => request(method, path, body, read, actedId());
  /** `?user=` and `X-Act-As` name the same user, read once (D125, D252). */
  const sailing = (id: string, user: string, actAs = actedId()): Promise<Result<SailingHistory>> =>
    request("GET", sailingHistoryPath(id, actAs ?? user), undefined, sailingOfId(id), actAs);

  return {
    // **Never with `X-Act-As`** (D252): the login is the admin's own, and the API refuses it.
    login: () => request("POST", "/login", undefined, userOf, null),
    user: (id) => call("GET", userPath(id), undefined, userOf),
    setTimeZone: (id, zone) => call("PATCH", userPath(id), { timeZone: zone }, userOf),
    watches: () => call("GET", "/watches", undefined, watchesOf),
    sailing: (id, user) => sailing(id, user),
    ...watchCalls(call),
    ...adminCalls(call),
  };
}
