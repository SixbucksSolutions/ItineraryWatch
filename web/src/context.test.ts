import { describe, expect, it } from "vitest";

import type { Fetch } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import {
  Header,
  HEADER_LOADING,
  HEADER_SIGNED_OUT,
  type HeaderView,
  intlZone,
  navLinks,
  reservedLinks,
  signIn,
  signOut,
  SWITCH_FAILED,
} from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, userJson } from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
const ADMIN_LOGIN = { status: 200, body: userJson(null, true) } as const;
const USER_LINKS = navLinks("/", false);

function offline(): FakeFetch {
  return new FakeFetch();
}

async function shown(clerk: ClerkLike, send: Fetch, pathname = "/"): Promise<HeaderView[]> {
  const views: HeaderView[] = [];
  const header = new Header(fakeContext(clerk, send, pathname), (view) => {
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

describe("navLinks", () => {
  it("gives a user their watches and Settings, in that order", () => {
    expect(navLinks("/privacy", false)).toEqual([
      { href: "/", text: "Your watches", current: undefined },
      { href: "/settings", text: "Settings", current: undefined },
    ]);
  });

  it("adds Admin, last, for an admin alone", () => {
    expect(navLinks("/privacy", true).map((link) => link.text)).toEqual([
      "Your watches",
      "Settings",
      "Admin",
    ]);
  });

  it.each([
    ["/", "Your watches"],
    ["/settings", "Settings"],
    ["/admin", "Admin"],
  ])("marks the link to %s as the page shown, and no other", (pathname, text) => {
    const current = navLinks(pathname, true).filter((link) => link.current === "page");
    expect(current.map((link) => link.text)).toEqual([text]);
  });

  it.each(["/watches/new", "/settings/", "/admin/x", "/privacy"])(
    "marks no link on %s",
    (pathname) => {
      expect(navLinks(pathname, true).every((link) => link.current === undefined)).toBe(true);
    },
  );
});

describe("Header", () => {
  it("offers its links and signing out to a signed-in user, and signs them out", async () => {
    const clerk = new FakeClerk(true);
    expect(await shown(clerk, new FakeFetch(LOGIN).fetch)).toEqual([
      { known: true, signedIn: true, links: USER_LINKS, error: null },
    ]);
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
  });

  it("links to Admin only for a user whose login said they are an admin", async () => {
    const views = await shown(new FakeClerk(true), new FakeFetch(ADMIN_LOGIN).fetch, "/admin");
    expect(views[0]?.links).toEqual(navLinks("/admin", true));
    const user = await shown(new FakeClerk(true), new FakeFetch(LOGIN).fetch, "/admin");
    expect(user[0]?.links).toEqual(navLinks("/admin", false));
  });

  it("offers signing out when the login failed, without Admin", async () => {
    const views = await shown(new FakeClerk(true), new FakeFetch({ status: 500 }).fetch);
    expect(views[0]).toEqual({ known: true, signedIn: true, links: USER_LINKS, error: null });
  });

  it("holds the space of an admin's links, the most a header holds (D262)", () => {
    expect(reservedLinks("/settings")).toEqual(navLinks("/settings", true));
    expect(reservedLinks("/").map(({ text }) => text)).toEqual([
      "Your watches",
      "Settings",
      "Admin",
    ]);
  });

  it("is not known until the session is, and then always is (D260)", async () => {
    expect(HEADER_LOADING.known).toBe(false);
    const signedOut = await shown(new FakeClerk(false), offline().fetch);
    const signedIn = await shown(new FakeClerk(true), new FakeFetch(LOGIN).fetch);
    expect([...signedOut, ...signedIn].map(({ known }) => known)).toEqual(
      [...signedOut, ...signedIn].map(() => true),
    );
  });

  it("offers nothing when Clerk could not be loaded", async () => {
    const views: HeaderView[] = [];
    await new Header(fakeContext("unavailable", offline().fetch), (view) => {
      views.push(view);
    }).start();
    expect(views).toEqual([HEADER_SIGNED_OUT]);
  });

  it("offers nothing to a signed-out user", async () => {
    const views: HeaderView[] = [];
    await new Header(fakeContext(new FakeClerk(false), offline().fetch), (view) => {
      views.push(view);
    }).start();
    expect(views).toEqual([HEADER_SIGNED_OUT]);
  });

  it("shows a failed sign-out in words", async () => {
    const clerk = new FakeClerk(true);
    clerk.failRedirects = true;
    const views = await shown(clerk, new FakeFetch(LOGIN).fetch);
    expect(views.at(-1)).toEqual({
      known: true,
      signedIn: true,
      links: USER_LINKS,
      error: SWITCH_FAILED,
    });
  });
});

describe("intlZone", () => {
  it("gives the zone the runtime names", () => {
    expect(intlZone()).toBe(Intl.DateTimeFormat().resolvedOptions().timeZone);
  });
});
