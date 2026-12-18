// What the API's client puts in each request (E0.8-T02-S01, E0.12-T03-S05; D106, D252). RFC 2119
// keywords; the capitals are load-bearing.
//
// - **Each request carries a fresh token**, as `Authorization: Bearer` (D106), and with a body its
//   type, JSON.
// - **While an admin acts as another user, every call sends `X-Act-As: <their id>`, except
//   `POST /login`, which MUST never carry it** (D252), and `GET /sailings/{id}`'s `?user=` names
//   them (D125). `api.ts` reads both from `acting.ts`' store, once for each call. **A 404 to a call
//   that carried the header ends acting** (D256), and the next page drawn says so (D264,
//   `acting-ended.ts`): the API answers every refused act-as request with the one 404, and the web
//   app cannot tell which it was.

import type { Result } from "./api.ts";

/** A call as the client makes it: `Call`'s, with whom it acts as, or `null` for nobody. */
export type Request = <T>(
  method: string,
  path: string,
  body: unknown,
  read: (value: unknown) => T | undefined,
  actAs: string | null,
) => Promise<Result<T>>;

/**
 * The headers the client sends: the token, with a body its type, and while an admin acts as another
 * user, that user's id.
 */
export type SendHeaders = {
  readonly Authorization: string;
  readonly "Content-Type"?: string;
  readonly "X-Act-As"?: string;
};

/** What the client puts in a request: its method, its headers and, for a change, its JSON. */
export interface Send {
  readonly method: string;
  readonly headers: SendHeaders;
  readonly body?: string;
}

/** The one `fetch` the client uses, given `globalThis.fetch`; tests give a fake. */
export type Fetch = (url: string, init: Send) => Promise<Response>;

/** A request before its token: its method, its body if any, and whom it acts as, if anyone. */
export type Unsent = (token: string) => Send;

/** A request's `method`, with `body` as JSON if any, and acting as `actAs` if not `null`. */
export function initOf(method: string, body: unknown, actAs: string | null): Unsent {
  return (token) => {
    const headers: SendHeaders = {
      Authorization: `Bearer ${token}`,
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
      ...(actAs === null ? {} : { "X-Act-As": actAs }),
    };
    return body === undefined
      ? { method, headers }
      : { method, headers, body: JSON.stringify(body) };
  };
}

/**
 * What became of a request: no token, as the sign-in has ended or no one is signed in; no answer;
 * or the answer's status and its body's JSON, `undefined` when it has none.
 */
export type Sent =
  | { readonly kind: "sessionEnded" | "signedOut" | "network" }
  | { readonly kind: "answer"; readonly status: number; readonly json: unknown };

/** Sends `unsent` to `url` through `send`, with a fresh token from `tokens`. */
export async function sendOnce(
  url: string,
  tokens: () => Promise<string | null>,
  send: Fetch,
  unsent: Unsent,
): Promise<Sent> {
  let token: string | null;
  try {
    token = await tokens();
  } catch {
    return { kind: "sessionEnded" };
  }
  if (token === null) {
    return { kind: "signedOut" };
  }
  let response: Response;
  try {
    response = await send(url, unsent(token));
  } catch {
    return { kind: "network" };
  }
  let json: unknown;
  try {
    json = (await response.json()) as unknown;
  } catch {
    json = undefined;
  }
  return { kind: "answer", status: response.status, json };
}
