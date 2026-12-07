import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import {
  FIRST_VERSION,
  LOADING,
  NOT_FOUND,
  SIGN_IN_PROMPT,
  Sailing,
  type SailingView,
} from "./sailing.ts";
import { sailingPath } from "./sailing-history.ts";
import { UNAVAILABLE } from "./session.ts";
import {
  type Answer,
  API_ORIGIN,
  APP_ORIGIN,
  FakeFetch,
  fakeContext,
  SAILING_ID,
  USER_ID,
  userJson,
} from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
/** A made-up ship's name holding a space, `(`, `)`, `*`, `'`, `!`, `%` and non-ASCII letters. */
const ODD_SHIP = "Ægir's (Mk*II)! 100% Ö";
const PATH = sailingPath(SAILING_ID);
const API_PATH = `${API_ORIGIN}/sailings/${SAILING_ID}?user=${USER_ID}`;

function record(port: Readonly<Record<string, unknown>>): Readonly<Record<string, unknown>> {
  return {
    cruiseLine: "celebrity",
    ship: "Celebrity Eclipse",
    departure: "2028-01-17",
    itinerary: { code: "EC12D059", title: "12 Night Southern Caribbean" },
    days: [
      {
        date: "2028-01-17",
        stops: [{ kind: "port", name: "Fort Lauderdale", arrival: null, departure: "16:00" }],
      },
      { date: "2028-01-18", stops: [{ kind: "at_sea" }] },
      {
        date: "2028-01-19",
        stops: [
          { kind: "scenic_cruising", name: "Panama Canal", start: "06:00", end: "15:00" },
          { kind: "port", name: "Colón", ...port },
        ],
      },
    ],
  };
}

/** A made-up history: two versions, the second a port's time changed, and one listing. */
const HISTORY = {
  id: SAILING_ID,
  line: "celebrity",
  ship: "Celebrity Eclipse",
  date: "2028-01-17",
  versions: [
    {
      number: 1,
      sailing: record({ arrival: "17:00", departure: "21:00" }),
      firstRead: "2027-11-01T10:00:05Z",
      lastRead: "2027-11-20T10:00:07Z",
      changes: [],
    },
    {
      number: 2,
      sailing: record({ arrival: "17:00", departure: "22:30" }),
      firstRead: "2027-11-21T10:00:04Z",
      lastRead: "2027-12-01T00:15:00Z",
      changes: ["2028-01-19: Colón, departs 10:30pm, was 9:00pm"],
    },
  ],
  listings: [
    {
      cruiseLine: "celebrity",
      url: "https://www.example.com/cruises?search=1",
      listed: true,
      spans: [
        { first: "2027-11-01", last: "2027-11-05" },
        { first: "2027-11-09", last: "2027-11-09" },
      ],
    },
  ],
};

async function started(
  clerk: ClerkLike | "unavailable",
  send: Fetch,
  pathname = PATH,
  browserZone: string | null = "Asia/Tokyo",
): Promise<SailingView[]> {
  const views: SailingView[] = [];
  await new Sailing(fakeContext(clerk, send, pathname, browserZone), (view) => {
    views.push(view);
  }).start();
  return views;
}

