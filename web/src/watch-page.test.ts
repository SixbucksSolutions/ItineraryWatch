import { describe, expect, it } from "vitest";

import { WORDS } from "./api.ts";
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

/** A listed sailing of the API's shape, changed on `changeDays` as `changes` says. */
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
    changes: [],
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
          changes: [
            {
              day: "2028-12-01",
              kind: "changed",
              words: ["2029-03-16: Made Up Port replaces At sea."],
            },
          ],
          lastChangeDay: "2028-12-01",
        }),
        sailing(OTHER_SAILING_ID, "Celebrity Other", "2029-03-02", {
          firstListed: "2028-11-29",
          changeDays: ["2028-11-29"],
          changes: [{ day: "2028-11-29", kind: "new", words: ["7 Night Made Up"] }],
          lastChangeDay: "2028-11-29",
        }),
        sailing(THIRD_ID, "Celebrity Gone", "2029-03-20", {
          listed: false,
          lastListed: "2028-11-30",
          changeDays: ["2028-12-01"],
          changes: [{ day: "2028-12-01", kind: "removed", words: [] }],
          lastChangeDay: "2028-12-01",
        }),
        sailing(null, "Celebrity Quiet", "2029-04-01", { lastChangeDay: "2028-10-01" }),
        // A sailing with no id has no link, but its kind and its words all the same.
        sailing(null, "Celebrity Unready", "2029-04-08", {
          firstListed: "2028-11-29",
          changeDays: ["2028-11-29"],
          changes: [{ day: "2028-11-29", kind: "new", words: ["10 Night Not Ready!"] }],
          lastChangeDay: "2028-11-29",
        }),
      ],
    },
  ],
  lastCheckDay: "2028-12-01",
  checksStopped: false,
};

interface Started {
  readonly page: WatchPage;
  readonly views: WatchPageView[];
  readonly fake: FakeFetch;
  readonly navigated: string[];
}

/** The page at `/watches/{id}`, started for `clerk`, the fake API giving `answers`. */
async function started(
  clerk: ClerkLike | "unavailable",
  ...answers: readonly Answer[]
): Promise<Started> {
  const fake = new FakeFetch(...answers);
  const views: WatchPageView[] = [];
  const navigated: string[] = [];
  const context = fakeContext(clerk, fake.fetch, PATH, "Asia/Tokyo", (path) => {
    navigated.push(path);
  });
  const page = new WatchPage(context, (view) => {
    views.push(view);
  });
  await page.start();
  return { page, views, fake, navigated };
}

const LOGIN: Answer = { status: 200, body: userJson("Europe/Lisbon") };

/** The page with the watch and its sailings. */
function shown(sailings: Readonly<Record<string, unknown>> = SAILINGS): Promise<Started> {
  return started(
    new FakeClerk(true),
    LOGIN,
    { status: 200, body: WATCH },
    { status: 200, body: sailings },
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

  it("reads the watch and its sailings at once, and nothing more", async () => {
    const { fake } = await shown();
    expect(fake.sent.map((sent) => sent.url)).toStrictEqual([
      "https://api.example.com/login",
      `https://api.example.com/watches/${WATCH_ID}`,
      `https://api.example.com/sailings?watch=${WATCH_ID}`,
    ]);
  });

  // D266, D269: the changes' kinds and words come in `GET /sailings?watch=`'s answer.
  it("sends no request for any sailing's history, though its sailings changed", async () => {
    const { fake, views } = await shown();
    expect(last(views).news.flatMap((day) => day.rows)).toHaveLength(4);
    const paths = fake.sent.map((sent) => new URL(sent.url).pathname);
    expect(paths.filter((path) => /^\/sailings\/[^/?]+/u.test(path))).toStrictEqual([]);
    expect(paths).toContain("/sailings");
  });

  it("reads nothing more when nothing changed in the last 7 days", async () => {
    const quiet = {
      ...SAILINGS,
      searches: [
        { ...SAILINGS.searches[1], sailings: [sailing(SAILING_ID, "Celebrity A", "2029-03-14")] },
      ],
    };
    const { fake, views } = await shown(quiet);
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
    expect(second?.rows.map((row) => [row.name, row.tag?.kind, row.href, row.lines])).toStrictEqual(
      [
        ["Celebrity Other", "new", `/sailings/${OTHER_SAILING_ID}`, ["7 Night Made Up."]],
        ["Celebrity Unready", "new", null, ["10 Night Not Ready!"]],
      ],
    );
    expect(first?.rows[0]?.href).toBe(`/sailings/${SAILING_ID}`);
    expect(plain(first?.rows[0]?.departs)).toBe("Departs Wednesday 2029-03-14");
    expect(view.answer).toBeNull();
    expect(view.top).toStrictEqual([]);
  });

  it("puts each line in one block, its sailings folded with its link and its address", async () => {
    const view = last((await shown()).views);
    expect(view.lines.map((line) => line.name)).toStrictEqual([
      "Celebrity Cruises",
      "Norwegian Cruise Line",
    ]);
    const [celebrity, norwegian] = view.lines;
    expect(plain(celebrity?.state)).toBe(
      "Last checked 2028-12-01 10:00am. 4\u00A0sailings listed.",
    );
    expect(celebrity?.fold).toStrictEqual({
      name: "celebrity-sailings",
      label: "See all 4\u00A0sailings",
    });
    expect(celebrity?.rows.map((row) => [row.name, row.href])).toStrictEqual([
      ["Celebrity Made Up", `/sailings/${SAILING_ID}`],
      ["Celebrity Other", `/sailings/${OTHER_SAILING_ID}`],
      ["Celebrity Quiet", null],
      ["Celebrity Unready", null],
    ]);
    // Each row's tag is its newest change's kind.
    expect(celebrity?.rows.map((row) => plain(row.tag?.words) + plain(row.soft))).toStrictEqual([
      "Changed on 2028-12-01",
      "New on 2028-11-29",
      "Its page is not ready yet.",
      "New on 2028-11-29",
    ]);
    expect(celebrity?.gone?.rows.map((row) => plain(row.tag?.words))).toStrictEqual([
      "No longer listed on 2028-12-01",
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
    const { views } = await shown(stopped);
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
    const { views } = await shown(failing);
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
