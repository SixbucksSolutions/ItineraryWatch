import { describe, expect, it } from "vitest";

import { apiClient, type Fetch, userOf, WORDS, watchesOf, wordsFor } from "./api.ts";
import { authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { type Answer, API_ORIGIN, FakeFetch, fakeApi, USER_ID, userJson } from "./testing.ts";

function signedIn(send: Fetch): { clerk: FakeClerk; api: ReturnType<typeof fakeApi> } {
  const clerk = new FakeClerk(true);
  return { clerk, api: fakeApi(authOf(clerk), send) };
}

const WATCH_ID = "9d8c7b6a-5f4e-4d3c-8b2a-1f0e9d8c7b6a";

describe("the API's routes", () => {
  it("logs in with POST /login and keeps the user's id and zone, not its address", async () => {
    const fake = new FakeFetch({ status: 200, body: userJson("Europe/Lisbon") });
    const { api } = signedIn(fake.fetch);
    expect(await api.login()).toEqual({
      ok: true,
      value: { id: USER_ID, timeZone: "Europe/Lisbon", admin: false },
    });
    expect(fake.sent).toEqual([
      {
        url: `${API_ORIGIN}/login`,
        method: "POST",
        authorization: "Bearer made-up-token-1",
        contentType: null,
        body: undefined,
      },
    ]);
  });

  it("reads the caller's user with GET /users/{id}", async () => {
    const fake = new FakeFetch({ status: 200, body: userJson(null) });
    const { api } = signedIn(fake.fetch);
    expect(await api.user(USER_ID)).toEqual({
      ok: true,
      value: { id: USER_ID, timeZone: null, admin: false },
    });
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/users/${USER_ID}`);
    expect(fake.sent[0]?.method).toBe("GET");
  });

  it("sets and clears the time zone with PATCH /users/{id} and a JSON body", async () => {
    const fake = new FakeFetch(
      { status: 200, body: userJson("Asia/Tokyo") },
      { status: 200, body: userJson(null) },
    );
    const { api } = signedIn(fake.fetch);
    expect(await api.setTimeZone(USER_ID, "Asia/Tokyo")).toEqual({
      ok: true,
      value: { id: USER_ID, timeZone: "Asia/Tokyo", admin: false },
    });
    expect(await api.setTimeZone(USER_ID, null)).toEqual({
      ok: true,
      value: { id: USER_ID, timeZone: null, admin: false },
    });
    expect(fake.sent.map(({ method, contentType, body }) => [method, contentType, body])).toEqual([
      ["PATCH", "application/json", { timeZone: "Asia/Tokyo" }],
      ["PATCH", "application/json", { timeZone: null }],
    ]);
  });

  it("encodes an id as one path segment", async () => {
    const fake = new FakeFetch({ status: 404, body: { error: "not_found", message: "Nothing." } });
    const { api } = signedIn(fake.fetch);
    await api.user("a/../b?c");
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/users/a%2F..%2Fb%3Fc`);
  });

  it("lists the caller's watches with GET /watches, by id and title", async () => {
    const fake = new FakeFetch({
      status: 200,
      body: {
        watches: [
          {
            id: WATCH_ID,
            title: "2029-03 (Mediterranean)",
            searches: [{ cruiseLine: "celebrity", url: "https://www.example.com/search" }],
          },
        ],
        lastCheckDay: "2028-12-01",
        checksStopped: true,
      },
    });
    const { api } = signedIn(fake.fetch);
    expect(await api.watches()).toEqual({
      ok: true,
      value: {
        watches: [{ id: WATCH_ID, title: "2029-03 (Mediterranean)" }],
        lastCheckDay: "2028-12-01",
        checksStopped: true,
      },
    });
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/watches`);
  });
});

describe("the token", () => {
  it("is fetched before every call and never reused", async () => {
    const fake = new FakeFetch(
      { status: 200, body: userJson(null) },
      { status: 200, body: { watches: [], lastCheckDay: "2028-12-01", checksStopped: false } },
      { status: 200, body: userJson(null) },
    );
    const { clerk, api } = signedIn(fake.fetch);
    await api.login();
    await api.watches();
    await api.user(USER_ID);
    expect(clerk.tokensGiven).toBe(3);
    expect(fake.sent.map(({ authorization }) => authorization)).toEqual([
      "Bearer made-up-token-1",
      "Bearer made-up-token-2",
      "Bearer made-up-token-3",
    ]);
  });

  it("is asked for before a call is sent, not when the client is made", async () => {
    let asked = 0;
    const fake = new FakeFetch({
      status: 200,
      body: { watches: [], lastCheckDay: "2028-12-01", checksStopped: false },
    });
    const api = apiClient(
      API_ORIGIN,
      () => {
        asked += 1;
        return Promise.resolve("made-up-token");
      },
      fake.fetch,
    );
    expect(asked).toBe(0);
    await api.watches();
    expect(asked).toBe(1);
  });

  it("sends nothing when no one is signed in", async () => {
    const fake = new FakeFetch();
    const api = fakeApi(authOf(new FakeClerk(false)), fake.fetch);
    expect(await api.watches()).toEqual({
      ok: false,
      error: WORDS.signedOut,
      signIn: true,
      notFound: false,
    });
    expect(fake.sent).toEqual([]);
  });

  it("is never in a failure's words", async () => {
    const fake = new FakeFetch({ status: 401, body: { error: "unauthorized", message: "No." } });
    const { api } = signedIn(fake.fetch);
    const result = await api.watches();
    expect(JSON.stringify(result)).not.toContain("made-up-token");
  });
});

describe("a failure, in words", () => {
  const MESSAGE = "A message from the API that MUST NOT be shown.";

  it.each([
    [401, "unauthorized", WORDS.unauthorized],
    [404, "not_found", WORDS.notFound],
    [400, "invalid_time_zone", WORDS.invalidTimeZone],
    [400, "invalid_body", WORDS.invalidBody],
    [400, "not_a_code", WORDS.refused],
    [409, "no_user", WORDS.noUser],
    [405, "method_not_allowed", WORDS.refused],
    [500, "internal_error", WORDS.server],
    [429, "too_many_requests", WORDS.busy],
  ])(
    "shows %i %s as words, never its JSON",
    async (status: number, error: string, words: string) => {
      const fake = new FakeFetch({ status, body: { error, message: MESSAGE } });
      const { api } = signedIn(fake.fetch);
      const result = await api.setTimeZone(USER_ID, "Europe/Lisbon");
      expect(result).toEqual({ ok: false, error: words, signIn: false, notFound: status === 404 });
      expect(JSON.stringify(result)).not.toContain(MESSAGE);
      expect(JSON.stringify(result)).not.toContain(error);
    },
  );

  it.each([502, 503, 504])(
    "shows API Gateway's own %i, which is not ours, as words",
    async (status: number) => {
      const fake = new FakeFetch({ status, text: "<html>Service Unavailable</html>" });
      const { api } = signedIn(fake.fetch);
      expect(await api.watches()).toEqual({
        ok: false,
        error: WORDS.server,
        signIn: false,
        notFound: false,
      });
    },
  );

  it("shows a network failure as words", async () => {
    const fake = new FakeFetch("offline");
    const { api } = signedIn(fake.fetch);
    expect(await api.login()).toEqual({
      ok: false,
      error: WORDS.network,
      signIn: false,
      notFound: false,
    });
  });

  it("shows API Gateway's own throttling, a 429 with its own body, as busy", async () => {
    const fake = new FakeFetch({ status: 429, body: { message: "Too Many Requests" } });
    const { api } = signedIn(fake.fetch);
    expect(await api.watches()).toEqual({
      ok: false,
      error: WORDS.busy,
      signIn: false,
      notFound: false,
    });
  });

  it("shows a token Clerk could not give as a sign-in that has ended, offering sign-in", async () => {
    const fake = new FakeFetch();
    const api = apiClient(
      API_ORIGIN,
      () => Promise.reject(new Error("Clerk is offline.")),
      fake.fetch,
    );
    expect(await api.login()).toEqual({
      ok: false,
      error: WORDS.sessionEnded,
      signIn: true,
      notFound: false,
    });
    expect(fake.sent).toEqual([]);
  });

  it.each([
    ["not JSON", { status: 200, text: "<html></html>" }],
    ["a user with no id", { status: 200, body: { timeZone: null } }],
    ["a user whose zone is not text", { status: 200, body: { id: USER_ID, timeZone: 3 } }],
  ])("shows a 200 that is %s as words", async (_name: string, answer: Answer) => {
    const fake = new FakeFetch(answer);
    const { api } = signedIn(fake.fetch);
    expect(await api.login()).toEqual({
      ok: false,
      error: WORDS.unexpected,
      signIn: false,
      notFound: false,
    });
  });

  it("tells a network failure from a token Clerk could not give", async () => {
    const offline = await signedIn(new FakeFetch("offline").fetch).api.login();
    const ended = await apiClient(
      API_ORIGIN,
      () => Promise.reject(new Error("Clerk is offline.")),
      new FakeFetch().fetch,
    ).login();
    expect(offline).not.toEqual(ended);
  });

  it("maps any other refusal to the general words", () => {
    expect(wordsFor(400, "")).toBe(WORDS.refused);
    expect(wordsFor(409, "other")).toBe(WORDS.refused);
    expect(wordsFor(599, "")).toBe(WORDS.server);
  });
});

describe("userOf", () => {
  it("reads a user with no timeZone field as having none", () => {
    expect(userOf({ id: USER_ID })).toEqual({ id: USER_ID, timeZone: null, admin: false });
  });

  // Only the JSON value `true` makes an admin (E0.9-T03-S01, the epic).
  it("reads a user whose admin is true as an admin", () => {
    expect(userOf(userJson(null, true))).toEqual({ id: USER_ID, timeZone: null, admin: true });
  });

  it.each([[false], [null], ["true"], [1], [{}], [[true]]])(
    "reads a user whose admin is %j as no admin",
    (admin: unknown) => {
      expect(userOf(userJson(null, admin))?.admin).toBe(false);
    },
  );

  it("reads a user with no admin field as no admin", () => {
    expect(userOf({ id: USER_ID, timeZone: null })?.admin).toBe(false);
  });

  it.each([null, [], "text", { id: "" }, { id: 1 }])("refuses %j", (value: unknown) => {
    expect(userOf(value)).toBeUndefined();
  });
});

const FACTS = { lastCheckDay: "2028-12-01", checksStopped: false };

describe("watchesOf", () => {
  it("reads an empty list", () => {
    expect(watchesOf({ watches: [], ...FACTS })).toEqual({ watches: [], ...FACTS });
  });

  it("reads no check yet, a null day that is not stopped", () => {
    const none = { lastCheckDay: null, checksStopped: false };
    expect(watchesOf({ watches: [], ...none })).toEqual({ watches: [], ...none });
  });

  it("reads each watch's id and title, and the two facts", () => {
    const stopped = { lastCheckDay: "2028-11-20", checksStopped: true };
    expect(
      watchesOf({ watches: [{ id: WATCH_ID, title: "Title", searches: [] }], ...stopped }),
    ).toEqual({ watches: [{ id: WATCH_ID, title: "Title" }], ...stopped });
  });

  it.each([
    null,
    { watches: null, ...FACTS },
    { watches: [{ id: WATCH_ID }], ...FACTS },
    { watches: [{ id: 1, title: "Title" }], ...FACTS },
    { watches: ["text"], ...FACTS },
    // An answer without either fact, or with one of another shape, is refused whole (D247).
    { watches: [] },
    { watches: [], lastCheckDay: "2028-12-01" },
    { watches: [], checksStopped: false },
    { watches: [], lastCheckDay: undefined, checksStopped: false },
    { watches: [], lastCheckDay: "2028-12-1", checksStopped: false },
    { watches: [], lastCheckDay: 20_281_201, checksStopped: false },
    { watches: [], lastCheckDay: "2028-12-01", checksStopped: "false" },
    { watches: [], lastCheckDay: "2028-12-01", checksStopped: null },
    { watches: [], lastCheckDay: "2028-12-01", checksStopped: 0 },
  ])("refuses %j", (value: unknown) => {
    expect(watchesOf(value)).toBeUndefined();
  });
});
