// A sailing's page's state (E0.8-T03-S02, E0.8-T06-S01, E0.12-T03-S03): each state the page has.
import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { LOADING, NOT_FOUND, Sailing, type SailingView, utcToday } from "./sailing.ts";
import {
  type EarlierFold,
  type EarlierView,
  type FoundView,
  historyView,
  mergedSpans,
} from "./sailing-found.ts";
import { type SailingHistory, sailingOf, sailingPath } from "./sailing-history.ts";
import { UNAVAILABLE } from "./session.ts";
import {
  type Answer,
  API_ORIGIN,
  APP_ORIGIN,
  FakeFetch,
  fakeContext,
  ignore,
  SAILING_ID,
  USER_ID,
  userJson,
} from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
const PATH = sailingPath(SAILING_ID);
const API_PATH = `${API_ORIGIN}/sailings/${SAILING_ID}?user=${USER_ID}`;
/** The day the tests are on: the newest version was read on it and changed the day before. */
const TODAY = "2027-11-16";
const TOKYO = { stored: null, browser: "Asia/Tokyo" } as const;

function record(colon: Readonly<Record<string, unknown>>): Readonly<Record<string, unknown>> {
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
          { kind: "port", name: "Colón", ...colon },
        ],
      },
    ],
  };
}

const version = (
  number: number,
  departure: string,
  firstRead: string,
  lastRead: string,
): Readonly<Record<string, unknown>> => ({
  number,
  sailing: record({ arrival: "17:00", departure }),
  firstRead,
  lastRead,
  changes: number === 1 ? [] : ["The API's own words, which the page does not show."],
});

/** A made-up history: Colón's departure changed on 2027-11-15, and one listing, listed now. */
const HISTORY = {
  id: SAILING_ID,
  line: "celebrity",
  ship: "Celebrity Eclipse",
  date: "2028-01-17",
  versions: [
    version(1, "21:00", "2027-11-01T10:00:05Z", "2027-11-14T10:00:07Z"),
    version(2, "22:30", "2027-11-15T10:00:04Z", "2027-11-16T10:00:09Z"),
  ],
  listings: [
    {
      cruiseLine: "celebrity",
      url: "https://www.example.com/cruises?search=1",
      listed: true,
      spans: [
        { first: "2027-11-01", last: "2027-11-05" },
        { first: "2027-11-09", last: "2027-11-16" },
      ],
    },
  ],
} as const;

/** `HISTORY`, changed as given, as the page's own reader gives it. */
function history(changes: Readonly<Record<string, unknown>> = {}): SailingHistory {
  const read = sailingOf({ ...HISTORY, ...changes });
  if (read === undefined) {
    throw new Error("The reader refused a test's history.");
  }
  return read;
}

/** The days of the one earlier itinerary, or none. */
function daysOf(earlier: EarlierFold): FoundView["days"] {
  return earlier.kind === "one" ? earlier.days : [];
}

/** The earlier versions of several, or none. */
function earlierOf(earlier: EarlierFold): readonly EarlierView[] {
  return earlier.kind === "many" ? earlier.versions : [];
}

async function started(
  clerk: ClerkLike | "unavailable",
  send: Fetch,
  pathname = PATH,
): Promise<SailingView[]> {
  const views: SailingView[] = [];
  await new Sailing(
    fakeContext(clerk, send, pathname, "Asia/Tokyo"),
    (view) => {
      views.push(view);
    },
    () => TODAY,
  ).start();
  return views;
}

/** The page's view of a history read whole. */
async function found(body: unknown, login: Answer = LOGIN): Promise<FoundView> {
  const views = await started(
    new FakeClerk(true),
    new FakeFetch(login, { status: 200, body }).fetch,
  );
  const [view] = views;
  if (view?.kind !== "found") {
    throw new Error(`Not found: ${JSON.stringify(views)}`);
  }
  return view;
}

