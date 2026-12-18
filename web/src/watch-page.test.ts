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
import {
  checkSentence,
  LOADING,
  NO_SAILINGS,
  NOT_CHECKED,
  SIGN_IN_PROMPT,
  sailingLink,
  WatchPage,
  type WatchPageView,
} from "./watch-page.ts";

const WATCH_ID = "2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e";
const PATH = `/watches/${WATCH_ID}`;
const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const NORWEGIAN = "https://www.ncl.com/vacations?made-up=2";
const WATCH = {
  id: WATCH_ID,
  title: "2029-03 (Mediterranean)",
  searches: [
    { cruiseLine: "celebrity", url: CELEBRITY },
    { cruiseLine: "norwegian", url: NORWEGIAN },
  ],
};
const SAILING = {
  id: SAILING_ID,
  line: "celebrity",
  ship: "Celebrity Made (Up) Ship's",
  date: "2029-03-14",
  listed: true,
  firstListed: "2028-11-02",
  lastListed: "2028-12-01",
  latestVersion: 2,
  changeDays: ["2028-12-01", "2028-11-29"],
  lastChangeDay: "2028-12-01",
} as const;
// The API answers its searches in the order of their ids, which is not the watch's.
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
      latestCheck: {
        day: "2028-12-01",
        readAt: "2028-12-01T10:00:05Z",
        outcome: "read",
        sailings: 1,
      },
      lastReadDay: "2028-12-01",
      sailings: [SAILING],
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

/** A signed-in user whose stored zone is Europe/Lisbon, with the watch and its sailings. */
function shown(): Promise<Started> {
  return started(
    new FakeClerk(true),
    { status: 200, body: userJson("Europe/Lisbon") },
    { status: 200, body: WATCH },
    { status: 200, body: SAILINGS },
  );
}

describe("WatchPage", () => {
  it("shows the title, each search in the watch's order, its check and its sailings", async () => {
    const { views, fake } = await shown();
    expect(views).toEqual([
      {
        ...LOADING,
        loading: false,
        ready: true,
        title: WATCH.title,
        changeHref: `/watches/${WATCH_ID}/change`,
        confirmText: "Remove “2029-03 (Mediterranean)”? Its history is kept.",
        searches: [
          {
            line: "Celebrity Cruises",
            url: CELEBRITY,
            check: "Checked for 2028-12-01, read 2028-12-01 10:00am: 1 sailing found.",
            sailings: [
              {
                href: `/sailings/${SAILING_ID}`,
                text: "Celebrity Made (Up) Ship's, 2029-03-14",
                listing: "Listed now. First listed 2028-11-02. Last listed 2028-12-01.",
              },
            ],
            empty: null,
          },
          {
            line: "Norwegian Cruise Line",
            url: NORWEGIAN,
            check: NOT_CHECKED,
            sailings: [],
            empty: NO_SAILINGS,
          },
        ],
      },
    ]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
      `GET https://api.example.com/watches/${WATCH_ID}`,
      `GET https://api.example.com/sailings?watch=${WATCH_ID}`,
    ]);
  });

  it("never shows the user's address or the watch's id but in a link's path", async () => {
    const { views } = await shown();
    const text = JSON.stringify(views.map(({ changeHref: _change, ...rest }) => rest));
    expect(text).not.toContain(WATCH_ID);
    expect(text).not.toContain("someone@");
  });

  it("shows a read time in the browser's zone, labelled, when none is stored", async () => {
    const { views } = await started(
      new FakeClerk(true),
      { status: 200, body: userJson(null) },
      { status: 200, body: WATCH },
      { status: 200, body: SAILINGS },
    );
    expect(views.at(-1)?.searches[0]?.check).toBe(
      "Checked for 2028-12-01, read 2028-12-01 7:00pm GMT+9: 1 sailing found.",
    );
  });

  it("shows the one Not found page for a watch that is not found", async () => {
    const { views } = await started(
      new FakeClerk(true),
      { status: 200, body: userJson(null) },
      { status: 404, body: { error: "not_found", message: "Not shown." } },
      { status: 404, body: { error: "not_found", message: "Not shown." } },
    );
    expect(views.at(-1)).toEqual({ ...LOADING, loading: false, notFound: true });
  });

  it("links each sailing by its id, and shows one with no id unlinked", async () => {
    const unlinked = { ...SAILING, id: null, ship: "Celebrity Unlinked", date: "2029-03-21" };
    const [norwegian, celebrity] = SAILINGS.searches;
    const body = {
      ...SAILINGS,
      searches: [norwegian, { ...celebrity, sailings: [SAILING, unlinked] }],
    };
    const { views } = await started(
      new FakeClerk(true),
      { status: 200, body: userJson(null) },
      { status: 200, body: WATCH },
      { status: 200, body },
    );
    expect(views.at(-1)?.searches[0]?.sailings).toEqual([
      expect.objectContaining({
        href: `/sailings/${SAILING_ID}`,
        text: "Celebrity Made (Up) Ship's, 2029-03-14",
      }),
      expect.objectContaining({ href: null, text: "Celebrity Unlinked, 2029-03-21" }),
    ]);
  });

  it("shows the watch, and its sailings' failure in words, when only they could not be read", async () => {
    const { views } = await started(
      new FakeClerk(true),
      { status: 200, body: userJson(null) },
      { status: 200, body: WATCH },
      { status: 503, text: "<html></html>" },
    );
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ ready: true, title: WATCH.title, error: WORDS.server }),
    );
    expect(views.at(-1)?.searches.map(({ check, empty }) => [check, empty])).toEqual([
      [null, null],
      [null, null],
    ]);
  });

  it("asks a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const { page, views, fake } = await started(clerk);
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, prompt: SIGN_IN_PROMPT },
    ]);
    await page.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}${PATH}`]);
    expect(fake.sent).toEqual([]);
  });

  it("says, in words, that Clerk could not be loaded", async () => {
    const { views } = await started("unavailable");
    expect(views.at(-1)?.error).toBe(UNAVAILABLE);
  });

  it("offers sign-in when the sign-in ends before the watch is read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const { views, fake } = await started(clerk, { status: 200, body: userJson(null) });
    expect(fake.sent).toHaveLength(1);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: true, ready: false, error: WORDS.signedOut }),
    );
  });
});

describe("WatchPage's removal", () => {
  it("removes nothing until it is confirmed", async () => {
    const { page, views, fake } = await shown();
    await page.remove();
    expect(fake.sent).toHaveLength(3);
    page.askToRemove();
    expect(views.at(-1)?.confirming).toBe(true);
    page.cancelRemove();
    expect(views.at(-1)?.confirming).toBe(false);
    await page.remove();
    expect(fake.sent).toHaveLength(3);
  });

  it("removes with DELETE /watches/{id} once confirmed, and goes to /", async () => {
    const { page, fake, navigated } = await shown();
    fake.answer({ status: 204 });
    page.askToRemove();
    await page.remove();
    expect(fake.sent.at(-1)).toEqual(
      expect.objectContaining({
        method: "DELETE",
        url: `https://api.example.com/watches/${WATCH_ID}`,
      }),
    );
    expect(navigated).toEqual(["/"]);
  });

  it("removes once when Yes, remove is chosen twice before the API answers", async () => {
    const { page, fake, navigated } = await shown();
    fake.answer({ status: 204 }, { status: 204 });
    page.askToRemove();
    await Promise.all([page.remove(), page.remove()]);
    expect(fake.sent.filter(({ method }) => method === "DELETE")).toHaveLength(1);
    expect(navigated).toEqual(["/"]);
  });

  it("shows a refused token on removal in words, and stays", async () => {
    const { page, fake, views, navigated } = await shown();
    fake.answer({ status: 401, body: { error: "unauthorized", message: "Not shown." } });
    page.askToRemove();
    await page.remove();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ busy: false, confirming: false, error: WORDS.unauthorized }),
    );
    expect(navigated).toEqual([]);
  });

  it("offers sign-in when the sign-in ends before the removal is sent", async () => {
    const clerk = new FakeClerk(true);
    const { page, fake, views, navigated } = await started(
      clerk,
      { status: 200, body: userJson("Europe/Lisbon") },
      { status: 200, body: WATCH },
      { status: 200, body: SAILINGS },
    );
    clerk.tokensLeft = 0;
    page.askToRemove();
    await page.remove();
    expect(fake.sent.filter(({ method }) => method === "DELETE")).toEqual([]);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: true, error: WORDS.signedOut }),
    );
    expect(navigated).toEqual([]);
  });

  it("shows a failed removal in words, and stays", async () => {
    const { page, fake, views, navigated } = await shown();
    fake.answer({ status: 500, body: {} });
    page.askToRemove();
    await page.remove();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ busy: false, confirming: false, error: WORDS.server }),
    );
    expect(navigated).toEqual([]);
  });
});

