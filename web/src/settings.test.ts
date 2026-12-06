import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import {
  ENTER_A_ZONE,
  LOADING,
  SIGN_IN_PROMPT,
  Settings,
  type SettingsView,
  storedSentence,
} from "./settings.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, ignore, USER_ID, userJson } from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;

interface Started {
  readonly settings: Settings;
  readonly views: SettingsView[];
  readonly fake: FakeFetch;
}

/** The page for a signed-in user whose stored zone is `stored`, in a browser in `browserZone`. */
async function started(
  stored: string | null,
  browserZone: string | null = "Asia/Tokyo",
): Promise<Started> {
  const fake = new FakeFetch(LOGIN, { status: 200, body: userJson(stored) });
  const views: SettingsView[] = [];
  const settings = new Settings(
    fakeContext(new FakeClerk(true), fake.fetch, "/settings", browserZone),
    (view) => {
      views.push(view);
    },
  );
  await settings.start();
  return { settings, views, fake };
}

/** Every view a page for `clerk` and `fake` shows as it starts. */
async function startViews(clerk: ClerkLike | "unavailable", send: Fetch): Promise<SettingsView[]> {
  const views: SettingsView[] = [];
  await new Settings(fakeContext(clerk, send, "/settings"), (view) => {
    views.push(view);
  }).start();
  return views;
}

function submission(): Event {
  return new Event("submit", { cancelable: true });
}

