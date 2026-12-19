// The look check's fixture for a page whose read fails, and for a failed login (E0.12-T04-S02,
// D257, D260). RFC 2119 keywords; the capitals are load-bearing.
//
// - **In the `failed` state, every `GET` to the API is the API's 500**, `{"error":
//   "internal_error", "message": "The request could not be completed."}`, as its store's error is
//   answered (`crates/README.md`, `api-lambda`), so that each page draws its own failure.
// - **In the `login-failed` state, `POST /login` is that 500**: the session fails, and the page is
//   D260's failed page, on which the user was not signed out.
// - In every other state it answers nothing.
import { type FakeAnswer, type FakeRequest, type Fixture, json } from "./measure-fakes.ts";
import { stateNow } from "./look-states.ts";

/** The API's 500 for a store's error. */
const INTERNAL = {
  error: "internal_error",
  message: "The request could not be completed.",
} as const;

function answer(
  request: Readonly<FakeRequest>,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined {
  const state = stateNow();
  const fails =
    (state === "failed" && request.method === "GET") ||
    (state === "login-failed" && request.method === "POST" && request.pathname === "/login");
  return fails ? json(500, INTERNAL, headers) : undefined;
}

export const fixture: Fixture = answer;