describe("Sailing, its states", () => {
  it("starts loading, with nothing that depends on the session", () => {
    expect(LOADING).toStrictEqual({ kind: "loading" });
  });

  it("reads the sailing by the path's id with the caller's user id, and shows it once", async () => {
    const fake = new FakeFetch(LOGIN, { status: 200, body: HISTORY });
    const views = await started(new FakeClerk(true), fake.fetch);
    expect(views.map((view) => view.kind)).toStrictEqual(["found"]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toStrictEqual([
      "POST https://api.example.com/login",
      `GET ${API_PATH}`,
    ]);
  });

  it("is the one Not found page for a 404, with nothing else shown", async () => {
    const fake = new FakeFetch(LOGIN, {
      status: 404,
      body: { error: "not_found", message: "Not found." },
    });
    expect(await started(new FakeClerk(true), fake.fetch)).toStrictEqual([NOT_FOUND]);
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
    expect(views).toStrictEqual([NOT_FOUND]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toStrictEqual([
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
  ])("shows a failure in words, with Try again: %j", async (answer, words) => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, answer).fetch);
    expect(views).toStrictEqual([{ kind: "failed", error: words, canSignIn: false }]);
  });

  it("shows a date no calendar holds as an answer it does not understand, never loading for good", async () => {
    const listings = [
      {
        ...HISTORY.listings[0],
        listed: false,
        spans: [{ first: "2027-11-01", last: "2027-13-01" }],
      },
    ];
    const views = await started(
      new FakeClerk(true),
      new FakeFetch(LOGIN, { status: 200, body: { ...HISTORY, listings } }).fetch,
    );
    expect(views).toStrictEqual([{ kind: "failed", error: WORDS.unexpected, canSignIn: false }]);
  });

  it("loads the page again on Try again", async () => {
    const went: string[] = [];
    const context = fakeContext(
      new FakeClerk(true),
      new FakeFetch(LOGIN, "offline").fetch,
      PATH,
      "Asia/Tokyo",
      (path) => {
        went.push(path);
      },
    );
    const page = new Sailing(context, ignore);
    await page.start();
    page.again();
    expect(went).toStrictEqual([PATH]);
  });

  it("asks a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const fake = new FakeFetch();
    const views: SailingView[] = [];
    const page = new Sailing(fakeContext(clerk, fake.fetch, PATH), (view) => {
      views.push(view);
    });
    await page.start();
    expect(views).toStrictEqual([{ kind: "signIn", error: null }]);
    await page.signIn();
    expect(clerk.signInsTo).toStrictEqual([`${APP_ORIGIN}${PATH}`]);
    expect(fake.sent).toStrictEqual([]);
  });

  it("offers Sign in when the sign-in ends before the sailing is read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const fake = new FakeFetch(LOGIN);
    const views = await started(clerk, fake.fetch);
    expect(views).toStrictEqual([{ kind: "failed", error: WORDS.signedOut, canSignIn: true }]);
    expect(fake.sent).toHaveLength(1);
  });

  it("offers Sign in when Clerk rejects the token", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    clerk.endByRejecting = true;
    const views = await started(clerk, new FakeFetch(LOGIN).fetch);
    expect(views).toStrictEqual([{ kind: "failed", error: WORDS.sessionEnded, canSignIn: true }]);
  });

  it("shows a failed login in words", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toStrictEqual([{ kind: "failed", error: WORDS.unauthorized, canSignIn: false }]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await started("unavailable", new FakeFetch().fetch);
    expect(views).toStrictEqual([{ kind: "failed", error: UNAVAILABLE, canSignIn: false }]);
  });

  it("shows a sign-in that could not start in words, on the page that offered it", async () => {
    const clerk = new FakeClerk(false);
    clerk.failRedirects = true;
    const views: SailingView[] = [];
    const page = new Sailing(fakeContext(clerk, new FakeFetch().fetch, PATH), (view) => {
      views.push(view);
    });
    await page.start();
    await page.signIn();
    expect(views.at(-1)).toStrictEqual({ kind: "signIn", error: SWITCH_FAILED });
  });

  it("keeps a failure's page when a sign-in from it could not start", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    clerk.failRedirects = true;
    const views: SailingView[] = [];
    const page = new Sailing(fakeContext(clerk, new FakeFetch(LOGIN).fetch, PATH), (view) => {
      views.push(view);
    });
    await page.start();
    await page.signIn();
    expect(views.at(-1)).toStrictEqual({ kind: "failed", error: SWITCH_FAILED, canSignIn: true });
  });

  it("takes today from the browser's clock, as a UTC day", () => {
    expect(utcToday()).toMatch(/^\d{4}-\d{2}-\d{2}$/u);
  });
});

