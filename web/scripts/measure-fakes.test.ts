import { describe, expect, it } from "vitest";

import { adminLinesOf, adminSearchesOf, adminSettingsOf, adminUsersOf } from "../src/admin-api.ts";
import { userOf, watchesOf } from "../src/api.ts";
import { sailingOfId } from "../src/sailing-history.ts";
import { isUuidV4 } from "../src/uuid.ts";
import { watchOf, watchSailingsOf } from "../src/watch-api.ts";
import { apiAnswer, type FakeAnswer, type FakeRequest } from "./measure-fakes.ts";
import { SAILING_ID, USER_ID, WATCH_ID, WATCHES } from "./measure-world.ts";

const APP = "http://127.0.0.1:41000";
const BEARER = { authorization: "Bearer made-up", origin: APP };

function request(
  method: string,
  pathname: string,
  query: Readonly<Record<string, string>> = {},
  headers: Readonly<Record<string, string>> = BEARER,
): FakeRequest {
  return { method, origin: "https://api.example.com", pathname, query, headers };
}

/** An answer that the fakes gave. */
function given(answer: FakeAnswer | undefined): FakeAnswer {
  if (answer === undefined) {
    throw new Error("The fakes gave no answer.");
  }
  return answer;
}

function body(answer: FakeAnswer | undefined): unknown {
  const { status, body: text } = given(answer);
  expect(status).toBe(200);
  const value: unknown = JSON.parse(text);
  return value;
}

