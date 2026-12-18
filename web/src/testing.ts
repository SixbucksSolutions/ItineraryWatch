// Fakes for the unit tests (E0.8-T02-S01): an API behind a fake `fetch`, and a page's context over
// `fake-clerk.ts`' Clerk. No test loads Clerk's package or makes a request. RFC 2119 keywords; the
// capitals are load-bearing: **every value here MUST be made up**, with `example.com` addresses,
// made-up UUIDs and zones that are not the family's.
import { type ActingStore, actingStoreOf, type StorageLike } from "./acting.ts";
import { type Api, apiClient, type Fetch, type Send } from "./api.ts";
import { type Auth, authOf, type ClerkLike } from "./auth.ts";
import type { Context } from "./context.ts";
import { startSession } from "./session.ts";

/** The fake API's origin. */
export const API_ORIGIN = "https://api.example.com";

/** The fake app's origin. */
export const APP_ORIGIN = "https://app.example.com";

/** A made-up user id, a UUIDv4. */
export const USER_ID = "3f2b8c1e-5a4d-4e6f-9b7a-1c2d3e4f5a6b";

/** A made-up sailing's id, a UUIDv4 (D140). */
export const SAILING_ID = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

/** A second made-up sailing's id, a UUIDv4. */
export const OTHER_SAILING_ID = "c56a4180-65aa-42ec-a945-5fd21dec0538";

/** One request the fake `fetch` was sent. */
export interface Sent {
  readonly url: string;
  readonly method: string;
  readonly authorization: string | null;
  readonly contentType: string | null;
  /**
   * The `X-Act-As` header, or `undefined` when the request carried none (E0.12-T03-S05), so that a
   * test's `toEqual` of a request sent without it need not name it.
   */
  readonly actAs: string | undefined;
  readonly body: unknown;
}

/** An answer the fake `fetch` gives: a status and a JSON body or a text, or a network failure. */
export type Answer =
  { readonly status: number; readonly body?: unknown; readonly text?: string } | "offline";

/** A fake `fetch` that records each request and gives the next of `answers`. */
export class FakeFetch {
  public readonly sent: Sent[] = [];
  readonly #answers: Answer[];

  public constructor(...answers: readonly Answer[]) {
    this.#answers = [...answers];
  }

  /** Queues more answers. */
  public answer(...answers: readonly Answer[]): void {
    this.#answers.push(...answers);
  }

  public readonly fetch: Fetch = (url: string, init: Send) => {
    this.sent.push({
      url,
      method: init.method,
      authorization: init.headers.Authorization,
      contentType: init.headers["Content-Type"] ?? null,
      actAs: init.headers["X-Act-As"],
      body: init.body === undefined ? undefined : (JSON.parse(init.body) as unknown),
    });
    const answer = this.#answers.shift();
    if (answer === undefined) {
      return Promise.reject(new Error("The fake fetch has no answer left."));
    }
    if (answer === "offline") {
      return Promise.reject(new TypeError("Failed to fetch"));
    }
    const text = answer.text ?? (answer.body === undefined ? "" : JSON.stringify(answer.body));
    // A 204 MUST have no body at all, or `Response` refuses it (E0.8-T03-S01).
    return Promise.resolve(new Response(text === "" ? null : text, { status: answer.status }));
  };
}

/** A user's JSON as the API answers it, its address made up, an admin only when `admin` says so. */
export function userJson(
  timeZone: string | null,
  admin: unknown = false,
): Readonly<Record<string, unknown>> {
  return { id: USER_ID, email: "someone@example.com", timeZone, admin };
}

/** The API's client over `send`, with tokens from `auth`, acting as `acting` holds, if given. */
export function fakeApi(auth: Auth, send: Fetch, acting?: ActingStore): Api {
  return apiClient(API_ORIGIN, auth.token, send, acting);
}

/** A tab's `sessionStorage`, in memory, for the tests: what it holds is `items`. */
export interface FakeStorage extends StorageLike {
  readonly items: ReadonlyMap<string, string>;
}

/** An empty `FakeStorage`. */
export function fakeStorage(): FakeStorage {
  const items = new Map<string, string>();
  return {
    items,
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => {
      items.set(key, value);
    },
    removeItem: (key) => {
      items.delete(key);
    },
  };
}

/**
 * A page's context over a fake Clerk, or one that could not be loaded, and a fake `fetch`, at
 * `pathname`, in a browser whose zone is `browserZone`, or names none when it is `null`. Each path
 * the page sends the browser to is given to `navigate`.
 */
export function fakeContext(
  clerk: ClerkLike | "unavailable",
  send: Fetch,
  pathname = "/",
  browserZone: string | null = "Asia/Tokyo",
  navigate: (path: string) => void = ignore,
  acting: ActingStore = actingStoreOf(fakeStorage(), ignore),
): Context {
  const session = startSession(
    () =>
      clerk === "unavailable"
        ? Promise.reject(new Error("Clerk could not be loaded."))
        : Promise.resolve(authOf(clerk)),
    (auth) => fakeApi(auth, send, acting),
    acting,
  );
  return {
    session: () => session,
    origin: APP_ORIGIN,
    pathname,
    browserZone: () => browserZone ?? undefined,
    navigate,
    acting,
  };
}

/** A function that ignores what it is given, for a page whose views a test does not read. */
export function ignore(): void {
  // Nothing: the test reads the fakes, not the views.
}
