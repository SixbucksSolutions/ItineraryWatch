import { describe, expect, it } from "vitest";

import type { Fetch } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { Header, type HeaderView, intlZone, signIn, signOut, SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, userJson } from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;

function offline(): FakeFetch {
  return new FakeFetch();
}

async function shown(clerk: ClerkLike, send: Fetch): Promise<HeaderView[]> {
  const views: HeaderView[] = [];
  const header = new Header(fakeContext(clerk, send), (view) => {
    views.push(view);
  });
  await header.start();
  await header.signOut();
  return views;
}

describe("signIn", () => {
  it("comes back to the page it started on", async () => {
    const clerk = new FakeClerk(false);
    expect(await signIn(fakeContext(clerk, offline().fetch, "/settings"))).toBeNull();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/settings`]);
  });

  it("says, in words, that Clerk could not be loaded", async () => {
    expect(await signIn(fakeContext("unavailable", offline().fetch))).toBe(UNAVAILABLE);
  });

  it("says, in words, that the redirect failed", async () => {
    const clerk = new FakeClerk(false);
    clerk.failRedirects = true;
    expect(await signIn(fakeContext(clerk, offline().fetch))).toBe(SWITCH_FAILED);
  });
});

describe("signOut", () => {
  it("goes to the signed-out home page, from any page", async () => {
    const clerk = new FakeClerk(true);
    expect(await signOut(fakeContext(clerk, new FakeFetch(LOGIN).fetch, "/settings"))).toBeNull();
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
  });

  it("says, in words, that it failed", async () => {
    const clerk = new FakeClerk(true);
    clerk.failRedirects = true;
    expect(await signOut(fakeContext(clerk, new FakeFetch(LOGIN).fetch))).toBe(SWITCH_FAILED);
  });

  it("says, in words, that Clerk could not be loaded", async () => {
    expect(await signOut(fakeContext("unavailable", offline().fetch))).toBe(UNAVAILABLE);
  });
});

describe("Header", () => {
  it("offers signing out to a signed-in user, and signs them out", async () => {
    const clerk = new FakeClerk(true);
    expect(await shown(clerk, new FakeFetch(LOGIN).fetch)).toEqual([
      { signedIn: true, error: null },
    ]);
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
  });

  it("offers signing out when the login failed", async () => {
    const views = await shown(new FakeClerk(true), new FakeFetch({ status: 500 }).fetch);
    expect(views[0]).toEqual({ signedIn: true, error: null });
  });

  it("offers nothing to a signed-out user", async () => {
    const views: HeaderView[] = [];
    await new Header(fakeContext(new FakeClerk(false), offline().fetch), (view) => {
      views.push(view);
    }).start();
    expect(views).toEqual([{ signedIn: false, error: null }]);
  });

  it("shows a failed sign-out in words", async () => {
    const clerk = new FakeClerk(true);
    clerk.failRedirects = true;
    const views = await shown(clerk, new FakeFetch(LOGIN).fetch);
    expect(views.at(-1)).toEqual({ signedIn: true, error: SWITCH_FAILED });
  });
});

describe("intlZone", () => {
  it("gives the zone the runtime names", () => {
    expect(intlZone()).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone);
  });
});
