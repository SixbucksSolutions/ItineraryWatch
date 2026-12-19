import { describe, expect, it } from "vitest";

import { watchesOf } from "../src/api.ts";
import { fixture as empty } from "./look-fixture-empty.ts";
import { fixture as failed } from "./look-fixture-failed.ts";
import { fixture as loading } from "./look-fixture-loading.ts";
import { FIXTURES } from "./look-fixtures.ts";
import { PAGES } from "./look-pages.ts";
import { enter, isState, type StateName } from "./look-states.ts";
import { apiAnswer, type FakeAnswer, type FakeRequest, HOLD } from "./measure-fakes.ts";
import { WATCH_ID } from "./measure-world.ts";

const HEADERS = { "cache-control": "private, no-store" };
const BEARER = { authorization: "Bearer made-up", origin: "http://127.0.0.1:41000" };

function request(method: string, pathname: string): FakeRequest {
  return { method, origin: "https://api.example.com", pathname, query: {}, headers: BEARER };
}

/** The JSON of `answer`'s body. */
function bodyOf(answer: FakeAnswer | undefined): unknown {
  return JSON.parse(answer?.body ?? "null") as unknown;
}

/** Enter `state` as the look check does, by a page drawn in it, or none for `null`. */
function enterState(state: StateName | null): void {
  const page = PAGES.find((spec) => isState(spec) && spec.state === state);
  enter(page ?? { path: "/", signedIn: true, nav: [], rebuilt: true });
}

describe("the states' fixtures", () => {
  it("answer nothing in a page's loaded state", () => {
    enterState(null);
    for (const fixture of [empty, failed, loading]) {
      expect(fixture(request("GET", "/watches"), HEADERS)).toBeUndefined();
      expect(fixture(request("POST", "/login"), HEADERS)).toBeUndefined();
    }
  });

  it("hold every GET while loading, and leave the login to the world", () => {
    enterState("loading");
    expect(loading(request("GET", `/watches/${WATCH_ID}`), HEADERS)).toBe(HOLD);
    expect(loading(request("POST", "/login"), HEADERS)).toBeUndefined();
    expect(apiAnswer(request("POST", "/login"), FIXTURES)?.status).toBe(200);
  });

  it("fail every GET with the API's 500 in the failed state", () => {
    enterState("failed");
    const answer = failed(request("GET", "/settings-or-any"), HEADERS);
    expect(answer?.status).toBe(500);
    expect(bodyOf(answer)).toStrictEqual({
      error: "internal_error",
      message: "The request could not be completed.",
    });
    expect(failed(request("POST", "/login"), HEADERS)).toBeUndefined();
  });

  it("fail the login alone in the login-failed state", () => {
    enterState("login-failed");
    expect(failed(request("POST", "/login"), HEADERS)?.status).toBe(500);
    expect(failed(request("GET", "/watches"), HEADERS)).toBeUndefined();
  });

  it("answer no watches in the empty state, which the app's reader accepts", () => {
    enterState("empty");
    const answer = empty(request("GET", "/watches"), HEADERS);
    expect(answer?.status).toBe(200);
    const read = watchesOf(bodyOf(answer));
    expect(read?.watches).toStrictEqual([]);
  });
});

describe("the states' pages", () => {
  it("draw every state, each signed in but Clerk's", () => {
    const states = PAGES.filter((page) => isState(page));
    expect(new Set(states.map(({ state }) => state)).size).toBe(7);
    for (const page of states) {
      expect(page.signedIn).toBe(!page.state.startsWith("clerk-"));
      expect(page.ready).not.toBe("");
    }
  });
});
