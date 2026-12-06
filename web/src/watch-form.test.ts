import { describe, expect, it } from "vitest";

import { WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import { type Answer, APP_ORIGIN, FakeFetch, fakeContext, userJson } from "./testing.ts";
import { LOADING, MAX_TITLE, WatchForm, type WatchFormView } from "./watch-form.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;
const WATCH_ID = "7c6b5a4f-3e2d-4c1b-9a0f-8e7d6c5b4a3f";
const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const NORWEGIAN = "https://www.ncl.com/vacations?made-up=2";
const WATCH = {
  id: WATCH_ID,
  title: "2029-03 (Mediterranean)",
  searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
};

interface Started {
  readonly form: WatchForm;
  readonly views: WatchFormView[];
  readonly fake: FakeFetch;
  readonly navigated: string[];
}

/** The form at `pathname`, started for `clerk`, the fake API giving `answers` after the login. */
async function started(
  pathname: string,
  clerk: ClerkLike | "unavailable",
  answers: readonly Answer[],
): Promise<Started> {
  const fake = new FakeFetch(...answers);
  const views: WatchFormView[] = [];
  const navigated: string[] = [];
  const context = fakeContext(clerk, fake.fetch, pathname, "Asia/Tokyo", (path) => {
    navigated.push(path);
  });
  const form = new WatchForm(context, (view) => {
    views.push(view);
  });
  await form.start();
  return { form, views, fake, navigated };
}

function submission(): Event {
  return new Event("submit", { cancelable: true });
}

describe("WatchForm, new", () => {
  it("shows an empty field for each line, and calls nothing but the login", async () => {
    const { views, fake } = await started("/watches/new", new FakeClerk(true), [LOGIN]);
    expect(views).toEqual([
      {
        ...LOADING,
        loading: false,
        ready: true,
        heading: "New watch",
        submitLabel: "Make the watch",
      },
    ]);
    expect(views[0]?.urls.map(({ label, url }) => [label, url])).toEqual([
      ["Celebrity Cruises search URL", ""],
      ["Norwegian Cruise Line search URL", ""],
    ]);
    expect(fake.sent).toHaveLength(1);
  });

  it("sends only the lines filled in, trimmed, and goes to the new watch's page", async () => {
    const { form, fake, navigated } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 201, body: WATCH },
    ]);
    form.setTitle("  2029-03 (Mediterranean) ");
    form.setUrl("norwegian", ` ${NORWEGIAN}\n`);
    form.setUrl("celebrity", "   ");
    const event = submission();
    await form.submit(event);
    expect(event.defaultPrevented).toBe(true);
    expect(fake.sent.at(-1)).toEqual(
      expect.objectContaining({
        method: "POST",
        url: "https://api.example.com/watches",
        body: {
          title: "2029-03 (Mediterranean)",
          searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
        },
      }),
    );
    expect(navigated).toEqual([`/watches/${WATCH_ID}`]);
  });

  it.each([
    ["an empty title", "   ", WORDS.invalidTitle],
    ["a title over 100 characters", "x".repeat(MAX_TITLE + 1), WORDS.invalidTitle],
    ["a title holding a tab", "Jan\t2028", WORDS.invalidTitle],
  ])("refuses %s before sending", async (_name, title, words) => {
    const { form, fake, views } = await started("/watches/new", new FakeClerk(true), [LOGIN]);
    form.setTitle(title);
    form.setUrl("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent).toHaveLength(1);
    expect(views.at(-1)?.error).toBe(words);
  });

  it("counts a title's characters, not its UTF-16 units, as the API does", async () => {
    const { form, fake } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 201, body: WATCH },
    ]);
    form.setTitle("🚢".repeat(MAX_TITLE));
    form.setUrl("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent).toHaveLength(2);
  });

  it("refuses a watch with no search before sending", async () => {
    const { form, fake, views } = await started("/watches/new", new FakeClerk(true), [LOGIN]);
    form.setTitle("A title");
    await form.submit(submission());
    expect(fake.sent).toHaveLength(1);
    expect(views.at(-1)?.error).toBe(WORDS.noSearches);
  });

  it("sends the watch once when it is submitted twice before the API answers", async () => {
    const { form, fake, navigated } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 201, body: WATCH },
      { status: 201, body: WATCH },
    ]);
    form.setTitle("A title");
    form.setUrl("norwegian", NORWEGIAN);
    await Promise.all([form.submit(submission()), form.submit(submission())]);
    expect(fake.sent.filter(({ url }) => url.endsWith("/watches"))).toHaveLength(1);
    expect(navigated).toEqual([`/watches/${WATCH_ID}`]);
  });

  it("shows the API's 400 in words, keeps what was typed, and stays", async () => {
    const { form, views, navigated } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      {
        status: 400,
        body: { error: "invalid_search", message: "Not shown." },
      },
    ]);
    form.setTitle("A title");
    form.setUrl("celebrity", "https://www.example.com/search");
    await form.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ busy: false, title: "A title", error: WORDS.invalidSearch }),
    );
    expect(navigated).toEqual([]);
  });

  it("shows a 409 no_user in its words", async () => {
    const { form, views } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 409, body: { error: "no_user", message: "Not shown." } },
    ]);
    form.setTitle("A title");
    form.setUrl("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(views.at(-1)?.error).toBe(WORDS.noUser);
  });

  it("offers sign-in when the sign-in ends before the watch is sent", async () => {
    const clerk = new FakeClerk(true);
    const { form, views, fake } = await started("/watches/new", clerk, [LOGIN]);
    clerk.tokensLeft = 0;
    form.setTitle("A title");
    form.setUrl("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent).toHaveLength(1);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: true, error: WORDS.signedOut }),
    );
  });

  it("asks a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const { form, views, fake } = await started("/watches/new", clerk, []);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: true, prompt: "Sign in to make a watch." }),
    );
    await form.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/watches/new`]);
    expect(fake.sent).toEqual([]);
  });

  it("says, in words, that Clerk could not be loaded", async () => {
    const { views } = await started("/watches/new", "unavailable", []);
    expect(views.at(-1)?.error).toBe(UNAVAILABLE);
  });

  it("offers sign-in when the login finds no one signed in", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 0;
    const { views } = await started("/watches/new", clerk, []);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: true, error: WORDS.signedOut }),
    );
  });
});

describe("WatchForm, change", () => {
  const PATH = `/watches/${WATCH_ID}/change`;

  it("fills the form in from GET /watches/{id}", async () => {
    const { views, fake } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
    ]);
    expect(views).toEqual([
      {
        ...LOADING,
        loading: false,
        ready: true,
        heading: "Change the watch",
        submitLabel: "Save the changes",
        cancelHref: `/watches/${WATCH_ID}`,
        title: WATCH.title,
        urls: [
          {
            cruiseLine: "celebrity",
            id: "url-celebrity",
            label: "Celebrity Cruises search URL",
            url: "",
          },
          {
            cruiseLine: "norwegian",
            id: "url-norwegian",
            label: "Norwegian Cruise Line search URL",
            url: NORWEGIAN,
          },
        ],
      },
    ]);
    expect(fake.sent.at(-1)?.url).toBe(`https://api.example.com/watches/${WATCH_ID}`);
  });

  it("sends the title and the whole list with PATCH, and goes back to the watch", async () => {
    const { form, fake, navigated } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      { status: 200, body: WATCH },
    ]);
    form.setTitle("Renamed");
    form.setUrl("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent.at(-1)).toEqual(
      expect.objectContaining({
        method: "PATCH",
        url: `https://api.example.com/watches/${WATCH_ID}`,
        body: {
          title: "Renamed",
          searches: [
            { cruiseLine: "celebrity", url: CELEBRITY },
            { cruiseLine: "norwegian", url: NORWEGIAN },
          ],
        },
      }),
    );
    expect(navigated).toEqual([`/watches/${WATCH_ID}`]);
  });

  it("shows the API's 400 to a change in words, and stays", async () => {
    const { form, views, navigated } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      { status: 400, body: { error: "two_searches_for_one_line", message: "Not shown." } },
    ]);
    form.setTitle("Renamed");
    await form.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        busy: false,
        title: "Renamed",
        error: WORDS.twoSearchesForOneLine,
      }),
    );
    expect(navigated).toEqual([]);
  });

  it("removes a line's search when its field is emptied", async () => {
    const { form, fake } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      {
        status: 200,
        body: {
          ...WATCH,
          searches: [...WATCH.searches, { cruiseLine: "celebrity", url: CELEBRITY }],
        },
      },
    ]);
    fake.answer({ status: 200, body: WATCH });
    form.setUrl("celebrity", "");
    await form.submit(submission());
    expect(fake.sent.at(-1)?.body).toEqual({
      title: WATCH.title,
      searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
    });
  });

  it("shows the one Not found page for a watch that is not found", async () => {
    const { views } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 404, body: { error: "not_found", message: "Not shown." } },
    ]);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ notFound: true, ready: false, error: null }),
    );
  });

  it("shows another failure to read the watch in words", async () => {
    const { views } = await started(PATH, new FakeClerk(true), [LOGIN, { status: 500, body: {} }]);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ notFound: false, ready: false, error: WORDS.server }),
    );
  });

  it("asks a signed-out visitor to sign in, and comes back to the change", async () => {
    const clerk = new FakeClerk(false);
    const { form, views } = await started(PATH, clerk, []);
    expect(views.at(-1)?.prompt).toBe("Sign in to change this watch.");
    await form.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}${PATH}`]);
  });
});
