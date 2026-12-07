import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import { type Auth, authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { type Session, startSession, UNAVAILABLE } from "./session.ts";
import { FakeFetch, fakeApi, USER_ID, userJson } from "./testing.ts";

function start(signedIn: boolean, send: Fetch): Promise<Session> {
  const auth = authOf(new FakeClerk(signedIn));
  return startSession(
    () => Promise.resolve(auth),
    (given: Auth) => fakeApi(given, send),
  );
}

describe("startSession", () => {
  it("logs a signed-in user in, once, with POST /login", async () => {
    const fake = new FakeFetch({ status: 200, body: userJson("Europe/Lisbon") });
    expect(await start(true, fake.fetch)).toEqual(
      expect.objectContaining({
        kind: "signedIn",
        user: { id: USER_ID, timeZone: "Europe/Lisbon", admin: false },
      }),
    );
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
    ]);
  });

  it("makes no call when no one is signed in", async () => {
    const fake = new FakeFetch();
    expect(await start(false, fake.fetch)).toEqual(expect.objectContaining({ kind: "signedOut" }));
    expect(fake.sent).toEqual([]);
  });

  it("keeps a user whose login failed signed in, with the failure in words", async () => {
    const fake = new FakeFetch({ status: 500, body: { error: "internal_error", message: "No." } });
    expect(await start(true, fake.fetch)).toEqual(
      expect.objectContaining({ kind: "failed", error: WORDS.server }),
    );
  });

  it("is unavailable, in words, when Clerk could not be loaded", async () => {
    const fake = new FakeFetch();
    const session = await startSession(
      () => Promise.reject(new Error("Blocked.")),
      (auth: Auth) => fakeApi(auth, fake.fetch),
    );
    expect(session).toEqual({ kind: "unavailable", error: UNAVAILABLE });
    expect(fake.sent).toEqual([]);
  });
});
