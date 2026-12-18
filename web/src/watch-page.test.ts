import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import {
  type Answer,
  APP_ORIGIN,
  FakeFetch,
  fakeContext,
  OTHER_SAILING_ID,
  SAILING_ID,
  USER_ID,
  userJson,
} from "./testing.ts";
import { UNKNOWN, WatchPage, type WatchPageView } from "./watch-page.ts";
import { plain } from "./watch-words.ts";

const WATCH_ID = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
const PATH = `/watches/${WATCH_ID}`;
const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const NORWEGIAN = "https://www.ncl.com/vacations?made-up=2";
const THIRD_ID = "0f8fad5b-d9cb-469f-a165-70867728950e";
const WATCH = {
  id: WATCH_ID,
  title: "2029-03 (Mediterranean)",
  searches: [
    { cruiseLine: "celebrity", url: CELEBRITY },
    { cruiseLine: "norwegian", url: NORWEGIAN },
  ],
};

/** A listed sailing of the API's shape, changed on `changeDays`. */
function sailing(
  id: string | null,
  ship: string,
  date: string,
  more: Readonly<Record<string, unknown>> = {},
): Readonly<Record<string, unknown>> {
  return {
    id,
    line: "celebrity",
    ship,
    date,
    listed: true,
    firstListed: "2028-11-02",
    lastListed: "2028-12-01",
    latestVersion: 2,
    changeDays: [],
    lastChangeDay: null,
    ...more,
  };
}

const READ = { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "read", sailings: 3 };
const FAILED = {
  day: "2028-12-01",
  readAt: "2028-12-01T10:00:05Z",
  outcome: "failed",
  reason: "maintenance_page",
};

/** `GET /sailings?watch=`'s answer: a Celebrity search with news, a Norwegian one not checked. */
const SAILINGS = {
  searches: [
    {
      cruiseLine: "norwegian",
      url: NORWEGIAN,
      latestCheck: null,
      lastReadDay: null,
      sailings: [],
    },
    {
      cruiseLine: "celebrity",
      url: CELEBRITY,
      latestCheck: READ,
      lastReadDay: "2028-12-01",
      sailings: [
        sailing(SAILING_ID, "Celebrity Made Up", "2029-03-14", {
          changeDays: ["2028-12-01"],
          lastChangeDay: "2028-12-01",
        }),
        sailing(OTHER_SAILING_ID, "Celebrity Other", "2029-03-02", {
          firstListed: "2028-11-29",
          changeDays: ["2028-11-29"],
          lastChangeDay: "2028-11-29",
        }),
        sailing(THIRD_ID, "Celebrity Gone", "2029-03-20", {
          listed: false,
          lastListed: "2028-11-30",
          changeDays: ["2028-12-01"],
          lastChangeDay: "2028-12-01",
        }),
        sailing(null, "Celebrity Quiet", "2029-04-01", { lastChangeDay: "2028-10-01" }),
      ],
    },
  ],
  lastCheckDay: "2028-12-01",
  checksStopped: false,
};

/** A sailing's history of the API's shape, `id`'s, with a change on 2028-12-01. */
function history(id: string, ship: string): Readonly<Record<string, unknown>> {
  const record = (title: string): Readonly<Record<string, unknown>> => ({
    cruiseLine: "celebrity",
    ship,
    departure: "2029-03-14",
    itinerary: { code: "MU7", title },
    days: [{ date: "2029-03-14", stops: [{ kind: "at_sea" }] }],
  });
  return {
    id,
    line: "celebrity",
    ship,
    date: "2029-03-14",
    versions: [
      {
        number: 1,
        sailing: record("7 Night Made Up"),
        firstRead: "2028-11-02T10:00:05Z",
        lastRead: "2028-11-30T10:00:05Z",
        changes: [],
      },
      {
        number: 2,
        sailing: record("7 Night Made Up"),
        firstRead: "2028-12-01T10:00:05Z",
        lastRead: "2028-12-01T10:00:05Z",
        changes: ["2029-03-16: Made Up Port replaces At sea."],
      },
    ],
    listings: [
      {
        cruiseLine: "celebrity",
        url: CELEBRITY,
        listed: true,
        spans: [{ first: "2028-11-02", last: "2028-12-01" }],
      },
    ],
  };
}

interface Started {
  readonly page: WatchPage;
  readonly views: WatchPageView[];
  readonly fake: FakeFetch;
  readonly navigated: string[];
}

