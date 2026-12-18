import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { Home, type HomeView, LOADING, NO_WATCHES, watchHref } from "./home.ts";
import { UNAVAILABLE } from "./session.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, ignore, userJson } from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
const WATCH_ID = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

async function started(clerk: ClerkLike | "unavailable", send: Fetch): Promise<HomeView[]> {
  const views: HomeView[] = [];
  await new Home(fakeContext(clerk, send), (view) => {
    views.push(view);
  }).start();
  return views;
}

describe("Home", () => {
  it("starts loading, saying what ItineraryWatch is", () => {
    expect(LOADING).toEqual(expect.objectContaining({ loading: true, signedIn: false }));
  });

  it("offers a signed-out visitor to sign in, and calls nothing", async () => {
    const fake = new FakeFetch();
    expect(await started(new FakeClerk(false), fake.fetch)).toEqual([
      { ...LOADING, loading: false, canSignIn: true },
    ]);
    expect(fake.sent).toEqual([]);
  });

  it("lists a signed-in user's watches, each linked, after logging in", async () => {
    const fake = new FakeFetch(LOGIN, {
      status: 200,
      body: {
        watches: [
          { id: WATCH_ID, title: "2029-03 (Mediterranean)", searches: [] },
          { id: "odd/id", title: "Second", searches: [] },
        ],
        lastCheckDay: "2028-12-01",
        checksStopped: false,
      },
    });
    expect(await started(new FakeClerk(true), fake.fetch)).toEqual([
      {
        ...LOADING,
        loading: false,
        signedIn: true,
        watches: [
          { title: "2029-03 (Mediterranean)", href: `/watches/${WATCH_ID}` },
          { title: "Second", href: "/watches/odd%2Fid" },
        ],
      },
    ]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
      "GET https://api.example.com/watches",
    ]);
  });

  // The link to `/admin` (E0.9-T03-S01): only for a login whose `admin` is the JSON `true`.
  it("shows the link to /admin to an admin, with no second call", async () => {
    const fake = new FakeFetch(
      { status: 200, body: userJson(null, true) },
      { status: 200, body: { watches: [], lastCheckDay: "2028-12-01", checksStopped: false } },
    );
    expect(await started(new FakeClerk(true), fake.fetch)).toEqual([
      expect.objectContaining({ signedIn: true, admin: true }),
    ]);
    expect(fake.sent).toHaveLength(2);
  });

  it.each([false, null, "true", 1, undefined])(
    "shows no link to /admin for a login whose admin is %j",
    async (admin: unknown) => {
      const fake = new FakeFetch(
        { status: 200, body: userJson(null, admin) },
        { status: 200, body: { watches: [], lastCheckDay: "2028-12-01", checksStopped: false } },
      );
      expect(await started(new FakeClerk(true), fake.fetch)).toEqual([
        expect.objectContaining({ signedIn: true, admin: false }),
      ]);
    },
  );

  it("shows no link to /admin once the sign-in has ended", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const fake = new FakeFetch({ status: 200, body: userJson(null, true) });
    expect(await started(clerk, fake.fetch)).toEqual([
      expect.objectContaining({ signedIn: false, admin: false, canSignIn: true }),
    ]);
  });

  it("says a user has no watches yet", async () => {
    const fake = new FakeFetch(LOGIN, {
      status: 200,
      body: { watches: [], lastCheckDay: "2028-12-01", checksStopped: false },
    });
    expect(await started(new FakeClerk(true), fake.fetch)).toEqual([
      expect.objectContaining({ signedIn: true, watches: [], empty: NO_WATCHES }),
    ]);
  });

  it("shows a failed list in words", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, "offline").fetch);
    expect(views).toEqual([expect.objectContaining({ signedIn: true, error: WORDS.network })]);
  });

  it("shows a failed login in words, offering no sign-in", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: WORDS.unauthorized }]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await started("unavailable", new FakeFetch().fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: UNAVAILABLE }]);
  });

  it.each([
    ["gives no token", false, WORDS.signedOut],
    ["refuses a token", true, WORDS.sessionEnded],
  ])(
    "offers sign-in again when Clerk %s mid-page, before the list",
    async (_name: string, rejecting: boolean, words: string) => {
      const clerk = new FakeClerk(true);
      clerk.tokensLeft = 1;
      clerk.endByRejecting = rejecting;
      const fake = new FakeFetch(LOGIN);
      expect(await started(clerk, fake.fetch)).toEqual([
        { ...LOADING, loading: false, canSignIn: true, error: words },
      ]);
      expect(fake.sent).toHaveLength(1);
    },
  );

  it("offers sign-in again when Clerk refuses the login's token", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 0;
    clerk.endByRejecting = true;
    const fake = new FakeFetch();
    expect(await started(clerk, fake.fetch)).toEqual([
      { ...LOADING, loading: false, canSignIn: true, error: WORDS.sessionEnded },
    ]);
    expect(fake.sent).toEqual([]);
  });

  it("offers no sign-in for a failure that is not a sign-out", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, { status: 429 }).fetch);
    expect(views).toEqual([expect.objectContaining({ canSignIn: false, error: WORDS.busy })]);
  });

  it("signs in to come back to /", async () => {
    const clerk = new FakeClerk(false);
    const home = new Home(fakeContext(clerk, new FakeFetch().fetch), ignore);
    await home.start();
    await home.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/`]);
  });

  it("shows a failed sign-in in words", async () => {
    const clerk = new FakeClerk(false);
    clerk.failRedirects = true;
    const views: HomeView[] = [];
    const home = new Home(fakeContext(clerk, new FakeFetch().fetch), (view) => {
      views.push(view);
    });
    await home.start();
    await home.signIn();
    expect(views.at(-1)).toEqual({
      ...LOADING,
      loading: false,
      canSignIn: true,
      error: SWITCH_FAILED,
    });
  });
});

describe("watchHref", () => {
  it("links a watch's page by its id", () => {
    expect(watchHref(WATCH_ID)).toBe(`/watches/${WATCH_ID}`);
  });
});
