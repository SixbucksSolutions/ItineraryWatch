import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { HEADING, headingOf, Home, type HomeView, UNKNOWN } from "./home.ts";
import { answerOf, countOf, newsOf, newsWords, rowOf, watchHref } from "./home-rows.ts";
import { UNAVAILABLE } from "./session.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, ignore, userJson } from "./testing.ts";
import type { ListedSailing, SearchSailings } from "./watch-api.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
const FIRST = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
const SECOND = "1b2c3d4e-5f6a-4b7c-8d9e-0f1a2b3c4d5e";
const CELEBRITY = "https://www.celebritycruises.com/cruises?search=example";
const NORWEGIAN = "https://www.ncl.com/vacations?search=example";
const FACTS = { lastCheckDay: "2028-12-01", checksStopped: false } as const;
const STOPPED = { lastCheckDay: "2028-11-27", checksStopped: true } as const;

/** A sailing's JSON, changed on `changeDays`. */
function sailingJson(changeDays: readonly string[] = []): Record<string, unknown> {
  return {
    id: null,
    line: "celebrity",
    ship: "Example of the Seas",
    date: "2029-03-01",
    listed: true,
    firstListed: "2028-11-01",
    lastListed: "2028-12-01",
    latestVersion: 1,
    changeDays,
    changes: changeDays.map((day) => ({ day, kind: "changed", words: [] })),
    lastChangeDay: changeDays[0] ?? null,
  };
}

/** A read check's JSON, on `day`, that found `sailings`. */
function readJson(day: string, sailings = 2): Record<string, unknown> {
  return { day, readAt: `${day}T09:00:00Z`, outcome: "read", sailings };
}

/** A failed check's JSON, on `day`. */
function failedJson(day: string): Record<string, unknown> {
  return { day, readAt: `${day}T09:00:00Z`, outcome: "failed", reason: "The site did not answer." };
}

/** A search's JSON for `GET /sailings?watch=`. */
function searchJson(
  line: "celebrity" | "norwegian",
  latestCheck: unknown,
  lastReadDay: string | null,
  sailings: readonly unknown[] = [],
): Record<string, unknown> {
  const url = line === "celebrity" ? CELEBRITY : NORWEGIAN;
  return { cruiseLine: line, url, latestCheck, lastReadDay, sailings };
}

/** A fake `fetch` that answers by the request's method and path, and records what it was sent. */
function routed(answers: Readonly<Record<string, unknown>>): { fetch: Fetch; sent: string[] } {
  const sent: string[] = [];
  const fetch: Fetch = (url, init) => {
    const path = url.replace("https://api.example.com", "");
    sent.push(`${init.method} ${path}`);
    const answer = answers[`${init.method} ${path}`];
    if (answer === "offline") {
      return Promise.reject(new TypeError("Failed to fetch"));
    }
    if (typeof answer === "number") {
      return Promise.resolve(new Response(null, { status: answer }));
    }
    return answer === undefined
      ? Promise.reject(new Error(`No answer for ${init.method} ${path}.`))
      : Promise.resolve(new Response(JSON.stringify(answer), { status: 200 }));
  };
  return { fetch, sent };
}

/** The answers of a signed-in home with `watches`, each watch's sailings by its id. */
function homeAnswers(
  facts: Readonly<Record<string, unknown>>,
  watches: Readonly<Record<string, unknown>>,
): Record<string, unknown> {
  const list = Object.keys(watches).map((id, n) => ({
    id,
    title: `Watch ${String(n + 1)}`,
    searches: [],
  }));
  return {
    "POST /login": userJson(null),
    "GET /watches": { watches: list, ...facts },
    ...Object.fromEntries(
      Object.entries(watches).map(([id, answer]: readonly [string, unknown]) => [
        `GET /sailings?watch=${id}`,
        answer,
      ]),
    ),
  };
}

async function started(clerk: ClerkLike | "unavailable", send: Fetch): Promise<HomeView[]> {
  const views: HomeView[] = [];
  await new Home(fakeContext(clerk, send), (view) => {
    views.push(view);
  }).start();
  return views;
}