describe("the page's words", () => {
  const zones = { stored: "Europe/Lisbon", browser: undefined };

  it("says a failed check's reason in words, never its code", () => {
    expect(
      checkSentence(
        {
          day: "2028-12-01",
          readAt: "2028-12-01T10:00:05Z",
          outcome: "failed",
          reason: "maintenance_page",
        },
        zones,
      ),
    ).toBe(
      "Checked for 2028-12-01, read 2028-12-01 10:00am: it could not be read: the site showed a maintenance page.",
    );
  });

  it("says a reason it does not know without its code", () => {
    const sentence = checkSentence(
      { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "failed", reason: "new_one" },
      zones,
    );
    expect(sentence).not.toContain("new_one");
    expect(sentence).toContain("for a reason this page does not know");
  });

  it("counts sailings in words", () => {
    expect(
      checkSentence(
        { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "read", sailings: 0 },
        zones,
      ),
    ).toBe("Checked for 2028-12-01, read 2028-12-01 10:00am: 0 sailings found.");
  });

  it("links a sailing no longer listed by its id, its ship's name only in the link's text", () => {
    expect(
      sailingLink({
        id: OTHER_SAILING_ID,
        line: "norwegian",
        ship: "Norwegian Made*Up!",
        date: "2029-04-01",
        listed: false,
        firstListed: null,
        lastListed: "2028-11-30",
        changeDays: ["2028-11-30"],
        lastChangeDay: "2028-11-30",
      }),
    ).toEqual({
      href: `/sailings/${OTHER_SAILING_ID}`,
      text: "Norwegian Made*Up!, 2029-04-01",
      listing: "No longer listed. Last listed 2028-11-30.",
    });
  });

  // A sailing with no id gets no link, its words unchanged (D143 6).
  it("gives a sailing whose id is null no link, and the same words", () => {
    expect(
      sailingLink({
        id: null,
        line: "celebrity",
        ship: "Celebrity Made Up",
        date: "2029-05-02",
        listed: true,
        firstListed: "2028-11-02",
        lastListed: "2028-12-01",
        changeDays: [],
        lastChangeDay: null,
      }),
    ).toEqual({
      href: null,
      text: "Celebrity Made Up, 2029-05-02",
      listing: "Listed now. First listed 2028-11-02. Last listed 2028-12-01.",
    });
  });
});
