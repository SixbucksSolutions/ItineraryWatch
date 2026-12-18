import { describe, expect, it } from "vitest";

import {
  adminLineOf,
  adminLinesOf,
  adminSearchesOf,
  adminSearchOf,
  adminSettingsOf,
  adminUsersOf,
} from "./admin-api.ts";
import {
  CELEBRITY_LINE,
  DEFAULT_SETTINGS,
  FAILING_SEARCH,
  LINES_ANSWER,
  READ_SEARCH,
  SEARCHES,
  UNCHECKED_SEARCH,
} from "./admin-fixtures.ts";
import { authOf } from "./auth.ts";
import { type Fetch, WORDS, wordsFor } from "./api.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { API_ORIGIN, FakeFetch, fakeApi } from "./testing.ts";

function api(send: Fetch): ReturnType<typeof fakeApi> {
  return fakeApi(authOf(new FakeClerk(true)), send);
}

describe("the admin routes", () => {
  it("reads the searches with GET /admin/searches, in the API's order", async () => {
    const fake = new FakeFetch({ status: 200, body: SEARCHES });
    expect(await api(fake.fetch).adminSearches()).toEqual({
      ok: true,
      value: [
        expect.objectContaining({ id: FAILING_SEARCH.id }),
        expect.objectContaining({ id: READ_SEARCH.id }),
        expect.objectContaining({ id: UNCHECKED_SEARCH.id }),
      ],
    });
    expect(fake.sent).toEqual([
      expect.objectContaining({
        url: `${API_ORIGIN}/admin/searches`,
        method: "GET",
        body: undefined,
      }),
    ]);
  });

  it("reads each line's use with GET /admin/lines", async () => {
    const fake = new FakeFetch({ status: 200, body: LINES_ANSWER });
    const answer = await api(fake.fetch).adminLines();
    expect(answer).toEqual({
      ok: true,
      value: {
        day: "2029-03-07",
        lines: [
          {
            cruiseLine: "celebrity",
            paused: false,
            checks: 2,
            requests: 3,
            elapsedMs: null,
            caps: [
              { name: "maxPages", value: 5 },
              { name: "pageSize", value: 24 },
            ],
          },
          {
            cruiseLine: "norwegian",
            paused: false,
            checks: 1,
            requests: 25,
            elapsedMs: 12_300,
            caps: [
              { name: "maxRequests", value: 49 },
              { name: "deadlineSeconds", value: 780 },
            ],
          },
        ],
      },
    });
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/admin/lines`);
  });

  it("reads the settings with GET /admin/settings", async () => {
    const fake = new FakeFetch({ status: 200, body: DEFAULT_SETTINGS });
    expect(await api(fake.fetch).adminSettings()).toEqual({
      ok: true,
      value: { reminderDays: 7, pausedLines: [] },
    });
    expect(fake.sent[0]).toEqual(
      expect.objectContaining({ url: `${API_ORIGIN}/admin/settings`, method: "GET" }),
    );
  });

  it("sends the whole settings with PATCH /admin/settings, and reads what was stored", async () => {
    const stored = { reminderDays: null, pausedLines: ["norwegian"] };
    const fake = new FakeFetch({ status: 200, body: stored });
    expect(
      await api(fake.fetch).changeAdminSettings({ reminderDays: null, pausedLines: ["norwegian"] }),
    ).toEqual({ ok: true, value: stored });
    expect(fake.sent).toEqual([
      expect.objectContaining({
        url: `${API_ORIGIN}/admin/settings`,
        method: "PATCH",
        contentType: "application/json",
        body: { reminderDays: null, pausedLines: ["norwegian"] },
      }),
    ]);
  });

  it("tells the one 404 by notFound", async () => {
    const fake = new FakeFetch({ status: 404, body: { error: "not_found", message: "None." } });
    expect(await api(fake.fetch).adminSearches()).toEqual({
      ok: false,
      error: WORDS.notFound,
      signIn: false,
      notFound: true,
    });
  });
});

describe("the settings' 400s", () => {
  it.each([
    ["invalid_body", WORDS.invalidBody],
    ["missing_field", WORDS.invalidSettings],
    ["unknown_field", WORDS.invalidSettings],
    ["wrong_type", WORDS.invalidSettings],
    ["invalid_settings", WORDS.invalidSettings],
    ["reminder_days_out_of_range", WORDS.reminderDaysOutOfRange],
    ["unsupported_line", WORDS.unsupportedLine],
    ["duplicate_line", WORDS.duplicateLine],
  ])("words %s as a person reads it", (code: string, words: string) => {
    expect(wordsFor(400, code)).toBe(words);
  });

  it("shows a 400's words, never the API's message", async () => {
    const message = "`reminderDays` MUST be from 1 to 30, or null for never.";
    const fake = new FakeFetch({
      status: 400,
      body: { error: "reminder_days_out_of_range", message },
    });
    const answer = await api(fake.fetch).changeAdminSettings({ reminderDays: 7, pausedLines: [] });
    expect(answer).toEqual({
      ok: false,
      error: WORDS.reminderDaysOutOfRange,
      signIn: false,
      notFound: false,
    });
    expect(JSON.stringify(answer)).not.toContain("MUST");
  });
});

describe("adminSettingsOf", () => {
  it.each([
    [{ reminderDays: 1, pausedLines: [] }],
    [{ reminderDays: 30, pausedLines: ["celebrity", "norwegian"] }],
    [{ reminderDays: null, pausedLines: ["norwegian"] }],
  ])("reads %j", (value: unknown) => {
    expect(adminSettingsOf(value)).toEqual(value);
  });

  it.each([
    null,
    [],
    { pausedLines: [] },
    { reminderDays: 7 },
    { reminderDays: 0, pausedLines: [] },
    { reminderDays: 31, pausedLines: [] },
    { reminderDays: 2.5, pausedLines: [] },
    { reminderDays: "7", pausedLines: [] },
    { reminderDays: 7, pausedLines: null },
    { reminderDays: 7, pausedLines: ["princess"] },
    { reminderDays: 7, pausedLines: ["celebrity", "celebrity"] },
  ])("refuses %j", (value: unknown) => {
    expect(adminSettingsOf(value)).toBeUndefined();
  });
});

describe("adminSearchOf", () => {
  it("reads a failing search, keeping no more than the page shows", () => {
    expect(adminSearchOf({ ...FAILING_SEARCH, extra: "ignored" })).toEqual({
      id: FAILING_SEARCH.id,
      cruiseLine: "celebrity",
      url: FAILING_SEARCH.url,
      paused: false,
      failing: true,
      failingSince: "2029-03-05",
      lastReadDay: "2029-03-04",
      latestCheck: FAILING_SEARCH.latestCheck,
    });
  });

  it("reads a search with no check", () => {
    expect(adminSearchOf(UNCHECKED_SEARCH)).toEqual(
      expect.objectContaining({ latestCheck: null, lastReadDay: null, failingSince: null }),
    );
  });

  it.each([
    ["no id", { ...READ_SEARCH, id: undefined }],
    ["an empty id", { ...READ_SEARCH, id: "" }],
    ["a line it does not know", { ...READ_SEARCH, cruiseLine: "princess" }],
    ["a URL that is not https", { ...READ_SEARCH, url: "javascript:alert(1)" }],
    ["paused not a boolean", { ...READ_SEARCH, paused: "no" }],
    ["failing not a boolean", { ...READ_SEARCH, failing: null }],
    ["a failing day that is not a day", { ...READ_SEARCH, failingSince: "2029-03-05T00:00:00Z" }],
    ["a last read day that is not a day", { ...READ_SEARCH, lastReadDay: 20_290_307 }],
    ["a check that is not one", { ...READ_SEARCH, latestCheck: { outcome: "read" } }],
  ])("refuses a search with %s", (_why: string, value: unknown) => {
    expect(adminSearchOf(value)).toBeUndefined();
  });

  it("refuses the whole list when one search is not one", () => {
    expect(adminSearchesOf({ searches: [READ_SEARCH, { id: "x" }] })).toBeUndefined();
    expect(adminSearchesOf({ searches: null })).toBeUndefined();
    expect(adminSearchesOf({ searches: [] })).toEqual([]);
  });
});

describe("adminLineOf", () => {
  it.each([
    ["a line it does not know", { ...CELEBRITY_LINE, cruiseLine: "princess" }],
    ["paused not a boolean", { ...CELEBRITY_LINE, paused: 0 }],
    ["a negative count of checks", { ...CELEBRITY_LINE, checks: -1 }],
    ["requests that are not whole", { ...CELEBRITY_LINE, requests: 1.5 }],
    ["a time that is text", { ...CELEBRITY_LINE, elapsedMs: "850" }],
    ["no time at all", { ...CELEBRITY_LINE, elapsedMs: undefined }],
    ["caps that are not an object", { ...CELEBRITY_LINE, caps: [5, 24] }],
    ["a cap that is not whole", { ...CELEBRITY_LINE, caps: { maxPages: "5" } }],
  ])("refuses a line with %s", (_why: string, value: unknown) => {
    expect(adminLineOf(value)).toBeUndefined();
  });

  it("refuses an answer with no day, or a line that is not one", () => {
    expect(adminLinesOf({ lines: [] })).toBeUndefined();
    expect(adminLinesOf({ day: "2029-03-07", lines: [{}] })).toBeUndefined();
    expect(adminLinesOf({ day: "2029-03-07", lines: [] })).toEqual({
      day: "2029-03-07",
      lines: [],
    });
  });
});

describe("adminUsersOf", () => {
  const HAROLD = { id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f", email: "harold@example.com" };

  it("reads the people to act as, keeping only their ids and addresses", () => {
    expect(adminUsersOf({ users: [{ ...HAROLD, admin: false }] })).toStrictEqual([HAROLD]);
    expect(adminUsersOf({ users: [] })).toStrictEqual([]);
  });

  it.each([
    ["no list", {}],
    ["an id that is not a UUIDv4", { users: [{ ...HAROLD, id: "harold" }] }],
    ["an empty address", { users: [{ ...HAROLD, email: "" }] }],
    ["an address that is not text", { users: [{ ...HAROLD, email: 1 }] }],
  ])("refuses an answer with %s, whole", (_name: string, value: unknown) => {
    expect(adminUsersOf(value)).toBeUndefined();
  });
});
