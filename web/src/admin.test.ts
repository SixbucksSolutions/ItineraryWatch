import { describe, expect, it } from "vitest";

import { Admin, type AdminView, CHOOSE_A_REMINDER, LOADING, NOT_FOUND } from "./admin.ts";
import {
  DEFAULT_SETTINGS,
  FAILING_ID,
  LINES_ANSWER,
  READ_ID,
  SEARCHES,
  STOPPED_WATCHES_ANSWER,
  UNCHECKED_ID,
  USERS_ANSWER,
  WATCHES_ANSWER,
} from "./admin-fixtures.ts";
import { NEVER, NO_SEARCHES, type Piece, REMINDER_CHOICES } from "./admin-view.ts";
import { type Answer, FakeFetch, fakeContext, ignore, type Sent, userJson } from "./testing.ts";
import { WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";

const ADMIN_LOGIN = { status: 200, body: userJson("Europe/Lisbon", true) } as const;
const NOT_FOUND_ANSWER = { status: 404, body: { error: "not_found", message: "None." } } as const;
const READS: readonly Answer[] = [
  { status: 200, body: SEARCHES },
  { status: 200, body: LINES_ANSWER },
  { status: 200, body: DEFAULT_SETTINGS },
  { status: 200, body: WATCHES_ANSWER },
];

/** A sentence's pieces as the words a person reads. */
function said(pieces?: readonly Piece[] | null): string {
  return (pieces ?? []).map(({ text }) => text).join("");
}

interface Started {
  readonly admin: Admin;
  readonly views: AdminView[];
  readonly fake: FakeFetch;
  readonly clerk: FakeClerk;
}

/** The page for `clerk`, given `answers` in turn, started. */
async function startedWith(
  clerk: ClerkLike | "unavailable",
  ...answers: readonly Answer[]
): Promise<Omit<Started, "clerk">> {
  const fake = new FakeFetch(...answers);
  const views: AdminView[] = [];
  const admin = new Admin(fakeContext(clerk, fake.fetch, "/admin"), (view) => {
    views.push(view);
  });
  await admin.start();
  return { admin, views, fake };
}

/** `GET /admin/users`' answer, read fifth (E0.12-T03-S05). */
const USERS_READ: Answer = { status: 200, body: USERS_ANSWER };

/** The page for a signed-in admin, its four reads answered as `reads` say, and the users read. */
async function started(reads: readonly Answer[] = READS): Promise<Started> {
  const clerk = new FakeClerk(true);
  return { ...(await startedWith(clerk, ADMIN_LOGIN, ...reads, USERS_READ)), clerk };
}

function submission(): Event {
  return new Event("submit", { cancelable: true });
}

function sentLines(sent: readonly Sent[]): string[] {
  return sent.map(({ method, url }) => `${method} ${url}`);
}

describe("Admin", () => {
  it("shows only the generic loading shapes while the session is being read", () => {
    expect(LOADING).toEqual(
      expect.objectContaining({ phase: "loading", lead: "", failing: [], others: [], error: null }),
    );
  });

  it("reads the three admin routes and the checks' facts for an admin, after logging in", async () => {
    const { views, fake } = await started();
    expect(views).toHaveLength(1);
    expect(sentLines(fake.sent)).toEqual([
      "POST https://api.example.com/login",
      "GET https://api.example.com/admin/searches",
      "GET https://api.example.com/admin/lines",
      "GET https://api.example.com/admin/settings",
      "GET https://api.example.com/watches",
      "GET https://api.example.com/admin/users",
    ]);
  });

  it("opens with one sentence on its state, and lists the failing searches first", async () => {
    const view = (await started()).views.at(-1);
    expect(view).toEqual(
      expect.objectContaining({
        phase: "ready",
        lead: "1\u00A0search is failing. No cruise line is paused.",
        stopped: null,
        emptySearches: null,
        reminderChoice: "7",
        reminderChoices: REMINDER_CHOICES,
        busy: null,
        said: null,
        canSignIn: false,
        error: null,
      }),
    );
    expect(said(view?.use)).toBe("Use on 2029-03-07, a day in UTC.");
    expect(view?.failing.map(({ key }) => key)).toEqual([FAILING_ID]);
    expect(view?.others.map(({ key }) => key)).toEqual([READ_ID, UNCHECKED_ID]);
    expect(said(view?.failing[0]?.failing)).toBe("Failing since 2029-03-05");
    expect(view?.lines.map(({ name, toggle }) => [name, toggle])).toEqual([
      ["Celebrity Cruises", "Pause Celebrity Cruises"],
      ["Norwegian Cruise Line", "Pause Norwegian Cruise Line"],
    ]);
  });

  it("shows no watch's title, owner, user id or address", async () => {
    const view = (await started()).views.at(-1);
    const shown = JSON.stringify([view?.lines, view?.failing, view?.others, view?.lead]);
    for (const hidden of ["someone@example.com", "3f2b8c1e", "title", "owner"]) {
      expect(shown).not.toContain(hidden);
    }
    expect(JSON.stringify(view?.failing.map(({ line, url }) => [line, url]))).not.toContain(
      "search-",
    );
  });

  it("shows a paused line's searches as paused, and says which line is paused", async () => {
    const paused = {
      searches: [{ ...SEARCHES.searches[1], paused: true }, SEARCHES.searches[2]],
    };
    const view = (
      await started([
        { status: 200, body: paused },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: { reminderDays: null, pausedLines: ["norwegian"] } },
        { status: 200, body: WATCHES_ANSWER },
      ])
    ).views.at(-1);
    expect(view?.others.map((search) => search.paused !== null)).toEqual([true, true]);
    expect(view?.lines.map(({ paused: is, toggle }) => [is, toggle])).toEqual([
      [false, "Pause Celebrity Cruises"],
      [true, "Resume Norwegian Cruise Line"],
    ]);
    expect(view?.lead).toBe("No search is failing. Norwegian Cruise Line is paused.");
    expect(view?.reminderChoice).toBe(NEVER);
  });

  it("says first where checks have stopped, and what was failing then", async () => {
    const view = (
      await started([
        { status: 200, body: { searches: [SEARCHES.searches[1]] } },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: DEFAULT_SETTINGS },
        { status: 200, body: STOPPED_WATCHES_ANSWER },
      ])
    ).views.at(-1);
    expect(said(view?.stopped)).toBe("Checks have stopped. The last was on 2029-03-04.");
    expect(view?.lead).toBe("No search was failing then. No cruise line is paused.");
    expect(said(view?.noFailing)).toBe("No search was failing on 2029-03-04.");
    expect(view?.lines.map(({ state }) => said(state))).toEqual([
      "Not read since 2029-03-04.",
      "Not read since 2029-03-04.",
    ]);
  });

  it("says when no watch holds a search", async () => {
    const view = (
      await started([
        { status: 200, body: { searches: [] } },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: DEFAULT_SETTINGS },
        { status: 200, body: WATCHES_ANSWER },
      ])
    ).views.at(-1);
    expect(view?.emptySearches).toBe(NO_SEARCHES);
    expect(view?.failing).toEqual([]);
  });

  describe("is the one Not found page", () => {
    it.each([
      ["a signed-out visitor", new FakeClerk(false), []],
      ["Clerk unavailable", "unavailable", []],
      ["a failed login", new FakeClerk(true), [{ status: 401 }]],
      ["a login that cannot be read", new FakeClerk(true), [{ status: 200, text: "<html>" }]],
      ["a user who is not an admin", new FakeClerk(true), [{ status: 200, body: userJson(null) }]],
      [
        "a user whose admin is not the JSON true",
        new FakeClerk(true),
        [{ status: 200, body: userJson(null, "true") }],
      ],
    ] as const)(
      "for %s, calling no admin route",
      async (_who: string, clerk: ClerkLike | "unavailable", answers: readonly Answer[]) => {
        const { views, fake } = await startedWith(clerk, ...answers);
        expect(views).toEqual([NOT_FOUND]);
        expect(fake.sent.filter(({ url }) => url.includes("/admin"))).toEqual([]);
      },
    );

    it.each([0, 1, 2])("when read %i answers the one 404", async (which: number) => {
      const reads = [...READS];
      reads[which] = NOT_FOUND_ANSWER;
      expect((await started(reads)).views).toEqual([NOT_FOUND]);
    });

    it.each([
      ["gives no token", false],
      ["refuses a token", true],
    ])("when Clerk %s before the page is shown", async (_name: string, rejecting: boolean) => {
      const clerk = new FakeClerk(true);
      clerk.tokensLeft = 1;
      clerk.endByRejecting = rejecting;
      const { views, fake } = await startedWith(clerk, ADMIN_LOGIN);
      expect(views).toEqual([NOT_FOUND]);
      expect(fake.sent).toHaveLength(1);
    });

    it.each([1, 2])(
      "when read %i answers the one 404 after an earlier one failed otherwise",
      async (which: number) => {
        const reads = [
          { status: 500, body: { error: "internal_error", message: "No." } },
          ...READS.slice(1),
        ];
        reads[which] = NOT_FOUND_ANSWER;
        expect((await started(reads)).views).toEqual([NOT_FOUND]);
      },
    );

    it("when the sign-in ends during the reads, after an earlier one failed otherwise", async () => {
      const clerk = new FakeClerk(true);
      // The login and the first read get a token; the other three reads find the session ended.
      clerk.tokensLeft = 2;
      const { views, fake } = await startedWith(clerk, ADMIN_LOGIN, {
        status: 500,
        body: { error: "internal_error", message: "No." },
      });
      expect(views).toEqual([NOT_FOUND]);
      expect(fake.sent).toHaveLength(2);
    });

    it("when a change answers the one 404, as for an admin whose claim was removed", async () => {
      const { admin, views, fake } = await started();
      fake.answer(NOT_FOUND_ANSWER);
      await admin.togglePause("celebrity");
      expect(views.at(-1)).toEqual(NOT_FOUND);
    });
  });

  it("shows a read's other failure in words, as the page that could not be loaded", async () => {
    const { views } = await started([
      { status: 200, body: SEARCHES },
      { status: 500, body: { error: "internal_error", message: "No." } },
      { status: 200, body: DEFAULT_SETTINGS },
      { status: 200, body: WATCHES_ANSWER },
    ]);
    expect(views).toEqual([{ ...LOADING, phase: "failed", error: WORDS.server }]);
  });

  it("draws the page without the stopped tag when GET /watches fails, from its three reads", async () => {
    const view = (
      await started([
        { status: 200, body: SEARCHES },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: DEFAULT_SETTINGS },
        { status: 500, body: { error: "internal_error", message: "No." } },
      ])
    ).views.at(-1);
    expect(view).toEqual(
      expect.objectContaining({
        phase: "ready",
        stopped: null,
        lead: "1\u00A0search is failing. No cruise line is paused.",
      }),
    );
    expect(view?.failing).toHaveLength(1);
  });

  it("draws the page when GET /watches finds the sign-in ended or no one, with its other reads", async () => {
    const view = (
      await started([
        { status: 200, body: SEARCHES },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: DEFAULT_SETTINGS },
        NOT_FOUND_ANSWER,
      ])
    ).views.at(-1);
    expect(view?.phase).toBe("ready");
    expect(view?.stopped).toBeNull();
  });

  it("keeps a reminder chosen and not yet stored when a pause is stored", async () => {
    const { admin, views, fake } = await started();
    fake.answer({ status: 200, body: { reminderDays: 7, pausedLines: ["celebrity"] } });
    admin.chooseReminder("2");
    await admin.togglePause("celebrity");
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        reminderChoice: "2",
        said: { key: "celebrity", ok: true, words: "Celebrity Cruises is paused." },
      }),
    );
  });

  it("loads the page again when it could not be loaded", async () => {
    const paths: string[] = [];
    const fake = new FakeFetch(ADMIN_LOGIN, { status: 500 }, ...READS.slice(1));
    const admin = new Admin(
      fakeContext(new FakeClerk(true), fake.fetch, "/admin", null, (path) => {
        paths.push(path);
      }),
      ignore,
    );
    await admin.start();
    admin.tryAgain();
    expect(paths).toEqual(["/admin"]);
  });

  it("pauses a line with one PATCH of the whole settings, built from those read", async () => {
    const { admin, views, fake } = await started([
      { status: 200, body: SEARCHES },
      { status: 200, body: LINES_ANSWER },
      { status: 200, body: { reminderDays: 3, pausedLines: ["norwegian"] } },
      { status: 200, body: WATCHES_ANSWER },
    ]);
    fake.answer({
      status: 200,
      body: { reminderDays: 3, pausedLines: ["celebrity", "norwegian"] },
    });
    const sending = admin.togglePause("celebrity");
    expect(views.at(-1)?.busy).toBe("celebrity");
    await sending;
    expect(fake.sent.slice(6)).toEqual([
      expect.objectContaining({
        method: "PATCH",
        url: "https://api.example.com/admin/settings",
        body: { reminderDays: 3, pausedLines: ["celebrity", "norwegian"] },
      }),
    ]);
    const view = views.at(-1);
    expect(view?.lines.map(({ toggle }) => toggle)).toEqual([
      "Resume Celebrity Cruises",
      "Resume Norwegian Cruise Line",
    ]);
    expect(view?.failing).toEqual([]);
    expect(view?.lead).toBe(
      "No search is failing. Celebrity Cruises and Norwegian Cruise Line are paused.",
    );
    expect(view?.said).toEqual({
      key: "celebrity",
      ok: true,
      words: "Celebrity Cruises is paused.",
    });
    expect(view?.busy).toBeNull();
  });

  it("resumes a line from the settings last stored, and shows what the answer stored", async () => {
    const { admin, views, fake } = await started();
    fake.answer(
      { status: 200, body: { reminderDays: 7, pausedLines: ["celebrity"] } },
      // The answer is what was stored, even when it is not what was sent: the last write wins.
      { status: 200, body: { reminderDays: 12, pausedLines: [] } },
    );
    await admin.togglePause("celebrity");
    await admin.togglePause("celebrity");
    expect(fake.sent.slice(6).map(({ body }) => body)).toEqual([
      { reminderDays: 7, pausedLines: ["celebrity"] },
      { reminderDays: 7, pausedLines: [] },
    ]);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        reminderChoice: "12",
        said: { key: "celebrity", ok: true, words: "Celebrity Cruises is being read again." },
      }),
    );
  });

  it("changes the reminder with one PATCH of the whole settings, built from those read", async () => {
    const { admin, views, fake } = await started([
      { status: 200, body: SEARCHES },
      { status: 200, body: LINES_ANSWER },
      { status: 200, body: { reminderDays: 7, pausedLines: ["norwegian"] } },
      { status: 200, body: WATCHES_ANSWER },
    ]);
    fake.answer({ status: 200, body: { reminderDays: null, pausedLines: ["norwegian"] } });
    admin.chooseReminder(NEVER);
    expect(views.at(-1)?.reminderChoice).toBe(NEVER);
    const event = submission();
    await admin.saveReminder(event);
    expect(event.defaultPrevented).toBe(true);
    expect(fake.sent.at(-1)).toEqual(
      expect.objectContaining({
        method: "PATCH",
        body: { reminderDays: null, pausedLines: ["norwegian"] },
      }),
    );
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        reminderChoice: NEVER,
        said: { key: "reminder", ok: true, words: "Saved. The admins are never reminded." },
        error: null,
      }),
    );
  });

  it("builds a reminder change from a pause stored before it, never from the settings first read", async () => {
    const { admin, fake } = await started();
    fake.answer(
      { status: 200, body: { reminderDays: 7, pausedLines: ["norwegian"] } },
      { status: 200, body: { reminderDays: 1, pausedLines: ["norwegian"] } },
    );
    await admin.togglePause("norwegian");
    admin.chooseReminder("1");
    await admin.saveReminder(submission());
    expect(fake.sent.slice(6).map(({ body }) => body)).toEqual([
      { reminderDays: 7, pausedLines: ["norwegian"] },
      { reminderDays: 1, pausedLines: ["norwegian"] },
    ]);
  });

  it("sends nothing for a reminder choice it does not offer", async () => {
    const { admin, views, fake } = await started();
    admin.chooseReminder("31");
    await admin.saveReminder(submission());
    expect(fake.sent).toHaveLength(6);
    expect(views.at(-1)?.said).toEqual({ key: "reminder", ok: false, words: CHOOSE_A_REMINDER });
  });

  it("shows a 400's message in words beside the form, keeping the settings it had", async () => {
    const { admin, views, fake } = await started();
    fake.answer({
      status: 400,
      body: { error: "reminder_days_out_of_range", message: "The API's own words." },
    });
    admin.chooseReminder("2");
    await admin.saveReminder(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        phase: "ready",
        busy: null,
        said: { key: "reminder", ok: false, words: WORDS.reminderDaysOutOfRange },
        error: null,
      }),
    );
  });

  it("offers Sign in when the sign-in ends after the page was shown", async () => {
    const { admin, views, clerk } = await started();
    clerk.tokensLeft = 0;
    await admin.togglePause("norwegian");
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        phase: "ready",
        canSignIn: true,
        busy: null,
        said: { key: "norwegian", ok: false, words: WORDS.signedOut },
        error: WORDS.signedOut,
      }),
    );
    await admin.signIn();
    expect(clerk.signInsTo).toEqual(["https://app.example.com/admin"]);
  });

  it("waits while a change is being sent", async () => {
    const { admin, views, fake } = await started();
    fake.answer({ status: 200, body: { reminderDays: 7, pausedLines: ["celebrity"] } });
    const first = admin.togglePause("celebrity");
    expect(views.at(-1)?.busy).toBe("celebrity");
    await admin.togglePause("norwegian");
    await first;
    expect(fake.sent).toHaveLength(7);
  });
});