/**
 * `fetch`, each history's answer held for a turn of the event loop, with what was asked and
 * answered written to `log` in order: a page that awaits each history in turn asks the next only
 * after the last is answered.
 */
function held(fetch: Fetch, log: { readonly push: (line: string) => void }): Fetch {
  return async (url, init) => {
    const isHistory = url.includes("?user=");
    log.push(`asked ${url}`);
    const answer = await fetch(url, init);
    if (isHistory) {
      await new Promise((resolve) => {
        setTimeout(resolve, 0);
      });
    }
    log.push(`answered ${url}`);
    return answer;
  };
}

/** The page at `/watches/{id}`, started for `clerk`, the fake API giving `answers`. */
function started(
  clerk: ClerkLike | "unavailable",
  ...answers: readonly Answer[]
): Promise<Started> {
  return startedWith(clerk, (fetch) => fetch, ...answers);
}

/** As `started`, the fake API's `fetch` wrapped by `wrap`. */
async function startedWith(
  clerk: ClerkLike | "unavailable",
  wrap: (fetch: Fetch) => Fetch,
  ...answers: readonly Answer[]
): Promise<Started> {
  const fake = new FakeFetch(...answers);
  const views: WatchPageView[] = [];
  const navigated: string[] = [];
  const context = fakeContext(clerk, wrap(fake.fetch), PATH, "Asia/Tokyo", (path) => {
    navigated.push(path);
  });
  const page = new WatchPage(context, (view) => {
    views.push(view);
  });
  await page.start();
  return { page, views, fake, navigated };
}

const LOGIN: Answer = { status: 200, body: userJson("Europe/Lisbon") };

/** The third history's answer, as read. */
const THIRD: Answer = { status: 200, body: history(THIRD_ID, "Celebrity Gone") };

/** The page with the watch, its sailings and the three histories, the third's `third`. */
function shown(third: Answer = THIRD, wrap: (fetch: Fetch) => Fetch = (fetch) => fetch) {
  return startedWith(
    new FakeClerk(true),
    wrap,
    LOGIN,
    { status: 200, body: WATCH },
    { status: 200, body: SAILINGS },
    { status: 200, body: history(SAILING_ID, "Celebrity Made Up") },
    { status: 200, body: history(OTHER_SAILING_ID, "Celebrity Other") },
    third,
  );
}

/** The last view's text, for what a person reads. */
function last(views: readonly WatchPageView[]): WatchPageView {
  const view = views.at(-1);
  if (view === undefined) {
    throw new Error("No view was shown.");
  }
  return view;
}