describe("a sailing that was read", () => {
  it("opens on the ship, when it departs and returns, and that it is listed now", async () => {
    const view = await found({ ...HISTORY, ship: "Ægir's (Mk*II)! 100% Ö" });
    expect(view.ship).toBe("Ægir's (Mk*II)! 100% Ö");
    expect(view.departs).toStrictEqual({ weekday: "Monday", date: "2028-01-17" });
    expect(view.returns).toStrictEqual({ weekday: "Wednesday", date: "2028-01-19" });
    expect(view.status).toStrictEqual([
      { kind: "text", text: "Listed now. Last checked " },
      { kind: "instant", date: "2027-11-16", time: "7:00pm GMT+9", className: "wd" },
      { kind: "text", text: "." },
    ]);
    expect(view.gone).toBeNull();
  });

  it("gives times in the stored zone, unlabelled, over the browser's", async () => {
    const view = await found(HISTORY, { status: 200, body: userJson("Europe/Lisbon") });
    expect(view.status[1]).toStrictEqual({
      kind: "instant",
      date: "2027-11-16",
      time: "10:00am",
      className: "wd dt",
    });
  });

  it("says it was listed when last checked, when that was before today", () => {
    const view = historyView(history(), TOKYO, "2027-11-17");
    expect(view.status).toStrictEqual([
      { kind: "text", text: "Listed when it was last checked, on " },
      { kind: "date", date: "2027-11-16" },
      { kind: "text", text: "." },
    ]);
  });

  it("shows the latest change as Was and Now, yellow while it is news", () => {
    const view = historyView(history(), TOKYO, TODAY);
    expect(view.top).toStrictEqual({
      kind: "changed",
      className: "part panel news",
      date: "2027-11-15",
      changes: [
        {
          head: "A different time",
          on: { weekday: "Wednesday", date: "2028-01-19" },
          was: [{ name: "Colón", times: [{ verb: "Departs", time: "9:00pm", out: true }] }],
          now: [{ name: "Colón", times: [{ verb: "Departs", time: "10:30pm", out: true }] }],
        },
      ],
    });
  });

  it("keeps the latest change at the top, plain, once it is 7 days old", () => {
    expect(historyView(history(), TOKYO, "2027-11-21").top).toStrictEqual(
      expect.objectContaining({ kind: "changed", className: "part panel news" }),
    );
    expect(historyView(history(), TOKYO, "2027-11-22").top).toStrictEqual(
      expect.objectContaining({ kind: "changed", className: "part", date: "2027-11-15" }),
    );
  });

  it("marks the changed days in Day by day, with how they were, yellow while news", () => {
    const view = historyView(history(), TOKYO, TODAY);
    expect(view.itinerary).toBe("Celebrity Cruises. 12 Night Southern Caribbean.");
    expect(view.days).toStrictEqual([
      {
        number: 1,
        weekday: "Monday",
        date: "2028-01-17",
        className: "day port",
        tag: null,
        stops: [
          {
            kind: "port",
            name: "Fort Lauderdale",
            times: [{ verb: "Departs", time: "4:00pm", out: true }],
            className: "stop",
          },
        ],
        before: [],
      },
      {
        number: 2,
        weekday: "Tuesday",
        date: "2028-01-18",
        className: "day at-sea",
        tag: null,
        stops: [{ kind: "sea" }],
        before: [],
      },
      {
        number: 3,
        weekday: "Wednesday",
        date: "2028-01-19",
        className: "day scenic changed news",
        tag: { className: "tag", text: "Changed" },
        stops: [
          {
            kind: "scenic",
            name: "Panama Canal",
            times: [
              { verb: "Starts", time: "6:00am", out: false },
              { verb: "Ends", time: "3:00pm", out: true },
            ],
            className: "stop ring",
          },
          {
            kind: "port",
            name: "Colón",
            times: [
              { verb: "Arrives", time: "5:00pm", out: false },
              { verb: "Departs", time: "10:30pm", out: true },
            ],
            className: "stop",
          },
        ],
        before: [{ name: "Colón", times: [{ verb: "Departs", time: "9:00pm", out: true }] }],
      },
    ]);
  });

  it("marks a changed day plain, with an outlined tag, once the change is old", () => {
    const day = historyView(history(), TOKYO, "2027-12-01").days[2];
    expect(day?.className).toBe("day scenic changed");
    expect(day?.tag).toStrictEqual({ className: "tag old", text: "Changed" });
  });

  it("says the itinerary stayed the same, from its first listing, when it has one version", () => {
    const [first] = HISTORY.versions;
    const view = historyView(history({ versions: [first] }), TOKYO, TODAY);
    expect(view.top).toStrictEqual({ kind: "same", from: "2027-11-01", to: "2027-11-14" });
    expect(view.days.every((day) => day.tag === null)).toBe(true);
    expect(view.earlier).toStrictEqual({ kind: "none" });
  });

  it("says a sailing no longer listed first, yellow for 7 days from the day it went", () => {
    const listings = [{ ...HISTORY.listings[0], listed: false }];
    const gone = historyView(history({ listings }), TOKYO, TODAY);
    expect(gone.status).toStrictEqual([
      { kind: "text", text: "No longer listed. Last listed " },
      { kind: "date", date: "2027-11-16" },
      { kind: "text", text: "." },
    ]);
    expect(gone.gone).toStrictEqual({
      className: "part gone panel news",
      words: [
        {
          kind: "text",
          text: "Celebrity Cruises stopped listing this sailing in your search. It was last listed on ",
        },
        { kind: "date", date: "2027-11-16" },
        { kind: "text", text: "." },
      ],
    });
    // It went on 2027-11-17, so it is news to 2027-11-23 and plain from 2027-11-24.
    expect(historyView(history({ listings }), TOKYO, "2027-11-23").gone?.className).toBe(
      "part gone panel news",
    );
    expect(historyView(history({ listings }), TOKYO, "2027-11-24").gone?.className).toBe(
      "part gone",
    );
  });

  it("draws no part on the itinerary staying the same for a sailing no longer listed", () => {
    const [first] = HISTORY.versions;
    const listings = [{ ...HISTORY.listings[0], listed: false }];
    expect(historyView(history({ versions: [first], listings }), TOKYO, TODAY).top).toBeNull();
  });

  it("folds the itinerary before the one change, with when it was read", () => {
    const view = historyView(history(), TOKYO, TODAY);
    expect(view.earlier).toStrictEqual({
      kind: "one",
      summary: "The itinerary before that change",
      read: [
        { kind: "text", text: "Read from " },
        { kind: "instant", date: "2027-11-01", time: "7:00pm GMT+9", className: "wd" },
        { kind: "text", text: " to " },
        { kind: "instant", date: "2027-11-14", time: "7:00pm GMT+9", className: "wd" },
        { kind: "text", text: "." },
      ],
      days: expect.any(Array) as unknown,
    });
    expect(daysOf(view.earlier).every((day) => day.tag === null)).toBe(true);
  });

  it("folds the earlier changes, saying how many, newest first, each its own days marked", () => {
    const versions = [
      version(1, "20:00", "2027-10-20T10:00:00Z", "2027-10-31T10:00:00Z"),
      version(2, "21:00", "2027-11-01T10:00:05Z", "2027-11-14T10:00:07Z"),
      version(3, "22:30", "2027-11-15T10:00:04Z", "2027-11-16T10:00:09Z"),
    ];
    const view = historyView(history({ versions }), TOKYO, TODAY);
    expect(view.earlier).toStrictEqual(
      expect.objectContaining({ kind: "many", summary: "1\u00A0earlier change" }),
    );
    expect(
      earlierOf(view.earlier).map(({ number, heading, date, title, fold, changes }) => [
        number,
        heading,
        date,
        title,
        fold,
        changes.map((change) => change.head),
      ]),
    ).toStrictEqual([
      [
        2,
        "Changed on",
        "2027-11-01",
        "12 Night Southern Caribbean.",
        "The whole itinerary after that change",
        ["A different time"],
      ],
      [
        1,
        "First seen on",
        "2027-10-20",
        "12 Night Southern Caribbean.",
        "The whole itinerary as first seen",
        [],
      ],
    ]);
    expect(earlierOf(view.earlier).map((one) => one.days[2]?.className)).toStrictEqual([
      "day scenic changed",
      "day scenic",
    ]);
    const four = historyView(
      history({
        versions: [
          ...versions,
          version(4, "23:00", "2027-11-16T10:00:10Z", "2027-11-16T10:00:10Z"),
        ],
      }),
      TOKYO,
      TODAY,
    );
    expect(four.earlier).toStrictEqual(
      expect.objectContaining({ kind: "many", summary: "2\u00A0earlier changes" }),
    );
  });

  it("says, in its last fold, the days it was listed, the itinerary's code and the searches", () => {
    const view = historyView(history(), TOKYO, TODAY);
    expect(view.listed).toStrictEqual([
      { kind: "text", text: "Listed " },
      { kind: "date", date: "2027-11-01" },
      { kind: "text", text: " to " },
      { kind: "date", date: "2027-11-05" },
      { kind: "text", text: " and " },
      { kind: "date", date: "2027-11-09" },
      { kind: "text", text: " to " },
      { kind: "date", date: "2027-11-16" },
      { kind: "text", text: "." },
    ]);
    expect(view.code).toBe("Celebrity Cruises calls this itinerary EC12D059.");
    expect(view.searches).toStrictEqual([
      {
        words: "See this search on Celebrity's site",
        url: "https://www.example.com/cruises?search=1",
      },
    ]);
  });

  it("says a one-day span as on that day, and names a line it does not know by its own name", () => {
    const listings = [
      {
        cruiseLine: "norwegian",
        url: "https://www.example.com/n",
        listed: true,
        spans: [{ first: "2027-11-09", last: "2027-11-09" }],
      },
      { cruiseLine: "seabourn", url: "https://www.example.com/s", listed: false, spans: [] },
    ];
    const view = historyView(history({ listings, line: "seabourn" }), TOKYO, TODAY);
    expect(view.listed).toStrictEqual([
      { kind: "text", text: "Listed " },
      { kind: "text", text: "on " },
      { kind: "date", date: "2027-11-09" },
      { kind: "text", text: "." },
    ]);
    expect(view.searches.map((search) => search.words)).toStrictEqual([
      "See this search on Norwegian's site",
      "See this search on seabourn's site",
    ]);
    expect(view.itinerary).toBe("seabourn. 12 Night Southern Caribbean.");
  });

  it("leaves out the listed line when no listing holds a span", () => {
    const listings = [{ ...HISTORY.listings[0], spans: [] }];
    expect(historyView(history({ listings }), TOKYO, TODAY).listed).toStrictEqual([]);
  });

  it("leaves out the code's sentence when the API gives no code", () => {
    const [first, second] = HISTORY.versions;
    const blank = {
      ...second,
      sailing: {
        ...record({ arrival: "17:00", departure: "21:00" }),
        itinerary: { code: " ", title: "12 Night Southern Caribbean" },
      },
    };
    const view = historyView(history({ versions: [first, blank] }), TOKYO, TODAY);
    expect(view.code).toBeNull();
    expect(view.top).toStrictEqual(
      expect.objectContaining({
        changes: [expect.objectContaining({ head: "A different itinerary name" })],
      }),
    );
  });

  it("has no Returns for an itinerary with no days", () => {
    const [first] = HISTORY.versions;
    const empty = {
      ...first,
      sailing: { ...record({ arrival: null, departure: null }), days: [] },
    };
    expect(historyView(history({ versions: [empty] }), TOKYO, TODAY).returns).toBeNull();
  });
});

describe("mergedSpans", () => {
  it("joins the listings' spans in order, each overlapping or adjoining pair made one", () => {
    expect(
      mergedSpans([
        {
          cruiseLine: "celebrity",
          url: "https://www.example.com/a",
          listed: true,
          spans: [
            { first: "2027-11-09", last: "2027-11-12" },
            { first: "2027-11-01", last: "2027-11-03" },
          ],
        },
        {
          cruiseLine: "norwegian",
          url: "https://www.example.com/b",
          listed: true,
          spans: [
            { first: "2027-11-04", last: "2027-11-05" },
            { first: "2027-11-10", last: "2027-11-11" },
          ],
        },
      ]),
    ).toStrictEqual([
      { first: "2027-11-01", last: "2027-11-05" },
      { first: "2027-11-09", last: "2027-11-12" },
    ]);
  });
});
