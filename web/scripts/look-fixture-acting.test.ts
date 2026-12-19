import { describe, expect, it } from "vitest";

import { ACTING_KEY as APP_KEY, actingOf as storedActing } from "../src/acting.ts";
import { adminUsersOf } from "../src/admin-api.ts";
import { userOf, watchesOf } from "../src/api.ts";
import { sailingOfId } from "../src/sailing-history.ts";
import {
  ACTING_KEY,
  ACTING_PAGES,
  actingOf,
  ARNOLD,
  ENDED_PAGES,
  GONE,
  GONE_LONG,
  HAROLD,
  LONG,
  PEOPLE,
  storageOf,
} from "./look-acting.ts";
import { fixture } from "./look-fixture-acting.ts";
import { apiAnswer, type FakeAnswer, type FakeRequest } from "./measure-fakes.ts";
import { SAILING_ID, sailingId, WATCH_ID } from "./measure-world.ts";

const HEADERS = { "cache-control": "private, no-store" };
const BEARER = { authorization: "Bearer made-up", origin: "http://127.0.0.1:41000" };

function request(
  method: string,
  pathname: string,
  actAs?: string,
  query: Readonly<Record<string, string>> = {},
): FakeRequest {
  const headers = actAs === undefined ? BEARER : { ...BEARER, "x-act-as": actAs };
  return { method, origin: "https://api.example.com", pathname, query, headers };
}

/** The JSON of an answer with `status`. */
function body(answer: FakeAnswer | undefined, status = 200): unknown {
  expect(answer?.status).toBe(status);
  return JSON.parse(answer?.body ?? "null") as unknown;
}

describe("the acting fixture, read by the app's own readers", () => {
  it("answers GET /admin/users with the made-up people, by address", () => {
    const users = adminUsersOf(body(fixture(request("GET", "/admin/users"), HEADERS)));
    expect(users).toStrictEqual(PEOPLE);
    expect(PEOPLE.map(({ email }) => email)).toStrictEqual(
      PEOPLE.map(({ email }) => email).toSorted(),
    );
  });

  it("answers GET /users/{id} with the acted user, never an admin", () => {
    for (const person of PEOPLE) {
      const user = userOf(body(fixture(request("GET", `/users/${person.id}`, person.id), HEADERS)));
      expect(user).toEqual(expect.objectContaining({ id: person.id, admin: false }));
    }
  });

  it("answers the sailing for the acted user's ?user=, and Arnold's empty watches", () => {
    const sailing = fixture(
      request("GET", `/sailings/${SAILING_ID}`, HAROLD.id, { user: HAROLD.id }),
      HEADERS,
    );
    expect(sailingOfId(SAILING_ID)(body(sailing))).toBeDefined();
    // The world answers no other sailing's history, since a watch's page reads none (D269).
    const listed = sailingId("norwegian", 1);
    const other = fixture(
      request("GET", `/sailings/${listed}`, HAROLD.id, { user: HAROLD.id }),
      HEADERS,
    );
    expect(other).toBeUndefined();
    const watches = watchesOf(body(fixture(request("GET", "/watches", ARNOLD.id), HEADERS)));
    expect(watches?.watches).toStrictEqual([]);
  });

  it("leaves the acted user's other reads to the world, which the app reads", () => {
    expect(fixture(request("GET", "/watches", HAROLD.id), HEADERS)).toBeUndefined();
    const watches = watchesOf(body(apiAnswer(request("GET", "/watches", HAROLD.id), [fixture])));
    expect(watches?.watches.map(({ id }) => id)).toContain(WATCH_ID);
  });

  it("is the one 404 for the admin routes and POST /login while acting, and anyone else", () => {
    expect(fixture(request("GET", "/admin/users", HAROLD.id), HEADERS)?.status).toBe(404);
    expect(fixture(request("GET", "/admin/searches", LONG.id), HEADERS)?.status).toBe(404);
    expect(fixture(request("POST", "/login", HAROLD.id), HEADERS)?.status).toBe(404);
    const stranger = "9c4d5e6f-7a8b-4c9d-8e0f-2a3b4c5d6e7f";
    expect(fixture(request("GET", "/watches", stranger), HEADERS)?.status).toBe(404);
  });

  it("reads GONE at the login, and answers every later call for them with the one 404", () => {
    const user = userOf(body(fixture(request("GET", `/users/${GONE.id}`, GONE.id), HEADERS)));
    expect(user).toStrictEqual({ id: GONE.id, timeZone: null, admin: false });
    expect(fixture(request("GET", "/watches", GONE.id), HEADERS)?.status).toBe(404);
    expect(fixture(request("POST", "/watches", GONE.id), HEADERS)?.status).toBe(404);
    expect(PEOPLE).not.toContain(GONE);
    expect(fixture(request("GET", "/watches", GONE_LONG.id), HEADERS)?.status).toBe(404);
  });

  it("leaves every call without the header but GET /admin/users to the world", () => {
    expect(fixture(request("POST", "/login"), HEADERS)).toBeUndefined();
    expect(fixture(request("GET", "/watches"), HEADERS)).toBeUndefined();
  });

  it("loads each page on which acting ends acting as GONE, and draws it with no bar", () => {
    const stored = ENDED_PAGES.map((page) => storedActing(storageOf(page)[ACTING_KEY]));
    expect(stored).toStrictEqual([GONE, GONE_LONG]);
    expect(ENDED_PAGES.map((page) => actingOf(page))).toStrictEqual(ENDED_PAGES.map(() => null));
  });

  it("stores acting as the app reads it", () => {
    expect(ACTING_KEY).toBe(APP_KEY);
    const stored = ACTING_PAGES.map((page) => storedActing(storageOf(page)[ACTING_KEY]));
    expect(stored).toStrictEqual(ACTING_PAGES.map(({ acting }) => acting));
  });
});