describe("the API's fakes, read by the app's own readers", () => {
  it("answers POST /login and GET /users/{id} with an admin user", () => {
    const login = userOf(body(apiAnswer(request("POST", "/login"))));
    expect(login).toEqual({ id: USER_ID, timeZone: "America/New_York", admin: true });
    expect(userOf(body(apiAnswer(request("GET", `/users/${USER_ID}`))))).toEqual(login);
  });

  it("answers GET /watches and GET /watches/{id}", () => {
    const watches = watchesOf(body(apiAnswer(request("GET", "/watches"))));
    expect(watches).toEqual({
      watches: WATCHES.map(({ id, title }) => ({ id, title })),
      lastCheckDay: "2026-12-17",
      checksStopped: false,
    });
    const one = watchOf(body(apiAnswer(request("GET", `/watches/${WATCH_ID}`))));
    expect(one).toMatchObject({ id: WATCH_ID, searches: [{ cruiseLine: "celebrity" }, {}] });
  });

  it("answers GET /sailings?watch= with sailings the reader keeps, the walk's among them", () => {
    const answer = watchSailingsOf(
      body(apiAnswer(request("GET", "/sailings", { watch: WATCH_ID }))),
    );
    expect(answer).toMatchObject({ lastCheckDay: "2026-12-17", checksStopped: false });
    const searches = answer?.searches ?? [];
    expect(searches).toHaveLength(2);
    expect(searches.map(({ lastReadDay }) => lastReadDay)).toEqual(["2026-12-17", "2026-12-17"]);
    const sailings = searches.flatMap((search) => search.sailings);
    expect(sailings).toHaveLength(24);
    expect(sailings[0]).toMatchObject({
      id: SAILING_ID,
      line: "celebrity",
      changeDays: ["2026-12-17", "2026-12-14"],
      lastChangeDay: "2026-12-17",
    });
    // Its changes (E0.12-T04-S01, D269), each with its history's words, as a watch's page draws
    // them; a sailing no longer listed was removed.
    const history = sailingOfId(SAILING_ID)(
      body(apiAnswer(request("GET", `/sailings/${SAILING_ID}`, { user: USER_ID }))),
    );
    expect(sailings[0]?.changes).toStrictEqual([
      { day: "2026-12-17", kind: "changed", words: history?.versions[2]?.changes },
      { day: "2026-12-14", kind: "changed", words: history?.versions[1]?.changes },
    ]);
    const kinds = new Set(sailings.flatMap(({ changes }) => changes.map(({ kind }) => kind)));
    expect(kinds).toStrictEqual(new Set(["changed", "removed"]));
    for (const { listed, changes } of sailings) {
      expect(changes.every(({ kind }) => kind === (listed ? "changed" : "removed"))).toBe(true);
    }
    expect(sailings.map(({ lastChangeDay }) => lastChangeDay)).toContain(null);
    const ids = sailings.map(({ id }) => id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids).toSatisfy((all: readonly (string | null)[]) =>
      all.every((id) => typeof id === "string" && isUuidV4(id)),
    );
  });

  it("answers GET /sailings?watch= for every watch home lists, and for no other", () => {
    for (const { id } of WATCHES) {
      expect(
        watchSailingsOf(body(apiAnswer(request("GET", "/sailings", { watch: id })))),
      ).toBeDefined();
    }
    expect(apiAnswer(request("GET", "/sailings", { watch: "other" }))).toBeUndefined();
  });

  it("answers GET /sailings/{id}?user= with a history read whole, and only for the fake user", () => {
    const query = { user: USER_ID };
    const history = sailingOfId(SAILING_ID)(
      body(apiAnswer(request("GET", `/sailings/${SAILING_ID}`, query))),
    );
    expect(history?.versions.map(({ number }) => number)).toEqual([1, 2, 3]);
    expect(history?.versions[2]?.changes).toHaveLength(2);
    expect(apiAnswer(request("GET", `/sailings/${SAILING_ID}`, { user: "other" }))).toBeUndefined();
  });

  // A watch's page reads no history since E0.12-T04-S01 (D266, D269), so the fake answers none
  // but the walk's sailing's, and a page that asked for another would fail the run.
  it("answers no other listed sailing's history, since a watch's page reads none", () => {
    const sailings = watchSailingsOf(
      body(apiAnswer(request("GET", "/sailings", { watch: WATCH_ID }))),
    );
    const others = (sailings?.searches ?? [])
      .flatMap((search) => search.sailings)
      .filter((sailing) => sailing.id !== SAILING_ID);
    expect(others).toHaveLength(23);
    for (const { id } of others) {
      expect(apiAnswer(request("GET", `/sailings/${id ?? ""}`, { user: USER_ID }))).toBeUndefined();
    }
    expect(apiAnswer(request("GET", `/sailings/${WATCH_ID}`, { user: USER_ID }))).toBeUndefined();
  });

  it("answers the admin routes", () => {
    const searches = adminSearchesOf(body(apiAnswer(request("GET", "/admin/searches"))));
    expect(searches).toHaveLength(6);
    expect(searches).toSatisfy(
      (all: readonly { readonly failing: boolean }[]) =>
        all.filter(({ failing }) => failing).length === 2,
    );
    const lines = adminLinesOf(body(apiAnswer(request("GET", "/admin/lines"))));
    expect(lines?.lines.map(({ cruiseLine }) => cruiseLine)).toEqual(["celebrity", "norwegian"]);
    expect(adminSettingsOf(body(apiAnswer(request("GET", "/admin/settings"))))).toEqual({
      reminderDays: 7,
      pausedLines: [],
    });
    expect(adminUsersOf(body(apiAnswer(request("GET", "/admin/users"))))).toEqual([]);
  });

  it("answers a preflight on any path with a 204 and the API's CORS headers, and no token", () => {
    const answer = given(apiAnswer(request("OPTIONS", "/no/such/path", {}, { origin: APP })));
    expect(answer.status).toBe(204);
    expect(answer.body).toBe("");
    expect(answer.headers).toMatchObject({
      "access-control-allow-origin": APP,
      "access-control-allow-headers": "Authorization,Content-Type,X-Act-As",
      "access-control-max-age": "86400",
    });
  });

  it("answers no request it does not know, and none without a token", () => {
    expect(apiAnswer(request("GET", "/watches", {}, { origin: APP }))).toBeUndefined();
    expect(apiAnswer(request("DELETE", `/watches/${WATCH_ID}`))).toBeUndefined();
    expect(apiAnswer(request("GET", "/somewhere"))).toBeUndefined();
  });
});

describe("the look check's fixtures (D257)", () => {
  const made = { status: 200, headers: {}, body: "{}" };
  const fixture = (call: Readonly<FakeRequest>): FakeAnswer | undefined =>
    call.pathname === "/made-up" ? made : undefined;

  it("asks a fixture first, and leaves to the world what it does not answer", () => {
    expect(apiAnswer(request("GET", "/made-up"), [fixture])).toBe(made);
    expect(apiAnswer(request("GET", "/made-up"))).toBeUndefined();
    expect(apiAnswer(request("GET", "/watches"), [fixture])).toStrictEqual(
      apiAnswer(request("GET", "/watches")),
    );
  });

  it("asks no fixture for a preflight or a call without a token", () => {
    expect(apiAnswer(request("OPTIONS", "/made-up"), [fixture])?.status).toBe(204);
    expect(apiAnswer(request("GET", "/made-up", {}, { origin: APP }), [fixture])).toBeUndefined();
  });
});