describe("Settings", () => {
  it("shows the stored zone, read with GET /users/{id}", async () => {
    const { views, fake } = await started("Europe/Lisbon");
    expect(views).toEqual([
      {
        ...LOADING,
        loading: false,
        ready: true,
        stored: "Your time zone is Europe/Lisbon.",
        canClear: true,
        browserZone: "Asia/Tokyo",
      },
    ]);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
      `GET https://api.example.com/users/${USER_ID}`,
    ]);
  });

  it("says when no zone is stored, and offers no clearing", async () => {
    const { views } = await started(null);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ stored: storedSentence(null), canClear: false }),
    );
  });

  it("does not offer the browser's zone when it is the one stored", async () => {
    const { views } = await started("Asia/Tokyo");
    expect(views.at(-1)?.browserZone).toBeNull();
  });

  it("does not offer the browser's zone when the browser names none", async () => {
    const { views } = await started(null, null);
    expect(views.at(-1)?.browserZone).toBeNull();
  });

  it("sets a typed zone, trimmed, with PATCH /users/{id}", async () => {
    const { settings, fake, views } = await started(null);
    fake.answer({ status: 200, body: userJson("Europe/Lisbon") });
    const event = submission();
    await settings.submit(event, "  Europe/Lisbon ");
    expect(event.defaultPrevented).toBe(true);
    expect(fake.sent.at(-1)).toEqual(
      expect.objectContaining({
        method: "PATCH",
        url: `https://api.example.com/users/${USER_ID}`,
        body: { timeZone: "Europe/Lisbon" },
      }),
    );
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        stored: "Your time zone is Europe/Lisbon.",
        canClear: true,
        busy: false,
        notice: "Your time zone is now Europe/Lisbon.",
        error: null,
      }),
    );
  });

  it("shows the API's refusal of an unknown zone in words", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer({
      status: 400,
      body: { error: "invalid_time_zone", message: "The time zone is not a name." },
    });
    await settings.submit(submission(), "Mars/Olympus_Mons");
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        stored: "Your time zone is Europe/Lisbon.",
        busy: false,
        error: WORDS.invalidTimeZone,
      }),
    );
  });

  it("sends nothing for an empty entry, and says what to enter", async () => {
    const { settings, fake, views } = await started(null);
    await settings.submit(submission(), "   ");
    expect(fake.sent).toHaveLength(2);
    expect(views.at(-1)?.error).toBe(ENTER_A_ZONE);
  });

  it("clears the stored zone with a null", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer({ status: 200, body: userJson(null) });
    await settings.clear();
    expect(fake.sent.at(-1)?.body).toEqual({ timeZone: null });
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        stored: storedSentence(null),
        canClear: false,
        notice: "Your time zone is cleared.",
      }),
    );
  });

  it("stores the browser's zone", async () => {
    const { settings, fake, views } = await started(null);
    fake.answer({ status: 200, body: userJson("Asia/Tokyo") });
    await settings.useBrowserZone();
    expect(fake.sent.at(-1)?.body).toEqual({ timeZone: "Asia/Tokyo" });
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ stored: "Your time zone is Asia/Tokyo.", browserZone: null }),
    );
  });

  it("is busy while a change is sent, and sends no second one meanwhile", async () => {
    const { settings, fake, views } = await started(null);
    fake.answer({ status: 200, body: userJson("Asia/Tokyo") });
    await Promise.all([settings.useBrowserZone(), settings.clear()]);
    expect(fake.sent.filter(({ method }) => method === "PATCH")).toHaveLength(1);
    expect(views.some(({ busy }) => busy)).toBe(true);
    expect(views.at(-1)?.busy).toBe(false);
  });

  it("shows a failed change in words, keeping what is stored", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer("offline");
    await settings.clear();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        stored: "Your time zone is Europe/Lisbon.",
        busy: false,
        error: WORDS.network,
      }),
    );
  });

  it("offers sign-in again when Clerk gives no token for the read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const views = await startViews(clerk, new FakeFetch(LOGIN).fetch);
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, error: WORDS.signedOut },
    ]);
  });

  it("offers sign-in again when Clerk refuses a token for a change, keeping the form", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 2;
    clerk.endByRejecting = true;
    const fake = new FakeFetch(LOGIN, { status: 200, body: userJson("Europe/Lisbon") });
    const views: SettingsView[] = [];
    const settings = new Settings(fakeContext(clerk, fake.fetch, "/settings"), (view) => {
      views.push(view);
    });
    await settings.start();
    await settings.clear();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        ready: true,
        stored: "Your time zone is Europe/Lisbon.",
        busy: false,
        canSignIn: true,
        error: WORDS.sessionEnded,
      }),
    );
    expect(fake.sent).toHaveLength(2);
    await settings.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/settings`]);
  });

  it("offers sign-in again when Clerk refuses the login's token", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 0;
    clerk.endByRejecting = true;
    const views = await startViews(clerk, new FakeFetch().fetch);
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, error: WORDS.sessionEnded },
    ]);
  });

  it("offers no sign-in for a failed change that is not a sign-out", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer({ status: 429 });
    await settings.clear();
    expect(views.at(-1)).toEqual(expect.objectContaining({ canSignIn: false, error: WORDS.busy }));
  });

  it("shows a failed read in words", async () => {
    const views = await startViews(
      new FakeClerk(true),
      new FakeFetch(LOGIN, { status: 404 }).fetch,
    );
    expect(views).toEqual([{ ...LOADING, loading: false, error: WORDS.notFound }]);
  });

  it("asks a signed-out visitor to sign in, and comes back to /settings", async () => {
    const clerk = new FakeClerk(false);
    const views: SettingsView[] = [];
    const settings = new Settings(
      fakeContext(clerk, new FakeFetch().fetch, "/settings"),
      (view) => {
        views.push(view);
      },
    );
    await settings.start();
    expect(views).toEqual([
      { ...LOADING, loading: false, canSignIn: true, prompt: SIGN_IN_PROMPT },
    ]);
    await settings.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/settings`]);
  });

  it("changes nothing for a signed-out visitor", async () => {
    const fake = new FakeFetch();
    const settings = new Settings(
      fakeContext(new FakeClerk(false), fake.fetch, "/settings"),
      ignore,
    );
    await settings.start();
    await settings.clear();
    await settings.useBrowserZone();
    await settings.submit(submission(), "Europe/Lisbon");
    expect(fake.sent).toEqual([]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await startViews("unavailable", new FakeFetch().fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: UNAVAILABLE }]);
  });

  it("shows a failed login in words", async () => {
    const views = await startViews(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toEqual([{ ...LOADING, loading: false, error: WORDS.unauthorized }]);
  });
});
