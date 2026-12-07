import { describe, expect, it } from "vitest";

import { Admin, type AdminView, CHOOSE_A_REMINDER, LOADING, NOT_FOUND } from "./admin.ts";
import {
  DEFAULT_SETTINGS,
  FAILING_ID,
  LINES_ANSWER,
  READ_ID,
  SEARCHES,
  UNCHECKED_ID,
} from "./admin-fixtures.ts";
import { NEVER, NO_SEARCHES, REMINDER_CHOICES } from "./admin-view.ts";
import { type Answer, FakeFetch, fakeContext, type Sent, userJson } from "./testing.ts";
import { WORDS } from "./api.ts";
import type { ClerkLike } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";

const ADMIN_LOGIN = { status: 200, body: userJson("Europe/Lisbon", true) } as const;
const NOT_FOUND_ANSWER = { status: 404, body: { error: "not_found", message: "None." } } as const;
const READS: readonly Answer[] = [
  { status: 200, body: SEARCHES },
  { status: 200, body: LINES_ANSWER },
  { status: 200, body: DEFAULT_SETTINGS },
];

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

/** The page for a signed-in admin, its three reads answered as `reads` say. */
async function started(reads: readonly Answer[] = READS): Promise<Started> {
  const clerk = new FakeClerk(true);
  return { ...(await startedWith(clerk, ADMIN_LOGIN, ...reads)), clerk };
}

function submission(): Event {
  return new Event("submit", { cancelable: true });
}

function sentLines(sent: readonly Sent[]): string[] {
  return sent.map(({ method, url }) => `${method} ${url}`);
}

