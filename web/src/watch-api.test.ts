import { describe, expect, it } from "vitest";

import { type Fetch, WORDS, wordsFor } from "./api.ts";
import { authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { API_ORIGIN, FakeFetch, fakeApi, SAILING_ID } from "./testing.ts";
import {
  checkOf,
  lineName,
  listedSailingOf,
  type Watch,
  watchOf,
  watchSailingsOf,
} from "./watch-api.ts";

const FACTS = { lastCheckDay: "2028-12-01", checksStopped: false };
const WATCH_ID = "5e4d3c2b-1a0f-4e9d-8c7b-6a5f4e3d2c1b";
const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const NORWEGIAN = "https://www.ncl.com/vacations?made-up=2";

function api(send: Fetch): ReturnType<typeof fakeApi> {
  return fakeApi(authOf(new FakeClerk(true)), send);
}

const WATCH: Watch = {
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
  ship: "Celebrity Made Up",
  date: "2029-03-14",
  listed: true,
  firstListed: "2028-11-02",
  lastListed: "2028-12-01",
  latestVersion: 2,
  changeDays: ["2028-12-01", "2028-11-29"],
  changes: [
    { day: "2028-12-01", kind: "changed", words: ["Nassau is now Bimini."] },
    { day: "2028-11-29", kind: "new", words: ["12 Night Made Up Voyage"] },
  ],
  lastChangeDay: "2028-12-01",
};

/** `SAILING` without `changes`, as the API answered before E0.12-T04-S01. */
const { changes: _changes, ...SAILING_BEFORE } = SAILING;

describe("the watch routes", () => {
  it("reads a watch with GET /watches/{id}, its id one path segment", async () => {
    const fake = new FakeFetch({ status: 200, body: WATCH }, { status: 404, body: {} });
    expect(await api(fake.fetch).watch(WATCH_ID)).toEqual({ ok: true, value: WATCH });
    await api(fake.fetch).watch("a/b?c");
    expect(fake.sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
      `GET ${API_ORIGIN}/watches/${WATCH_ID}`,
      `GET ${API_ORIGIN}/watches/a%2Fb%3Fc`,
    ]);
  });

  it("makes a watch with POST /watches and its title and searches only", async () => {
    const fake = new FakeFetch({ status: 201, body: WATCH });
    const input = { title: WATCH.title, searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }] };
    expect(
      await api(fake.fetch).createWatch({
        title: WATCH.title,
        searches: [{ cruiseLine: "norwegian", url: NORWEGIAN }],
      }),
    ).toEqual({ ok: true, value: WATCH });
    expect(fake.sent).toEqual([
      expect.objectContaining({
        method: "POST",
        url: `${API_ORIGIN}/watches`,
        contentType: "application/json",
        body: input,
      }),
    ]);
  });

  it("changes a watch with PATCH /watches/{id}, its title and whole list", async () => {
    const fake = new FakeFetch({ status: 200, body: WATCH });
    const input = { title: "Renamed", searches: WATCH.searches } as const;
    expect((await api(fake.fetch).changeWatch(WATCH_ID, input)).ok).toBe(true);
    expect(fake.sent[0]).toEqual(
      expect.objectContaining({
        method: "PATCH",
        url: `${API_ORIGIN}/watches/${WATCH_ID}`,
        body: input,
      }),
    );
  });

  it("removes a watch with DELETE /watches/{id}, whose 204 has no body", async () => {
    const fake = new FakeFetch({ status: 204 });
    expect(await api(fake.fetch).removeWatch(WATCH_ID)).toEqual({ ok: true, value: true });
    expect(fake.sent[0]).toEqual(
      expect.objectContaining({ method: "DELETE", url: `${API_ORIGIN}/watches/${WATCH_ID}` }),
    );
  });

  it("reads the watch's sailings with GET /sailings?watch={id}, dropping what is not shown", async () => {
    const fake = new FakeFetch({
      status: 200,
      body: {
        searches: [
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
        checksStopped: true,
      },
    });
    const { latestVersion: _dropped, ...shown } = SAILING;
    expect(await api(fake.fetch).watchSailings(WATCH_ID)).toEqual({
      ok: true,
      value: {
        searches: [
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
            sailings: [shown],
          },
        ],
        lastCheckDay: "2028-12-01",
        checksStopped: true,
      },
    });
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/sailings?watch=${WATCH_ID}`);
  });

  it("shows an answer of another shape as words", async () => {
    const fake = new FakeFetch({ status: 200, body: { searches: [{ cruiseLine: "celebrity" }] } });
    expect(await api(fake.fetch).watchSailings(WATCH_ID)).toEqual({
      ok: false,
      error: WORDS.unexpected,
      signIn: false,
      notFound: false,
    });
  });
});

describe("a watch's refusals, in words", () => {
  it.each([
    ["invalid_body", WORDS.invalidBody],
    ["invalid_title", WORDS.invalidTitle],
    ["no_searches", WORDS.noSearches],
    ["two_searches_for_one_line", WORDS.twoSearchesForOneLine],
    ["unsupported_cruise_line", WORDS.unsupportedCruiseLine],
    ["invalid_search", WORDS.invalidSearch],
  ])("shows a 400 %s as its own sentence, never the API's message", async (code, words) => {
    const message = "A message from the API that MUST NOT be shown.";
    const fake = new FakeFetch({ status: 400, body: { error: code, message } });
    const result = await api(fake.fetch).createWatch({ title: "T", searches: [] });
    expect(result).toEqual({ ok: false, error: words, signIn: false, notFound: false });
    expect(JSON.stringify(result)).not.toContain(message);
  });

  it("shows a 409 no_user in its existing words", () => {
    expect(wordsFor(409, "no_user")).toBe(WORDS.noUser);
  });

  it.each(["toString", "constructor", "__proto__"])(
    "never takes %j, a name every object has, for a code",
    (code) => {
      expect(wordsFor(400, code)).toBe(WORDS.refused);
    },
  );

  it("gives the 400s' words only to a 400", () => {
    expect(wordsFor(409, "invalid_title")).toBe(WORDS.refused);
  });
});

describe("the readers", () => {
  it.each([
    null,
    { ...WATCH, id: "" },
    { ...WATCH, title: 3 },
    { ...WATCH, searches: null },
    { ...WATCH, searches: [{ cruiseLine: "carnival", url: CELEBRITY }] },
    { ...WATCH, searches: [{ cruiseLine: "celebrity" }] },
    { ...WATCH, searches: [{ cruiseLine: "celebrity", url: "javascript:alert(1)" }] },
    { ...WATCH, searches: [{ cruiseLine: "celebrity", url: "http://www.celebritycruises.com/" }] },
  ])("refuses the watch %j", (value: unknown) => {
    expect(watchOf(value)).toBeUndefined();
  });

  it("reads a check that failed, and one not made yet", () => {
    const failed = {
      day: "2028-12-01",
      readAt: "2028-12-01T10:00:05Z",
      outcome: "failed",
      reason: "refused",
    };
    expect(checkOf(failed)).toEqual(failed);
    expect(checkOf(null)).toBeNull();
  });

  it.each([
    undefined,
    { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "read", sailings: -1 },
    { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "read", sailings: 1.5 },
    { day: "2028-12-01", readAt: "2028-12-01 10:00", outcome: "read", sailings: 1 },
    { day: "2028-12-01", readAt: "2028-12-01Tnope", outcome: "read", sailings: 1 },
    { day: "1 Dec", readAt: "2028-12-01T10:00:05Z", outcome: "read", sailings: 1 },
    { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "failed" },
    { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "other", sailings: 1 },
  ])("refuses the check %j", (value: unknown) => {
    expect(checkOf(value)).toBeUndefined();
  });

  // A sailing with no id is read, to be shown with no link (D143 6).
  it("reads a sailing whose id is null", () => {
    expect(listedSailingOf({ ...SAILING, id: null })).toEqual(
      expect.objectContaining({ id: null, ship: "Celebrity Made Up" }),
    );
  });

  it("reads a sailing never listed with no days", () => {
    expect(listedSailingOf({ ...SAILING, firstListed: null, lastListed: null })).toEqual(
      expect.objectContaining({ firstListed: null, lastListed: null }),
    );
  });

  it.each([
    { ...SAILING, id: undefined },
    { ...SAILING, id: "" },
    { ...SAILING, id: SAILING_ID.toUpperCase() },
    { ...SAILING, id: "7c9e6679-7425-10de-944b-e07fc1f90ae7" },
    { ...SAILING, id: "7c9e6679-7425-40de-c44b-e07fc1f90ae7" },
    { ...SAILING, id: `${SAILING_ID}/x` },
    { ...SAILING, id: 1 },
    { ...SAILING, line: "carnival" },
    { ...SAILING, ship: "" },
    { ...SAILING, date: "2029-3-14" },
    { ...SAILING, listed: "yes" },
    { ...SAILING, firstListed: "soon" },
    { ...SAILING, lastListed: undefined },
    // The days of change (E0.12-T02-S03, D247): each a day, each once, newest first.
    { ...SAILING, changeDays: undefined },
    { ...SAILING, changeDays: null },
    { ...SAILING, changeDays: "2028-12-01" },
    { ...SAILING, changeDays: [20_281_201] },
    { ...SAILING, changeDays: ["2028-12-1"] },
    { ...SAILING, changeDays: [null] },
    { ...SAILING, changeDays: ["2028-11-29", "2028-12-01"] },
    { ...SAILING, changeDays: ["2028-12-01", "2028-12-01"] },
    { ...SAILING, changeDays: ["2028-12-03", "2028-12-01", "2028-12-02"] },
    { ...SAILING, lastChangeDay: undefined },
    { ...SAILING, lastChangeDay: "soon" },
    { ...SAILING, lastChangeDay: 1 },
    // Its changes (E0.12-T04-S01, D269): a list of {day, kind, words}.
    SAILING_BEFORE,
    { ...SAILING, changes: undefined },
    { ...SAILING, changes: null },
    { ...SAILING, changes: {} },
    { ...SAILING, changes: "changed" },
    { ...SAILING, changes: [null, SAILING.changes[1]] },
    { ...SAILING, changes: [[], SAILING.changes[1]] },
    { ...SAILING, changes: [{ day: "2028-12-01", kind: "changed" }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ day: "2028-12-01", words: [] }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ kind: "changed", words: [] }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], day: "2028-12-1" }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], day: null }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], day: 1 }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], kind: "gone" }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], kind: "Changed" }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], kind: null }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], words: null }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], words: "Words" }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], words: [1] }, SAILING.changes[1]] },
    { ...SAILING, changes: [{ ...SAILING.changes[0], words: [null] }, SAILING.changes[1]] },
  ])("refuses the sailing %j", (value: unknown) => {
    expect(listedSailingOf(value)).toBeUndefined();
  });

  it("reads a change with a key it does not know, and ignores that key", () => {
    const changes = [{ ...SAILING.changes[0], extra: true }, SAILING.changes[1]];
    expect(listedSailingOf({ ...SAILING, changes })?.changes).toStrictEqual(SAILING.changes);
  });

  // D269: the days of a sailing's changes are not checked against its `changeDays`: one short,
  // one more, out of order, and days of change with none.
  const unmatched = [
    { ...SAILING, changes: [SAILING.changes[0]] },
    { ...SAILING, changes: [] },
    { ...SAILING, changes: [...SAILING.changes, SAILING.changes[1]] },
    { ...SAILING, changes: [SAILING.changes[1], SAILING.changes[0]] },
    { ...SAILING, changeDays: [], lastChangeDay: null },
  ] as const;
  it.each([...unmatched.keys()])(
    "reads sailing %i of those whose changes' days are not its days of change",
    (index: number) => {
      const value = unmatched[index];
      const read = listedSailingOf(value);
      expect(read?.changes).toStrictEqual(value?.changes);
      expect(read?.changeDays).toStrictEqual(value?.changeDays);
    },
  );

  it("reads a sailing's days of change, newest first, and none", () => {
    expect(listedSailingOf(SAILING)).toEqual(
      expect.objectContaining({
        changeDays: ["2028-12-01", "2028-11-29"],
        lastChangeDay: "2028-12-01",
      }),
    );
    const none = { changeDays: [], changes: [] };
    expect(listedSailingOf({ ...SAILING, ...none, lastChangeDay: null })).toEqual(
      expect.objectContaining({ changeDays: [], changes: [], lastChangeDay: null }),
    );
    // A change older than the last 7 days has a last day and no day among them.
    expect(listedSailingOf({ ...SAILING, ...none, lastChangeDay: "2028-10-01" })).toEqual(
      expect.objectContaining({ changeDays: [], lastChangeDay: "2028-10-01" }),
    );
  });

  it("reads a sailing's changes, each of the three kinds, with words or none", () => {
    const changes = [
      { day: "2028-12-01", kind: "removed", words: [] },
      { day: "2028-11-30", kind: "changed", words: ["One.", "Two."] },
      { day: "2028-11-29", kind: "new", words: [] },
    ] as const;
    const changeDays = changes.map(({ day }) => day);
    expect(listedSailingOf({ ...SAILING, changeDays, changes })?.changes).toStrictEqual(changes);
  });

  // The rollout (E0.12-T04-S01, D266, D269). The reader before it read an answer whose sailings
  // carry `changes` as it read one without them, which a test committed on its own held; this one
  // holds that the reader now reads that same answer, its changes kept.
  it("reads an answer whose sailings carry changes, and keeps them", () => {
    const search = {
      cruiseLine: "celebrity",
      url: CELEBRITY,
      latestCheck: null,
      lastReadDay: null,
      sailings: [SAILING],
    };
    const read = watchSailingsOf({ searches: [search], ...FACTS });
    expect(read).toBeDefined();
    expect(read?.searches[0]?.sailings[0]?.changes).toStrictEqual(SAILING.changes);
  });

  it("refuses an answer whose sailing lacks its changes, as the API answered before", () => {
    const search = {
      cruiseLine: "celebrity",
      url: CELEBRITY,
      latestCheck: null,
      lastReadDay: null,
      sailings: [SAILING_BEFORE],
    };
    expect(watchSailingsOf({ searches: [search], ...FACTS })).toBeUndefined();
  });

  it("refuses a list of searches that is not one", () => {
    expect(watchSailingsOf({ searches: {}, ...FACTS })).toBeUndefined();
    expect(watchSailingsOf({ searches: [], ...FACTS })).toEqual({ searches: [], ...FACTS });
  });

  it("reads no check yet, a null day that is not stopped", () => {
    const none = { lastCheckDay: null, checksStopped: false };
    expect(watchSailingsOf({ searches: [], ...none })).toEqual({ searches: [], ...none });
  });

  it.each([
    { searches: [] },
    { searches: [], lastCheckDay: "2028-12-01" },
    { searches: [], checksStopped: false },
    { searches: [], lastCheckDay: undefined, checksStopped: false },
    { searches: [], lastCheckDay: "2028-12-1", checksStopped: false },
    { searches: [], lastCheckDay: 1, checksStopped: false },
    { searches: [], lastCheckDay: "2028-12-01", checksStopped: "true" },
    { searches: [], lastCheckDay: "2028-12-01", checksStopped: null },
    { searches: [], lastCheckDay: "2028-12-01", checksStopped: 1 },
  ])("refuses the answer %j, whose facts are missing or of another shape", (value: unknown) => {
    expect(watchSailingsOf(value)).toBeUndefined();
  });

  it("refuses a search without its last read day, or with one of another shape", () => {
    const search = {
      cruiseLine: "celebrity",
      url: CELEBRITY,
      latestCheck: null,
      lastReadDay: null,
      sailings: [],
    };
    expect(watchSailingsOf({ searches: [search], ...FACTS })).toEqual({
      searches: [search],
      ...FACTS,
    });
    for (const lastReadDay of [undefined, "2028-12-1", 1, false]) {
      expect(watchSailingsOf({ searches: [{ ...search, lastReadDay }], ...FACTS })).toBeUndefined();
    }
  });

  it("names each line as a person reads it", () => {
    expect(lineName("celebrity")).toBe("Celebrity Cruises");
    expect(lineName("norwegian")).toBe("Norwegian Cruise Line");
  });
});
