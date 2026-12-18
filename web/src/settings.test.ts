import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { SWITCH_FAILED } from "./context.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { UNAVAILABLE } from "./session.ts";
import {
  DEFAULT_ZONE,
  deviceSentence,
  LOADING,
  placeName,
  savedWords,
  Settings,
  type SettingsView,
  zoneGroups,
} from "./settings.ts";
import { APP_ORIGIN, FakeFetch, fakeContext, ignore, USER_ID, userJson } from "./testing.ts";

const LOGIN = { status: 200, body: userJson(null) } as const;

interface Started {
  readonly settings: Settings;
  readonly views: SettingsView[];
  readonly fake: FakeFetch;
  readonly clerk: FakeClerk;
}

/** The page for a signed-in user whose stored zone is `stored`, in a browser in `browserZone`. */
async function started(
  stored: string | null,
  browserZone: string | null = "Asia/Tokyo",
): Promise<Started> {
  const fake = new FakeFetch(LOGIN, { status: 200, body: userJson(stored) });
  const views: SettingsView[] = [];
  const clerk = new FakeClerk(true);
  const settings = new Settings(
    fakeContext(clerk, fake.fetch, "/settings", browserZone),
    (view) => {
      views.push(view);
    },
  );
  await settings.start();
  return { settings, views, fake, clerk };
}

/** Every view a page for `clerk` and `send` shows as it starts. */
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

/** The places in `view`'s list, by zone. */
function zonesOf(view: SettingsView | undefined): string[] {
  return view?.groups.flatMap((group) => group.zones.map(({ value }) => value)) ?? [];
}

describe("the words of a place", () => {
  it.each([
    ["America/New_York", "New York"],
    ["America/Argentina/Buenos_Aires", "Buenos Aires, Argentina"],
    ["Europe/Lisbon", "Lisbon"],
    ["UTC", "UTC"],
  ])("says %s as %s", (zone: string, words: string) => {
    expect(placeName(zone)).toBe(words);
  });

  it("says what the device is on, and falls back to UTC", () => {
    expect(deviceSentence("Asia/Tokyo")).toBe("This one is on Tokyo time.");
    expect(deviceSentence()).toBe("This one is on UTC time.");
  });

  it("says what was saved", () => {
    expect(savedWords("America/New_York")).toBe("Saved. Times are now shown for New York.");
    expect(savedWords(null)).toBe("Saved. Times now follow the device you are using.");
  });
});

describe("zoneGroups", () => {
  it("groups places by region, in order, with the extra ones, and leaves out a zone with no region", () => {
    const groups = zoneGroups(
      ["Europe/Lisbon", "America/Chicago", "UTC", "Europe/Berlin"],
      ["America/New_York"],
      [],
    );
    expect(groups.map(({ region }) => region)).toEqual(["America", "Europe"]);
    expect(groups[1]?.zones).toEqual([
      { value: "Europe/Berlin", label: "Berlin" },
      { value: "Europe/Lisbon", label: "Lisbon" },
    ]);
    expect(groups[0]?.zones.map(({ value }) => value)).toEqual([
      "America/Chicago",
      "America/New_York",
    ]);
  });

  it("keeps a stored zone that has no region, in a group of its own", () => {
    const groups = zoneGroups(["Europe/Lisbon"], [], ["UTC"]);
    expect(groups.map(({ region }) => region)).toEqual(["Europe", "Other"]);
    expect(groups[1]?.zones).toEqual([{ value: "UTC", label: "UTC" }]);
  });
});