/** A search's sailings, as the reader gives them. */
function search(
  line: "celebrity" | "norwegian",
  latestCheck: SearchSailings["latestCheck"],
  lastReadDay: string | null,
  sailings: readonly (readonly string[])[] = [],
): SearchSailings {
  return {
    cruiseLine: line,
    url: line === "celebrity" ? CELEBRITY : NORWEGIAN,
    latestCheck,
    lastReadDay,
    sailings: sailings.map((changeDays): ListedSailing => ({
      id: null,
      line,
      ship: "Example of the Seas",
      date: "2029-03-01",
      listed: true,
      firstListed: "2028-11-01",
      lastListed: "2028-12-01",
      changeDays,
      changes: changeDays.map((day) => ({ day, kind: "changed", words: [] })),
      lastChangeDay: changeDays[0] ?? null,
    })),
  };
}

const read = (day: string, sailings = 2): SearchSailings["latestCheck"] => ({
  day,
  readAt: `${day}T09:00:00Z`,
  outcome: "read",
  sailings,
});

const failed = (day: string): SearchSailings["latestCheck"] => ({
  day,
  readAt: `${day}T09:00:00Z`,
  outcome: "failed",
  reason: "The site did not answer.",
});

describe("Home", () => {
  it("is the unknown view, with no heading, before the session is known", () => {
    expect(UNKNOWN).toEqual({ kind: "unknown" });
    expect(headingOf(UNKNOWN)).toBeNull();
  });

  it("offers a signed-out visitor one sign-in, and calls nothing", async () => {
    const fake = new FakeFetch();
    expect(await started(new FakeClerk(false), fake.fetch)).toEqual([
      { kind: "signedOut", canSignIn: true, error: null },
    ]);
    expect(fake.sent).toEqual([]);
  });

  it("loads, then reads the watches and each one's sailings at once, and draws them whole", async () => {
    const { fetch, sent } = routed(
      homeAnswers(FACTS, {
        [FIRST]: {
          ...FACTS,
          searches: [
            searchJson("celebrity", readJson("2028-12-01"), "2028-12-01", [sailingJson()]),
          ],
        },
        [SECOND]: {
          ...FACTS,
          searches: [searchJson("norwegian", null, null)],
        },
      }),
    );
    expect(await started(new FakeClerk(true), fetch)).toEqual([
      { kind: "loading" },
      {
        kind: "watches",
        stoppedSince: null,
        rows: [
          {
            title: "Watch 1",
            href: `/watches/${FIRST}`,
            news: null,
            lines: [{ words: ["Nothing changed on ", { day: "2028-12-01" }, "."], failed: false }],
          },
          {
            title: "Watch 2",
            href: `/watches/${SECOND}`,
            news: null,
            lines: [{ words: ["Not checked yet."], failed: false }],
          },
        ],
      },
    ]);
    expect(sent).toEqual([
      "POST /login",
      "GET /watches",
      `GET /sailings?watch=${FIRST}`,
      `GET /sailings?watch=${SECOND}`,
    ]);
  });

  it("keeps the API's order of the watches, whatever their news", async () => {
    const { fetch } = routed(
      homeAnswers(FACTS, {
        [FIRST]: { ...FACTS, searches: [searchJson("norwegian", failedJson("2028-12-01"), null)] },
        [SECOND]: {
          ...FACTS,
          searches: [
            searchJson("celebrity", readJson("2028-12-01"), "2028-12-01", [
              sailingJson(["2028-12-01"]),
            ]),
          ],
        },
      }),
    );
    const views = await started(new FakeClerk(true), fetch);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        rows: [
          expect.objectContaining({ title: "Watch 1" }),
          expect.objectContaining({ title: "Watch 2" }),
        ],
      }),
    );
  });

  it("says checks have stopped first, with the last check's day, from GET /watches", async () => {
    const { fetch } = routed(
      homeAnswers(STOPPED, {
        [FIRST]: {
          ...FACTS,
          searches: [
            searchJson("celebrity", readJson("2028-11-27"), "2028-11-27", [sailingJson()]),
          ],
        },
      }),
    );
    const views = await started(new FakeClerk(true), fetch);
    expect(views.at(-1)).toEqual({
      kind: "watches",
      stoppedSince: "2028-11-27",
      rows: [
        {
          title: "Watch 1",
          href: `/watches/${FIRST}`,
          news: null,
          lines: [{ words: ["Last checked on ", { day: "2028-11-27" }, "."], failed: false }],
        },
      ],
    });
  });

  it("shows a failed read of one watch on its own row, and the others as they are", async () => {
    const { fetch } = routed(
      homeAnswers(FACTS, {
        [FIRST]: "offline",
        [SECOND]: { ...FACTS, searches: [searchJson("norwegian", null, null)] },
      }),
    );
    const views = await started(new FakeClerk(true), fetch);
    expect(views.at(-1)).toEqual({
      kind: "watches",
      stoppedSince: null,
      rows: [
        {
          title: "Watch 1",
          href: `/watches/${FIRST}`,
          news: null,
          lines: [{ words: [WORDS.network], failed: true }],
        },
        expect.objectContaining({ lines: [{ words: ["Not checked yet."], failed: false }] }),
      ],
    });
  });

  it("offers sign-in again when the sign-in ends during a watch's read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 2;
    const { fetch } = routed(homeAnswers(FACTS, { [FIRST]: { ...FACTS, searches: [] } }));
    expect((await started(clerk, fetch)).at(-1)).toEqual({
      kind: "signedOut",
      canSignIn: true,
      error: WORDS.signedOut,
    });
  });

  it("says a user has no watches yet, and reads no sailings", async () => {
    const { fetch, sent } = routed(homeAnswers(FACTS, {}));
    expect(await started(new FakeClerk(true), fetch)).toEqual([
      { kind: "loading" },
      { kind: "empty" },
    ]);
    expect(sent).toEqual(["POST /login", "GET /watches"]);
  });

  it("keeps the heading, and says the failure under it, when the list could not be read", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, "offline").fetch);
    expect(views).toEqual([{ kind: "loading" }, { kind: "failed", error: WORDS.network }]);
    expect(views.map((view) => headingOf(view))).toEqual([HEADING, HEADING]);
  });

  it("says the page could not be loaded when the login failed, offering no sign-in", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toEqual([{ kind: "failed", error: WORDS.unauthorized }]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await started("unavailable", new FakeFetch().fetch);
    expect(views).toEqual([{ kind: "signedOut", canSignIn: false, error: UNAVAILABLE }]);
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
        { kind: "loading" },
        { kind: "signedOut", canSignIn: true, error: words },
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
      { kind: "signedOut", canSignIn: true, error: WORDS.sessionEnded },
    ]);
    expect(fake.sent).toEqual([]);
  });

  it("offers no sign-in for a failure that is not a sign-out", async () => {
    const views = await started(new FakeClerk(true), new FakeFetch(LOGIN, { status: 429 }).fetch);
    expect(views.at(-1)).toEqual({ kind: "failed", error: WORDS.busy });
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
    expect(views.at(-1)).toEqual({ kind: "signedOut", canSignIn: true, error: SWITCH_FAILED });
  });

  it("tries again by loading the page again", () => {
    const paths: string[] = [];
    const home = new Home(
      fakeContext(new FakeClerk(true), new FakeFetch().fetch, "/", null, (path) => {
        paths.push(path);
      }),
      ignore,
    );
    home.again();
    expect(paths).toEqual(["/"]);
  });
});