describe("WatchPage", () => {
  it("draws nothing before the session, the shapes while it reads, then the page once", async () => {
    const { views } = await shown();
    expect(views.map((view) => view.phase)).toStrictEqual(["loading", "ready"]);
    expect(UNKNOWN.phase).toBe("unknown");
  });

  it("draws a shape, not words, for its title until the watch is read (D260)", async () => {
    const { views } = await shown();
    expect(views.map(({ phase, title }) => [phase, title])).toStrictEqual([
      ["loading", ""],
      ["ready", WATCH.title],
    ]);
    expect(UNKNOWN.title).toBe("");
  });

  it("reads the watch and its sailings at once, then each changed sailing's history", async () => {
    const { fake } = await shown();
    expect(fake.sent.map((sent) => sent.url)).toStrictEqual([
      "https://api.example.com/login",
      `https://api.example.com/watches/${WATCH_ID}`,
      `https://api.example.com/sailings?watch=${WATCH_ID}`,
      `https://api.example.com/sailings/${SAILING_ID}?user=${USER_ID}`,
      `https://api.example.com/sailings/${OTHER_SAILING_ID}?user=${USER_ID}`,
      `https://api.example.com/sailings/${THIRD_ID}?user=${USER_ID}`,
    ]);
  });

  it("asks for every history before any is answered (D259)", async () => {
    const log: string[] = [];
    const { views } = await shown(THIRD, (fetch) => held(fetch, log));
    const histories = log.filter((line) => line.includes("?user="));
    expect(histories.map((line) => line.split(" ")[0])).toStrictEqual([
      "asked",
      "asked",
      "asked",
      "answered",
      "answered",
      "answered",
    ]);
    expect(last(views).phase).toBe("ready");
  });

  it("reads no history when nothing changed in the last 7 days", async () => {
    const quiet = {
      ...SAILINGS,
      searches: [
        { ...SAILINGS.searches[1], sailings: [sailing(SAILING_ID, "Celebrity A", "2029-03-14")] },
      ],
    };
    const { fake, views } = await started(
      new FakeClerk(true),
      LOGIN,
      { status: 200, body: WATCH },
      { status: 200, body: quiet },
    );
    expect(fake.sent).toHaveLength(3);
    const view = last(views);
    expect(view.news).toStrictEqual([]);
    expect(view.answer?.lines.map(({ words }) => plain(words))).toStrictEqual([
      "Nothing changed on 2028-12-01.",
    ]);
  });

  it("opens on its news: each day newest first, each row told by its kind and words", async () => {
    const view = last((await shown()).views);
    expect(view.title).toBe(WATCH.title);
    expect(view.changeHref).toBe(`${PATH}/change`);
    expect(view.news.map((day) => plain(day.heading))).toStrictEqual([
      "On Friday 2028-12-01",
      "On Wednesday 2028-11-29",
    ]);
    const [first, second] = view.news;
    expect(
      first?.rows.map((row) => [row.name, row.tag?.kind, plain(row.tag?.words), row.lines]),
    ).toStrictEqual([
      ["Celebrity Made Up", "changed", "Changed", ["2029-03-16: Made Up Port replaces At sea."]],
      ["Celebrity Gone", "gone", "No longer listed", []],
    ]);
    expect(second?.rows.map((row) => [row.name, row.tag?.kind, row.lines])).toStrictEqual([
      ["Celebrity Other", "new", ["7 Night Made Up."]],
    ]);
    expect(first?.rows[0]?.href).toBe(`/sailings/${SAILING_ID}`);
    expect(plain(first?.rows[0]?.departs)).toBe("Departs Wednesday 2029-03-14");
    expect(view.answer).toBeNull();
    expect(view.top).toStrictEqual([]);
  });

  it("keeps a sailing's row, its link and its day, when its history cannot be read", async () => {
    const view = last((await shown({ status: 500, body: { error: "internal" } })).views);
    const gone = view.news[0]?.rows[1];
    expect(gone?.name).toBe("Celebrity Gone");
    expect(gone?.href).toBe(`/sailings/${THIRD_ID}`);
    expect(gone?.tag?.kind).toBe("gone");
    expect(view.error).toBeNull();
  });

  it("puts each line in one block, its sailings folded with its link and its address", async () => {
    const view = last((await shown()).views);
    expect(view.lines.map((line) => line.name)).toStrictEqual([
      "Celebrity Cruises",
      "Norwegian Cruise Line",
    ]);
    const [celebrity, norwegian] = view.lines;
    expect(plain(celebrity?.state)).toBe(
      "Last checked 2028-12-01 10:00am. 3\u00A0sailings listed.",
    );
    expect(celebrity?.fold).toStrictEqual({
      name: "celebrity-sailings",
      label: "See all 3\u00A0sailings",
    });
    expect(celebrity?.rows.map((row) => [row.name, row.href])).toStrictEqual([
      ["Celebrity Made Up", `/sailings/${SAILING_ID}`],
      ["Celebrity Other", `/sailings/${OTHER_SAILING_ID}`],
      ["Celebrity Quiet", null],
    ]);
    expect(celebrity?.rows.map((row) => plain(row.tag?.words) + plain(row.soft))).toStrictEqual([
      "Changed on 2028-12-01",
      "New on 2028-11-29",
      "Its page is not ready yet.",
    ]);
    expect(celebrity?.gone?.label).toBe("1\u00A0sailing no longer listed");
    expect(celebrity?.outside).toBe("See this search on Celebrity's site");
    expect(celebrity?.url).toBe(CELEBRITY);
    expect(celebrity?.address.label).toBe("Show the search's address");
    expect(plain(norwegian?.state)).toMatch(/^Not checked yet\. /u);
    expect(norwegian?.fold.label).toBe("More about this search");
  });

  it("says first that checks have stopped, and then never Nothing changed", async () => {
    const stopped = {
      ...SAILINGS,
      searches: [
        { ...SAILINGS.searches[1], sailings: [sailing(SAILING_ID, "Celebrity A", "2029-03-14")] },
      ],
      lastCheckDay: "2028-11-28",
      checksStopped: true,
    };
    const { views } = await started(
      new FakeClerk(true),
      LOGIN,
      { status: 200, body: WATCH },
      { status: 200, body: stopped },
    );
    const view = last(views);
    expect(plain(view.stopped)).toBe("ItineraryWatch has not checked since 2028-11-28.");
    expect(view.answer?.lines.map(({ words }) => plain(words))).toStrictEqual([
      "Last checked on 2028-11-28.",
    ]);
  });

  it("says where a search could not be read, calmly, above the news, and not Nothing changed", async () => {
    const failing = {
      ...SAILINGS,
      searches: [
        { ...SAILINGS.searches[1] },
        {
          cruiseLine: "norwegian",
          url: NORWEGIAN,
          latestCheck: FAILED,
          lastReadDay: "2028-11-30",
          sailings: [],
        },
      ],
    };
    const { views } = await started(
      new FakeClerk(true),
      LOGIN,
      { status: 200, body: WATCH },
      { status: 200, body: failing },
      { status: 200, body: history(SAILING_ID, "Celebrity Made Up") },
      { status: 200, body: history(OTHER_SAILING_ID, "Celebrity Other") },
      { status: 200, body: history(THIRD_ID, "Celebrity Gone") },
    );
    const view = last(views);
    expect(view.top.map(({ words }) => plain(words))).toStrictEqual([
      "ItineraryWatch could not check Norwegian Cruise Line on 2028-12-01, and last checked it on 2028-11-30. It will try again tomorrow.",
    ]);
    expect(plain(view.lines[1]?.state)).toBe(
      "The site showed a maintenance page. It listed 0\u00A0sailings when it was last checked, on 2028-11-30.",
    );
    // Each sentence of a failed check is marked `.failed-check`, for S01's look rule.
    expect(view.top.map(({ failed }) => failed)).toStrictEqual([true]);
    expect(view.lines.map(({ failed }) => failed)).toStrictEqual([false, true]);
  });

  it("shows the watch and its sailings' failure in words when only they could not be read", async () => {
    const { views } = await started(
      new FakeClerk(true),
      LOGIN,
      { status: 200, body: WATCH },
      { status: 500, body: { error: "internal" } },
    );
    const view = last(views);
    expect(view.phase).toBe("ready");
    expect(view.error).toBe(WORDS.server);
    expect(view.answer).toBeNull();
    expect(view.lines.map((line) => [line.name, line.state, line.rows])).toStrictEqual([
      ["Celebrity Cruises", null, []],
      ["Norwegian Cruise Line", null, []],
    ]);
  });

  it("shows the one Not found page for a watch that is not found", async () => {
    const { views } = await started(
      new FakeClerk(true),
      LOGIN,
      { status: 404, body: { error: "not_found" } },
      { status: 404, body: { error: "not_found" } },
    );
    expect(last(views)).toMatchObject({ phase: "notFound", error: null });
  });

  it("says another failure to read the watch, and offers to try again", async () => {
    const { views, page, navigated } = await started(
      new FakeClerk(true),
      LOGIN,
      "offline",
      "offline",
    );
    expect(last(views)).toMatchObject({ phase: "failed", error: WORDS.network });
    page.again();
    expect(navigated).toStrictEqual([PATH]);
  });

  it("asks a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const { views, fake, page } = await started(clerk);
    expect(views).toStrictEqual([{ ...UNKNOWN, phase: "signedOut", canSignIn: true }]);
    await page.signIn();
    expect(clerk.signInsTo).toStrictEqual([`${APP_ORIGIN}${PATH}`]);
    expect(fake.sent).toStrictEqual([]);
  });

  it("says, in words, that Clerk could not be loaded", async () => {
    const { views } = await started("unavailable");
    expect(views).toStrictEqual([{ ...UNKNOWN, phase: "failed", error: UNAVAILABLE }]);
  });

  it("offers sign-in when the sign-in ends before the watch is read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const { views } = await started(clerk, LOGIN);
    expect(last(views)).toMatchObject({ phase: "signedOut", canSignIn: true });
  });

  it("never shows the user's address or the watch's id but in a link's path", async () => {
    const view = last((await shown()).views);
    const { changeHref, lines, news, ...rest } = view;
    const text = JSON.stringify({ ...rest, lines, news });
    expect(text).not.toContain("someone@example.com");
    expect(text).not.toContain(WATCH_ID);
    expect(changeHref).toContain(WATCH_ID);
  });
});
