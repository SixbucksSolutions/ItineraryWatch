import { describe, expect, it } from "vitest";

import { WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import { type Answer, APP_ORIGIN, FakeFetch, fakeContext, ignore, userJson } from "./testing.ts";
import { WatchForm } from "./watch-form.ts";
import { IDS, SIGN_IN, type WatchFormView } from "./watch-form-view.ts";
import { type SavedStorage, savedKey } from "./watch-saved.ts";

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
  /** The tab's `sessionStorage`, in memory. */
  readonly stored: ReadonlyMap<string, string>;
}

/** A storage in memory, as `sessionStorage` is for one tab. */
class MemoryStorage implements SavedStorage {
  public readonly items = new Map<string, string>();

  public readonly getItem = (key: string): string | null => this.items.get(key) ?? null;

  public readonly setItem = (key: string, value: string): void => {
    this.items.set(key, value);
  };

  public readonly removeItem = (key: string): void => {
    this.items.delete(key);
  };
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
  const storage = new MemoryStorage();
  const form = new WatchForm(
    context,
    (view) => {
      views.push(view);
    },
    () => storage,
  );
  await form.start();
  return { form, views, fake, navigated, stored: storage.items };
}

/** The last view the form showed. */
function last(views: readonly WatchFormView[]): WatchFormView {
  const view = views.at(-1);
  if (view === undefined) {
    throw new Error("No view was shown.");
  }
  return view;
}

function submission(): Event {
  return new Event("submit", { cancelable: true });
}