describe("Sailing", () => {
  it("starts loading", () => {
    expect(LOADING).toEqual(expect.objectContaining({ loading: true, found: false }));
  });

  it("shows the versions newest first, with their days, reads and changes, and the listings", async () => {
    const fake = new FakeFetch(LOGIN, { status: 200, body: HISTORY });
    const views = await started(new FakeClerk(true), fake.fetch);
    expect(views).toEqual([
      {
        ...LOADING,
        loading: false,
        found: true,
        title: "Celebrity Eclipse, Celebrity Cruises, departs 2028-01-17",
        versions: [
          {
            number: 2,
            heading: "Version 2",
            itinerary: "12 Night Southern Caribbean (EC12D059)",
            read: "First read 2027-11-21 7:00pm GMT+9, last read 2027-12-01 9:15am GMT+9.",
            changes: ["2028-01-19: Colón, departs 10:30pm, was 9:00pm"],
            changesNote: "Changed from version 1:",
            days: [
              { date: "2028-01-17", stops: ["Fort Lauderdale, departs 4:00pm"] },
              { date: "2028-01-18", stops: ["At sea"] },
              {
                date: "2028-01-19",
                stops: [
                  "Panama Canal (scenic cruising), starts 6:00am, ends 3:00pm",
                  "Colón, arrives 5:00pm, departs 10:30pm",
                ],
              },
            ],
          },
          expect.objectContaining({
            number: 1,
            heading: "Version 1",
            read: "First read 2027-11-01 7:00pm GMT+9, last read 2027-11-20 7:00pm GMT+9.",
            changes: [],
            changesNote: FIRST_VERSION,
          }),
        ],
        listings: [
          {
            line: "Celebrity Cruises",
            url: "https://www.example.com/cruises?search=1",
            now: "It lists this sailing now.",
            days: "Listed 2027-11-01 to 2027-11-05; 2027-11-09 (UTC days).",
          },
        ],
      },
    ]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
      `GET ${API_PATH}`,
    ]);
  });

  it("shows times in the stored zone, unlabelled, over the browser's", async () => {
    const login = { status: 200, body: userJson("Europe/Lisbon") };
    const views = await started(
      new FakeClerk(true),
      new FakeFetch(login, { status: 200, body: HISTORY }).fetch,
    );
    expect(views[0]?.versions[1]?.read).toBe(
      "First read 2027-11-01 10:00am, last read 2027-11-20 10:00am.",
    );
  });

  it("says a listing no longer lists the sailing", async () => {
    const body = {
      ...HISTORY,
      listings: [{ ...HISTORY.listings[0], listed: false, spans: [HISTORY.listings[0]?.spans[0]] }],
    };
    const views = await started(
      new FakeClerk(true),
      new FakeFetch(LOGIN, { status: 200, body }).fetch,
    );
    expect(views[0]?.listings).toEqual([
      expect.objectContaining({
        now: "It no longer lists this sailing.",
        days: "Listed 2027-11-01 to 2027-11-05 (UTC days).",
      }),
    ]);
  });

  // The path names the id alone, so the heading is the answer's line, ship and date (D140).
  it("takes its heading from the answer's line, ship and date, and calls by the path's id", async () => {
    const fake = new FakeFetch(LOGIN, {
      status: 200,
      body: { ...HISTORY, line: "norwegian", ship: ODD_SHIP, date: "2028-02-29" },
    });
    const views = await started(new FakeClerk(true), fake.fetch);
    expect(views[0]?.title).toBe(`${ODD_SHIP}, Norwegian Cruise Line, departs 2028-02-29`);
    expect(fake.sent[1]?.url).toBe(API_PATH);
  });

  it("is the one Not found page for a 404, with nothing else shown", async () => {
    const fake = new FakeFetch(LOGIN, {
      status: 404,
      body: { error: "not_found", message: "Not found." },
    });
    expect(await started(new FakeClerk(true), fake.fetch)).toEqual([NOT_FOUND]);
  });

  it.each([
    "/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
    `/sailings/${SAILING_ID.toUpperCase()}`,
    "/sailings/7c9e6679-7425-10de-944b-e07fc1f90ae7",
    `/sailings/${SAILING_ID}/`,
  ])("is the one Not found page at %j, and asks the API for no sailing", async (path) => {
    // The page load's login is the session's, sent on every page, "Not found" included (main.ts).
    const fake = new FakeFetch(LOGIN);
    const context = fakeContext(new FakeClerk(true), fake.fetch, path);
    const views: SailingView[] = [];
    await new Sailing(context, (view) => {
      views.push(view);
    }).start();
    await context.session();
    expect(views).toEqual([NOT_FOUND]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
    ]);
  });

  it.each<readonly [Answer, string]>([
    [{ status: 401 }, WORDS.unauthorized],
    [{ status: 429, body: { message: "Too Many Requests" } }, WORDS.busy],
    [{ status: 500, body: { error: "store", message: "raw" } }, WORDS.server],
    [{ status: 503, text: "<html>Service Unavailable</html>" }, WORDS.server],
    [{ status: 200, body: { ...HISTORY, versions: [] } }, WORDS.unexpected],
    [{ status: 200, text: "not json" }, WORDS.unexpected],
    ["offline", WORDS.network],
  ])("shows a failure in words: %j", async (answer, words) => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, answer).fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: words }]);
  });

  it("offers a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const fake = new FakeFetch();
    const views: SailingView[] = [];
    const page = new Sailing(fakeContext(clerk, fake.fetch, PATH), (view) => {
      views.push(view);
    });
    await page.start();
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, prompt: SIGN_IN_PROMPT },
    ]);
    await page.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}${PATH}`]);
    expect(fake.sent).toEqual([]);
  });

  it("offers Sign in when the sign-in ends before the sailing is read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const fake = new FakeFetch(LOGIN);
    const views = await started(clerk, fake.fetch);
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, error: WORDS.signedOut },
    ]);
    expect(fake.sent).toHaveLength(1);
  });

  it("offers Sign in when Clerk rejects the token", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    clerk.endByRejecting = true;
    const views = await started(clerk, new FakeFetch(LOGIN).fetch);
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, error: WORDS.sessionEnded },
    ]);
  });

  it("shows a failed login in words", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: WORDS.unauthorized }]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await started("unavailable", new FakeFetch().fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: UNAVAILABLE }]);
  });

  it("shows a sign-in that could not start in words", async () => {
    const clerk = new FakeClerk(false);
    clerk.failRedirects = true;
    const views: SailingView[] = [];
    const page = new Sailing(fakeContext(clerk, new FakeFetch().fetch, PATH), (view) => {
      views.push(view);
    });
    await page.start();
    await page.signIn();
    expect(views.at(-1)?.error).toBe(SWITCH_FAILED);
  });
});