describe("newsOf", () => {
  it("counts each day each sailing changed in the last 7 days, and names the newest", () => {
    expect(
      newsOf([
        search("celebrity", read("2028-12-01"), "2028-12-01", [
          ["2028-12-01", "2028-11-28"],
          ["2028-11-30"],
        ]),
        search("norwegian", read("2028-12-01"), "2028-12-01", [["2028-11-26"]]),
      ]),
    ).toEqual({ count: 4, newest: "2028-12-01" });
  });

  it("is none when no sailing changed in the last 7 days", () => {
    expect(newsOf([search("celebrity", read("2028-12-01"), "2028-12-01", [[], []])])).toBeNull();
  });
});

describe("newsWords", () => {
  it("says the count in the last 7 days, never parting a number from its word", () => {
    expect(newsWords({ count: 4, newest: "2028-12-01" })).toBe(
      "4\u00A0changes in the last 7\u00A0days",
    );
    expect(newsWords({ count: 1, newest: "2028-12-01" })).toBe(
      "1\u00A0change in the last 7\u00A0days",
    );
    expect(countOf(2, "person", "people")).toBe("2\u00A0people");
  });
});

describe("answerOf", () => {
  const news = { count: 1, newest: "2028-12-01" };

  it("says nothing more of a watch with news and no failed check", () => {
    const searches = [search("celebrity", read("2028-12-01"), "2028-12-01", [["2028-12-01"]])];
    expect(answerOf(searches, news, false)).toEqual([]);
  });

  it("says 'Nothing changed' with its day, the newest check's", () => {
    const searches = [
      search("celebrity", read("2028-11-30"), "2028-11-30", [[]]),
      search("norwegian", read("2028-12-01"), "2028-12-01", [[]]),
    ];
    expect(answerOf(searches, null, false)).toEqual([
      { words: ["Nothing changed on ", { day: "2028-12-01" }, "."], failed: false },
    ]);
  });

  it("never says 'Nothing changed' while checks have stopped, but when it last checked", () => {
    const searches = [search("celebrity", read("2028-11-27"), "2028-11-27", [[]])];
    expect(answerOf(searches, null, true)).toEqual([
      { words: ["Last checked on ", { day: "2028-11-27" }, "."], failed: false },
    ]);
  });

  it("says a search that could not be read, with its last read day, and the others' checks", () => {
    const searches = [
      search("celebrity", read("2028-12-01"), "2028-12-01", [[]]),
      search("norwegian", failed("2028-12-01"), "2028-11-30", [[]]),
    ];
    expect(answerOf(searches, null, false)).toEqual([
      {
        words: [
          "ItineraryWatch could not check Norwegian Cruise Line on ",
          { day: "2028-12-01" },
          ", and last checked it on ",
          { day: "2028-11-30" },
          ". It will try again tomorrow.",
        ],
        failed: true,
      },
      {
        words: ["Celebrity Cruises was checked on ", { day: "2028-12-01" }, ", with no changes."],
        failed: false,
      },
    ]);
  });

  it("says a failed check beside the news, and no 'no changes' for a search that changed", () => {
    const searches = [
      search("celebrity", read("2028-12-01"), "2028-12-01", [["2028-12-01"]]),
      search("norwegian", failed("2028-12-01"), null),
    ];
    expect(answerOf(searches, news, false)).toEqual([
      {
        words: [
          "ItineraryWatch could not check Norwegian Cruise Line on ",
          { day: "2028-12-01" },
          ". It will try again tomorrow.",
        ],
        failed: true,
      },
      { words: ["Celebrity Cruises was checked on ", { day: "2028-12-01" }, "."], failed: false },
    ]);
  });

  it("says a failed check, never 'Nothing changed' nor another try, while checks have stopped", () => {
    const searches = [search("norwegian", failed("2028-11-27"), "2028-11-26")];
    expect(answerOf(searches, null, true)).toEqual([
      {
        words: [
          "ItineraryWatch could not check Norwegian Cruise Line on ",
          { day: "2028-11-27" },
          ", and last checked it on ",
          { day: "2028-11-26" },
          ".",
        ],
        failed: true,
      },
    ]);
    const never = [search("norwegian", failed("2028-11-27"), null)];
    expect(answerOf(never, null, true)[0]?.words.at(-1)).toBe(".");
  });

  it("says a watch not checked yet", () => {
    expect(answerOf([search("celebrity", null, null)], null, false)).toEqual([
      { words: ["Not checked yet."], failed: false },
    ]);
  });

  it("says no sailings were found, with the day, when every read found none", () => {
    const searches = [
      search("celebrity", read("2028-12-01", 0), "2028-12-01"),
      search("norwegian", null, null),
    ];
    expect(answerOf(searches, null, false)).toEqual([
      { words: ["No sailings found on ", { day: "2028-12-01" }, "."], failed: false },
    ]);
  });
});

describe("rowOf", () => {
  it("holds the title, the link, the news and the answer of a watch that was read", () => {
    const value = {
      searches: [search("celebrity", read("2028-12-01"), "2028-12-01", [["2028-11-29"]])],
      ...FACTS,
    };
    expect(rowOf(FIRST, "Spring", { ok: true, value }, false)).toEqual({
      title: "Spring",
      href: `/watches/${FIRST}`,
      news: { count: 1, newest: "2028-11-29" },
      lines: [],
    });
  });

  it("says a failed read in words, marked as a check that failed", () => {
    const failure = { ok: false, error: WORDS.server, signIn: false, notFound: false } as const;
    expect(rowOf("odd/id", "Spring", failure, false)).toEqual({
      title: "Spring",
      href: "/watches/odd%2Fid",
      news: null,
      lines: [{ words: [WORDS.server], failed: true }],
    });
  });
});

describe("watchHref", () => {
  it("links a watch's page by its id", () => {
    expect(watchHref(FIRST)).toBe(`/watches/${FIRST}`);
  });
});