describe("WatchForm, new", () => {
  it("draws its heading and link back before the session is known, and keeps them (D260)", async () => {
    const fake = new FakeFetch(LOGIN);
    const form = new WatchForm(
      fakeContext(new FakeClerk(false), fake.fetch, "/watches/new"),
      ignore,
    );
    expect(form.view).toMatchObject({
      phase: "unknown",
      heading: "Make a new watch",
      back: { href: "/", text: "Your watches" },
      loading: "Loading the form",
      prompt: "",
    });
    await form.start();
    expect(form.view).toMatchObject({
      phase: "signedOut",
      heading: "Make a new watch",
      back: { href: "/", text: "Your watches" },
    });
  });

  it("draws the empty form once the session is known, and calls nothing but the login", async () => {
    const { views, fake } = await started("/watches/new", new FakeClerk(true), [LOGIN]);
    expect(views).toHaveLength(1);
    const view = last(views);
    expect(view).toMatchObject({
      phase: "ready",
      heading: "Make a new watch",
      back: { href: "/", text: "Your watches" },
      saveText: "Save this watch",
      cancelHref: "/",
      removal: null,
    });
    expect(view.urls.map(({ label, help, value }) => [label, help, value])).toStrictEqual([
      ["Celebrity Cruises", "An address from Celebrity's site", ""],
      ["Norwegian Cruise Line", "An address from Norwegian's site", ""],
    ]);
    expect(fake.sent).toHaveLength(1);
  });

  it("sends only the lines filled in, trimmed, and goes to the new watch's page", async () => {
    const { form, fake, navigated, views, stored } = await started(
      "/watches/new",
      new FakeClerk(true),
      [LOGIN, { status: 201, body: WATCH }],
    );
    form.setField("title", "  2029-03 (Mediterranean) ");
    form.setField("norwegian", ` ${NORWEGIAN}\n`);
    form.setField("celebrity", "   ");
    const event = submission();
    await form.submit(event);
    expect(event.defaultPrevented).toBe(true);
    expect(fake.sent.at(-1)).toStrictEqual(
      expect.objectContaining({
        method: "POST",
        url: "https://api.example.com/watches",
        body: {
          title: "2029-03 (Mediterranean)",
          searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
        },
      }),
    );
    expect(last(views)).toMatchObject({ saving: true, saveText: "Saving" });
    expect(navigated).toStrictEqual([`/watches/${WATCH_ID}`]);
    expect([...stored]).toStrictEqual([[savedKey(WATCH_ID), "new"]]);
  });

  it("says what is wrong beside each field and in a summary first, and sends nothing", async () => {
    const { form, fake, views } = await started("/watches/new", new FakeClerk(true), [LOGIN]);
    form.setField("norwegian", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent).toHaveLength(1);
    const view = last(views);
    expect(view.problemsHeading).toBe("2 things need putting right");
    expect(view.problems.map((problem) => problem.href)).toStrictEqual([
      "#field-title",
      "#field-norwegian",
    ]);
    expect(view.title.error).toBe("Give this watch a name.");
    expect(view.urls.map((url) => url.error)).toStrictEqual([
      null,
      "This address is not from Norwegian's site. Search there, then copy the whole address.",
    ]);
    expect(view.urls[1]?.value).toBe(CELEBRITY);
    expect(view.focus?.id).toBe(IDS.problems);
  });

  it("clears the summary once the form is put right", async () => {
    const { form, views } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 201, body: WATCH },
    ]);
    await form.submit(submission());
    form.setField("title", "A name");
    form.setField("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(last(views)).toMatchObject({ problems: [], problemsHeading: "" });
    expect(last(views).title.error).toBeNull();
  });

  it("sends the watch once when it is submitted twice before the API answers", async () => {
    const { form, fake, navigated } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 201, body: WATCH },
      { status: 201, body: WATCH },
    ]);
    form.setField("title", "A title");
    form.setField("norwegian", NORWEGIAN);
    await Promise.all([form.submit(submission()), form.submit(submission())]);
    expect(fake.sent.filter(({ url }) => url.endsWith("/watches"))).toHaveLength(1);
    expect(navigated).toStrictEqual([`/watches/${WATCH_ID}`]);
  });

  it("says the watch was not saved, in the client's words, above its button, and stays", async () => {
    const { form, views, navigated } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 400, body: { error: "invalid_search", message: "Not shown." } },
    ]);
    form.setField("title", "A title");
    form.setField("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(last(views)).toMatchObject({
      saving: false,
      saveText: "Save this watch",
      notSaved: WORDS.invalidSearch,
      focus: { id: IDS.submit },
    });
    expect(last(views).title.value).toBe("A title");
    expect(navigated).toStrictEqual([]);
  });

  it("shows a 409 no_user in its words", async () => {
    const { form, views } = await started("/watches/new", new FakeClerk(true), [
      LOGIN,
      { status: 409, body: { error: "no_user", message: "Not shown." } },
    ]);
    form.setField("title", "A title");
    form.setField("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(last(views).notSaved).toBe(WORDS.noUser);
  });

  it("offers sign-in when the sign-in ends before the watch is sent", async () => {
    const clerk = new FakeClerk(true);
    const { form, views, fake } = await started("/watches/new", clerk, [LOGIN]);
    clerk.tokensLeft = 0;
    form.setField("title", "A title");
    form.setField("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent).toHaveLength(1);
    expect(last(views)).toMatchObject({ canSignIn: true, notSaved: WORDS.signedOut });
  });

  it("asks a signed-out visitor to sign in, comes back here, and calls nothing", async () => {
    const clerk = new FakeClerk(false);
    const { form, views, fake } = await started("/watches/new", clerk, []);
    expect(views).toHaveLength(1);
    expect(last(views)).toMatchObject({
      phase: "signedOut",
      canSignIn: true,
      heading: "Make a new watch",
      prompt: SIGN_IN.make,
    });
    await form.signIn();
    expect(clerk.signInsTo).toStrictEqual([`${APP_ORIGIN}/watches/new`]);
    expect(fake.sent).toStrictEqual([]);
  });

  it("says, in words, that Clerk could not be loaded, and offers to try again", async () => {
    const { views, form, navigated } = await started("/watches/new", "unavailable", []);
    expect(last(views)).toMatchObject({
      phase: "failed",
      heading: "Make a new watch",
      error: UNAVAILABLE,
    });
    form.again();
    expect(navigated).toStrictEqual(["/watches/new"]);
  });

  it("offers sign-in when the login finds no one signed in", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 0;
    const { views } = await started("/watches/new", clerk, []);
    expect(last(views)).toMatchObject({
      phase: "signedOut",
      canSignIn: true,
      error: WORDS.signedOut,
    });
  });
});