describe("Settings", () => {
  it("shows the device's time when no zone is stored, read with GET /users/{id}", async () => {
    const { views, fake } = await started(null);
    expect(views).toHaveLength(1);
    expect(views[0]).toEqual(
      expect.objectContaining({
        phase: "ready",
        kind: "device",
        zone: DEFAULT_ZONE,
        device: "This one is on Tokyo time.",
        busy: false,
        said: null,
        signOutError: null,
      }),
    );
    expect(zonesOf(views[0])).toContain("Asia/Tokyo");
    expect(zonesOf(views[0])).toContain(DEFAULT_ZONE);
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      "POST https://api.example.com/login",
      `GET https://api.example.com/users/${USER_ID}`,
    ]);
  });

  it("shows a stored zone as the place chosen, even one the browser does not list", async () => {
    const { views } = await started("Europe/Lisbon");
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ phase: "ready", kind: "fixed", zone: "Europe/Lisbon" }),
    );
    const utc = await started("UTC");
    expect(zonesOf(utc.views.at(-1))).toContain("UTC");
  });

  it("stores the place chosen with PATCH /users/{id}, and says so", async () => {
    const { settings, fake, views } = await started(null);
    settings.chooseZone("Europe/Lisbon");
    expect(views.at(-1)).toEqual(expect.objectContaining({ kind: "fixed", zone: "Europe/Lisbon" }));
    fake.answer({ status: 200, body: userJson("Europe/Lisbon") });
    const event = submission();
    const sending = settings.submit(event);
    expect(views.at(-1)?.busy).toBe(true);
    await sending;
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
        kind: "fixed",
        zone: "Europe/Lisbon",
        busy: false,
        said: { ok: true, words: "Saved. Times are now shown for Lisbon." },
      }),
    );
  });

  it("keeps the place in the list when a stored zone with no region is cleared", async () => {
    const { settings, fake, views } = await started("UTC");
    settings.chooseKind("device");
    fake.answer({ status: 200, body: userJson(null) });
    await settings.submit(submission());
    expect(views.at(-1)).toEqual(expect.objectContaining({ kind: "device", zone: "UTC" }));
    expect(zonesOf(views.at(-1))).toContain("UTC");
  });

  it("keeps a choice made while a save is being sent", async () => {
    const { settings, fake, views } = await started(null);
    settings.chooseZone("Europe/Lisbon");
    fake.answer({ status: 200, body: userJson("Europe/Lisbon") });
    const sending = settings.submit(submission());
    settings.chooseZone("Asia/Tokyo");
    await sending;
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        kind: "fixed",
        zone: "Asia/Tokyo",
        busy: false,
        said: { ok: true, words: "Saved. Times are now shown for Lisbon." },
      }),
    );
  });

  it("keeps the device's time chosen while a place was being sent", async () => {
    const { settings, fake, views } = await started(null);
    settings.chooseZone("Europe/Lisbon");
    fake.answer({ status: 200, body: userJson("Europe/Lisbon") });
    const sending = settings.submit(submission());
    settings.chooseKind("device");
    await sending;
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ kind: "device", zone: "Europe/Lisbon" }),
    );
  });

  it("clears the stored zone with a null when the device's time is chosen", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    settings.chooseKind("device");
    fake.answer({ status: 200, body: userJson(null) });
    await settings.submit(submission());
    expect(fake.sent.at(-1)?.body).toEqual({ timeZone: null });
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        kind: "device",
        zone: "Europe/Lisbon",
        said: { ok: true, words: "Saved. Times now follow the device you are using." },
      }),
    );
  });

  it("chooses a place by choosing it in the list, and the device again by its own choice", async () => {
    const { settings, views } = await started(null);
    settings.chooseZone("Asia/Tokyo");
    expect(views.at(-1)?.kind).toBe("fixed");
    settings.chooseKind("device");
    expect(views.at(-1)).toEqual(expect.objectContaining({ kind: "device", zone: "Asia/Tokyo" }));
  });

  it("shows the API's refusal in words beside the button, keeping the choice made", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer({
      status: 400,
      body: { error: "invalid_time_zone", message: "The time zone is not a name." },
    });
    settings.chooseZone("Asia/Tokyo");
    await settings.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        kind: "fixed",
        zone: "Asia/Tokyo",
        busy: false,
        canSignIn: false,
        said: { ok: false, words: WORDS.invalidTimeZone },
      }),
    );
  });

  it("is busy while a change is sent, and sends no second one meanwhile", async () => {
    const { settings, fake, views } = await started(null);
    fake.answer({ status: 200, body: userJson(null) });
    await Promise.all([settings.submit(submission()), settings.submit(submission())]);
    expect(fake.sent.filter(({ method }) => method === "PATCH")).toHaveLength(1);
    expect(views.some(({ busy }) => busy)).toBe(true);
    expect(views.at(-1)?.busy).toBe(false);
  });

  it("shows a failed change in words, keeping what is stored", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer("offline");
    settings.chooseKind("device");
    await settings.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        busy: false,
        kind: "device",
        said: { ok: false, words: WORDS.network },
      }),
    );
  });

  it("offers Sign in beside a change when Clerk refuses a token for it, keeping the choice", async () => {
    const { settings, fake, views, clerk } = await started("Europe/Lisbon");
    clerk.tokensLeft = 0;
    clerk.endByRejecting = true;
    settings.chooseKind("device");
    await settings.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        phase: "ready",
        kind: "device",
        canSignIn: true,
        said: { ok: false, words: WORDS.sessionEnded },
      }),
    );
    expect(fake.sent).toHaveLength(2);
    await settings.signIn();
    expect(clerk.signInsTo).toEqual([`${APP_ORIGIN}/settings`]);
  });

  it("offers no sign-in for a failed change that is not a sign-out", async () => {
    const { settings, fake, views } = await started("Europe/Lisbon");
    fake.answer({ status: 429 });
    settings.chooseKind("device");
    await settings.submit(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ canSignIn: false, said: { ok: false, words: WORDS.busy } }),
    );
  });

  it("signs out, to the signed-out home page, from here", async () => {
    const { settings, clerk, views } = await started(null);
    await settings.signOut();
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
    expect(views.at(-1)?.signOutError).toBeNull();
  });

  it("says in words that signing out failed, and stays on the page", async () => {
    const { settings, clerk, views } = await started(null);
    clerk.failRedirects = true;
    await settings.signOut();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ phase: "ready", signOutError: SWITCH_FAILED }),
    );
  });

  it("is the page that could not be loaded when Clerk gives no token for the read", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 1;
    const views = await startViews(clerk, new FakeFetch(LOGIN).fetch);
    expect(views).toEqual([
      { ...LOADING, phase: "failed", canSignOut: true, canSignIn: true, error: WORDS.signedOut },
    ]);
  });

  it("offers sign-in again when Clerk refuses the login's token", async () => {
    const clerk = new FakeClerk(true);
    clerk.tokensLeft = 0;
    clerk.endByRejecting = true;
    const views = await startViews(clerk, new FakeFetch().fetch);
    expect(views).toEqual([
      { ...LOADING, phase: "failed", canSignOut: true, canSignIn: true, error: WORDS.sessionEnded },
    ]);
  });

  it("shows a failed read in words, with no sign-in", async () => {
    const views = await startViews(
      new FakeClerk(true),
      new FakeFetch(LOGIN, { status: 404 }).fetch,
    );
    expect(views).toEqual([
      { ...LOADING, phase: "failed", canSignOut: true, error: WORDS.notFound },
    ]);
  });

  it("lets a user whose login failed sign out, as the words of their failure say", async () => {
    const clerk = new FakeClerk(true);
    const views: SettingsView[] = [];
    const settings = new Settings(
      fakeContext(clerk, new FakeFetch({ status: 401 }).fetch, "/settings"),
      (view) => {
        views.push(view);
      },
    );
    await settings.start();
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ phase: "failed", canSignOut: true, error: WORDS.unauthorized }),
    );
    await settings.signOut();
    expect(clerk.signOutsTo).toEqual([`${APP_ORIGIN}/`]);
  });

  it("offers no sign-out when Clerk could not load, since no one is signed in there", async () => {
    const views = await startViews("unavailable", new FakeFetch().fetch);
    expect(views[0]?.canSignOut).toBe(false);
  });

  it("loads the page again when it could not be loaded", () => {
    const paths: string[] = [];
    const settings = new Settings(
      fakeContext(new FakeClerk(true), new FakeFetch().fetch, "/settings", null, (path) => {
        paths.push(path);
      }),
      ignore,
    );
    settings.tryAgain();
    expect(paths).toEqual(["/settings"]);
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
    expect(views).toEqual([{ ...LOADING, phase: "signedOut" }]);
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
    await settings.submit(submission());
    expect(fake.sent).toEqual([]);
  });

  it("says, in words, that signing in is not available when Clerk could not load", async () => {
    const views = await startViews("unavailable", new FakeFetch().fetch);
    expect(views).toEqual([{ ...LOADING, phase: "failed", error: UNAVAILABLE }]);
  });

  it("shows a failed login in words", async () => {
    const views = await startViews(new FakeClerk(true), new FakeFetch({ status: 401 }).fetch);
    expect(views).toEqual([
      { ...LOADING, phase: "failed", canSignOut: true, error: WORDS.unauthorized },
    ]);
  });
});