describe("Admin", () => {
  it("shows nothing while the session is being read", () => {
    expect(LOADING).toEqual(
      expect.objectContaining({ loading: true, notFound: false, ready: false, error: null }),
    );
  });

  it("reads the three admin routes for an admin, after logging in", async () => {
    const { views, fake } = await started();
    expect(views).toHaveLength(1);
    expect(sentLines(fake.sent)).toEqual([
      "POST https://api.example.com/login",
      "GET https://api.example.com/admin/searches",
      "GET https://api.example.com/admin/lines",
      "GET https://api.example.com/admin/settings",
    ]);
  });

  it("lists the searches failing first, in the API's order, and each line's use", async () => {
    const view = (await started()).views.at(-1);
    expect(view).toEqual(
      expect.objectContaining({
        loading: false,
        notFound: false,
        ready: true,
        day: "2029-03-07",
        emptySearches: null,
        reminder: "Every 7 days",
        reminderChoice: "7",
        reminderChoices: REMINDER_CHOICES,
        busy: false,
        canSignIn: false,
        notice: null,
        error: null,
      }),
    );
    expect(view?.searches.map(({ key }) => key)).toEqual([FAILING_ID, READ_ID, UNCHECKED_ID]);
    expect(view?.searches[0]).toEqual(
      expect.objectContaining({
        failing: "Failing since 2029-03-05.",
        check:
          "Checked for 2029-03-07, read 2029-03-07 10:00am: it could not be read: the site listed no sailings without saying there were none.",
      }),
    );
    expect(view?.searches[2]?.check).toBe("Not checked yet.");
    expect(view?.lines.map(({ name, time, toggle }) => [name, time, toggle])).toEqual([
      [
        "Celebrity Cruises",
        "Time taken: not known, since a check today did not record it.",
        "Pause",
      ],
      ["Norwegian Cruise Line", "Time taken: 12.3 s.", "Pause"],
    ]);
  });

  it("shows no watch's title, owner, user id or address", async () => {
    const view = (await started()).views.at(-1);
    const shown = JSON.stringify([
      view?.lines,
      view?.reminder,
      view?.searches.map(({ line, url, check, lastRead, failing, paused }) => [
        line,
        url,
        check,
        lastRead,
        failing,
        paused,
      ]),
    ]);
    for (const hidden of [
      "someone@example.com",
      "3f2b8c1e",
      FAILING_ID,
      READ_ID,
      "title",
      "owner",
    ]) {
      expect(shown).not.toContain(hidden);
    }
  });

  it("shows a paused line's searches as paused", async () => {
    const paused = {
      searches: [{ ...SEARCHES.searches[1], paused: true }, SEARCHES.searches[2]],
    };
    const view = (
      await started([
        { status: 200, body: paused },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: { reminderDays: null, pausedLines: ["norwegian"] } },
      ])
    ).views.at(-1);
    expect(view?.searches.map((search) => search.paused !== null)).toEqual([true, true]);
    expect(view?.lines.map(({ paused: is, toggle }) => [is, toggle])).toEqual([
      [false, "Pause"],
      [true, "Resume"],
    ]);
    expect(view?.reminder).toBe("Never");
    expect(view?.reminderChoice).toBe(NEVER);
  });

  it("says when no watch holds a search", async () => {
    const view = (
      await started([
        { status: 200, body: { searches: [] } },
        { status: 200, body: LINES_ANSWER },
        { status: 200, body: DEFAULT_SETTINGS },
      ])
    ).views.at(-1);
    expect(view?.emptySearches).toBe(NO_SEARCHES);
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

    it.each([0, 1, 2])("when admin route %i answers the one 404", async (which: number) => {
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
      "when admin route %i answers the one 404 after an earlier one failed otherwise",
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
      // The login and the first read get a token; the other two reads find the session ended.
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

  it("shows an admin route's other failure in words, with nothing read", async () => {
    const { views } = await started([
      { status: 200, body: SEARCHES },
      { status: 500, body: { error: "internal_error", message: "No." } },
      { status: 200, body: DEFAULT_SETTINGS },
    ]);
    expect(views).toEqual([{ ...LOADING, loading: false, error: WORDS.server }]);
  });

  it("pauses a line with one PATCH of the whole settings, built from those read", async () => {
    const { admin, views, fake } = await started([
      { status: 200, body: SEARCHES },
      { status: 200, body: LINES_ANSWER },
      { status: 200, body: { reminderDays: 3, pausedLines: ["norwegian"] } },
    ]);
    fake.answer({
      status: 200,
      body: { reminderDays: 3, pausedLines: ["celebrity", "norwegian"] },
    });
    await admin.togglePause("celebrity");
    expect(fake.sent.slice(4)).toEqual([
      expect.objectContaining({
        method: "PATCH",
        url: "https://api.example.com/admin/settings",
        body: { reminderDays: 3, pausedLines: ["celebrity", "norwegian"] },
      }),
    ]);
    const view = views.at(-1);
    expect(view?.lines.map(({ toggle }) => toggle)).toEqual(["Resume", "Resume"]);
    expect(view?.searches[0]).toEqual(expect.objectContaining({ failing: null }));
    expect(view?.notice).toBe(
      "Stored: admins are reminded of a search that keeps failing every 3 days; paused: Celebrity Cruises, Norwegian Cruise Line.",
    );
    expect(view?.busy).toBe(false);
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
    expect(fake.sent.slice(4).map(({ body }) => body)).toEqual([
      { reminderDays: 7, pausedLines: ["celebrity"] },
      { reminderDays: 7, pausedLines: [] },
    ]);
    expect(views.at(-1)).toEqual(
      expect.objectContaining({ reminder: "Every 12 days", reminderChoice: "12" }),
    );
  });

  it("changes the reminder with one PATCH of the whole settings, built from those read", async () => {
    const { admin, views, fake } = await started([
      { status: 200, body: SEARCHES },
      { status: 200, body: LINES_ANSWER },
      { status: 200, body: { reminderDays: 7, pausedLines: ["norwegian"] } },
    ]);
    fake.answer({ status: 200, body: { reminderDays: null, pausedLines: ["norwegian"] } });
    admin.chooseReminder(NEVER);
    expect(views.at(-1)?.reminderChoice).toBe(NEVER);
    expect(views.at(-1)?.reminder).toBe("Every 7 days");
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
      expect.objectContaining({ reminder: "Never", reminderChoice: NEVER, error: null }),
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
    expect(fake.sent.slice(4).map(({ body }) => body)).toEqual([
      { reminderDays: 7, pausedLines: ["norwegian"] },
      { reminderDays: 1, pausedLines: ["norwegian"] },
    ]);
  });

  it("sends nothing for a reminder choice it does not offer", async () => {
    const { admin, views, fake } = await started();
    admin.chooseReminder("31");
    await admin.saveReminder(submission());
    expect(fake.sent).toHaveLength(4);
    expect(views.at(-1)?.error).toBe(CHOOSE_A_REMINDER);
  });

  it("shows a 400's message in words, keeping the settings it had", async () => {
    const { admin, views, fake } = await started();
    fake.answer({
      status: 400,
      body: { error: "reminder_days_out_of_range", message: "The API's own words." },
    });
    admin.chooseReminder("2");
    await admin.saveReminder(submission());
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        ready: true,
        busy: false,
        reminder: "Every 7 days",
        error: WORDS.reminderDaysOutOfRange,
        notice: null,
      }),
    );
  });

  it("offers Sign in when the sign-in ends after the page was shown", async () => {
    const { admin, views, clerk } = await started();
    clerk.tokensLeft = 0;
    await admin.togglePause("norwegian");
    expect(views.at(-1)).toEqual(
      expect.objectContaining({
        ready: true,
        canSignIn: true,
        busy: false,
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
    expect(views.at(-1)?.busy).toBe(true);
    await admin.togglePause("norwegian");
    await first;
    expect(fake.sent).toHaveLength(5);
  });
});