describe("WatchForm, change", () => {
  const PATH = `/watches/${WATCH_ID}/change`;

  it("draws its heading before the session is known, and its link back once the watch is read", async () => {
    const fake = new FakeFetch(LOGIN, { status: 200, body: WATCH });
    const form = new WatchForm(fakeContext(new FakeClerk(true), fake.fetch, PATH), ignore);
    expect(form.view).toMatchObject({
      phase: "unknown",
      heading: "Change this watch",
      back: null,
      loading: "Loading this watch",
    });
    await form.start();
    expect(form.view).toMatchObject({
      phase: "ready",
      heading: "Change this watch",
      back: { href: `/watches/${WATCH_ID}`, text: WATCH.title },
    });
  });

  it("keeps its heading in every state, the failure and the sign-in under it", async () => {
    const failed = await started(PATH, new FakeClerk(true), [LOGIN, "offline"]);
    const out = await started(PATH, new FakeClerk(false), []);
    expect(failed.views.map(({ phase, heading }) => [phase, heading])).toStrictEqual([
      ["loading", "Change this watch"],
      ["failed", "Change this watch"],
    ]);
    expect(out.views.map(({ phase, heading, prompt }) => [phase, heading, prompt])).toStrictEqual([
      ["signedOut", "Change this watch", SIGN_IN.change],
    ]);
  });

  it("shows the shapes, then fills the form in from GET /watches/{id}", async () => {
    const { views, fake } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
    ]);
    expect(views.map((view) => view.phase)).toStrictEqual(["loading", "ready"]);
    expect(views[0]?.back).toBeNull();
    const view = last(views);
    expect(view).toMatchObject({
      heading: "Change this watch",
      back: { href: `/watches/${WATCH_ID}`, text: WATCH.title },
      saveText: "Save the changes",
      cancelHref: `/watches/${WATCH_ID}`,
      removal: {
        asking: false,
        question: `Remove “${WATCH.title}”?`,
        busy: false,
        failed: null,
      },
    });
    expect(view.title.value).toBe(WATCH.title);
    expect(view.urls.map((url) => [url.key, url.value])).toStrictEqual([
      ["celebrity", ""],
      ["norwegian", NORWEGIAN],
    ]);
    expect(fake.sent.at(-1)?.url).toBe(`https://api.example.com/watches/${WATCH_ID}`);
  });

  it("sends the title and the whole list with PATCH, and goes back to the watch", async () => {
    const { form, fake, navigated, stored } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      { status: 200, body: WATCH },
    ]);
    form.setField("title", "Renamed");
    form.setField("celebrity", CELEBRITY);
    await form.submit(submission());
    expect(fake.sent.at(-1)).toStrictEqual(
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
    expect(navigated).toStrictEqual([`/watches/${WATCH_ID}`]);
    expect([...stored]).toStrictEqual([[savedKey(WATCH_ID), "changed"]]);
  });

  it("says a change was not saved, in words, and stays", async () => {
    const { form, views, navigated, stored } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      { status: 400, body: { error: "two_searches_for_one_line", message: "Not shown." } },
    ]);
    form.setField("title", "Renamed");
    await form.submit(submission());
    expect(last(views)).toMatchObject({ saving: false, notSaved: WORDS.twoSearchesForOneLine });
    expect(last(views).title.value).toBe("Renamed");
    expect(navigated).toStrictEqual([]);
    expect(stored.size).toBe(0);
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
    form.setField("celebrity", "");
    await form.submit(submission());
    expect(fake.sent.at(-1)?.body).toStrictEqual({
      title: WATCH.title,
      searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
    });
  });

  it("asks before removing, keeps the watch on No, and removes nothing", async () => {
    const { form, views, fake } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
    ]);
    await form.remove();
    expect(fake.sent).toHaveLength(2);
    form.askToRemove();
    expect(last(views)).toMatchObject({
      removal: { asking: true, yesText: "Yes, remove it" },
      focus: { id: IDS.question },
    });
    form.keep();
    expect(last(views)).toMatchObject({ removal: { asking: false }, focus: { id: IDS.ask } });
    await form.remove();
    expect(fake.sent).toHaveLength(2);
  });

  it("removes the watch once confirmed, and goes to the watches", async () => {
    const { form, views, fake, navigated } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      { status: 204 },
    ]);
    form.askToRemove();
    await Promise.all([form.remove(), form.remove()]);
    expect(fake.sent.filter((sent) => sent.method === "DELETE")).toHaveLength(1);
    expect(fake.sent.at(-1)).toMatchObject({
      method: "DELETE",
      url: `https://api.example.com/watches/${WATCH_ID}`,
    });
    expect(last(views).removal).toMatchObject({ busy: true, yesText: "Removing" });
    expect(navigated).toStrictEqual(["/"]);
  });

  it("says the watch was not removed, in words, beside its buttons, and stays", async () => {
    const { form, views, navigated } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 200, body: WATCH },
      "offline",
    ]);
    form.askToRemove();
    await form.remove();
    expect(last(views)).toMatchObject({
      removal: { asking: true, busy: false, yesText: "Yes, remove it", failed: WORDS.network },
      focus: { id: IDS.remove },
    });
    expect(navigated).toStrictEqual([]);
  });

  it("shows the one Not found page for a watch that is not found", async () => {
    const { views } = await started(PATH, new FakeClerk(true), [
      LOGIN,
      { status: 404, body: { error: "not_found", message: "Not shown." } },
    ]);
    expect(last(views)).toMatchObject({ phase: "notFound", error: null });
  });

  it("shows another failure to read the watch in words", async () => {
    const { views } = await started(PATH, new FakeClerk(true), [LOGIN, { status: 500, body: {} }]);
    expect(last(views)).toMatchObject({
      phase: "failed",
      heading: "Change this watch",
      prompt: "",
      error: WORDS.server,
    });
  });

  it("asks a signed-out visitor to sign in, and comes back to the change", async () => {
    const clerk = new FakeClerk(false);
    const { form, views } = await started(PATH, clerk, []);
    expect(last(views)).toMatchObject({
      phase: "signedOut",
      heading: "Change this watch",
      prompt: SIGN_IN.change,
    });
    await form.signIn();
    expect(clerk.signInsTo).toStrictEqual([`${APP_ORIGIN}${PATH}`]);
  });
});
