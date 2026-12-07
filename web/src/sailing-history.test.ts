// The sailing's history route's client and reader (E0.8-T03-S02, E0.8-T06-S01).
import { describe, expect, it } from "vitest";

import { type Fetch, WORDS } from "./api.ts";
import { authOf } from "./auth.ts";
import { FakeClerk } from "./fake-clerk.ts";
import { sailingOf } from "./sailing-history.ts";
import {
  API_ORIGIN,
  FakeFetch,
  fakeApi,
  OTHER_SAILING_ID,
  SAILING_ID,
  USER_ID,
} from "./testing.ts";

function signedIn(send: Fetch): ReturnType<typeof fakeApi> {
  return fakeApi(authOf(new FakeClerk(true)), send);
}

const VERSION = {
  number: 1,
  sailing: {
    cruiseLine: "norwegian",
    ship: "Norwegian Joy",
    departure: "2028-01-09",
    itinerary: { code: "JOY9", title: "9-Day Caribbean" },
    days: [
      {
        date: "2028-01-09",
        stops: [{ kind: "port", name: "Miami", arrival: null, departure: "16:00" }],
      },
      { date: "2028-01-10", stops: [{ kind: "at_sea" }] },
      {
        date: "2028-01-11",
        stops: [{ kind: "scenic_cruising", name: "A strait", start: null, end: null }],
      },
    ],
  },
  firstRead: "2027-11-01T10:15:00Z",
  lastRead: "2027-11-02T10:15:00Z",
  changes: [],
};

const HISTORY = {
  id: SAILING_ID,
  line: "norwegian",
  ship: "Norwegian Joy",
  date: "2028-01-09",
  versions: [VERSION],
  listings: [
    {
      cruiseLine: "norwegian",
      url: "https://www.example.com/vacations?x=1",
      listed: false,
      spans: [{ first: "2027-11-01", last: "2027-11-02" }],
    },
  ],
};

/** `HISTORY` with its first version's record's `field` set to `value`. */
function withRecord(field: string, value: unknown): unknown {
  return {
    ...HISTORY,
    versions: [{ ...VERSION, sailing: { ...VERSION.sailing, [field]: value } }],
  };
}

/** `HISTORY` with its first version's `field` set to `value`. */
function withVersion(field: string, value: unknown): unknown {
  return { ...HISTORY, versions: [{ ...VERSION, [field]: value }] };
}

/** `HISTORY` with its third day's one stop `stop`. */
function withStop(stop: unknown): unknown {
  return withRecord("days", [{ date: "2028-01-11", stops: [stop] }]);
}

describe("GET /sailings/{id}", () => {
  it("sends the sailing's id and the caller's user id, and reads the history", async () => {
    const fake = new FakeFetch({ status: 200, body: HISTORY });
    const api = signedIn(fake.fetch);
    expect(await api.sailing(SAILING_ID, USER_ID)).toEqual({ ok: true, value: HISTORY });
    expect(fake.sent).toEqual([
      {
        url: `${API_ORIGIN}/sailings/${SAILING_ID}?user=${USER_ID}`,
        method: "GET",
        authorization: "Bearer made-up-token-1",
        contentType: null,
        body: undefined,
      },
    ]);
  });

  it("encodes the user's id as one query value", async () => {
    const fake = new FakeFetch({ status: 404 });
    const api = signedIn(fake.fetch);
    expect(await api.sailing(SAILING_ID, "a&b=c")).toEqual({
      ok: false,
      error: WORDS.notFound,
      signIn: false,
      notFound: true,
    });
    expect(fake.sent[0]?.url).toBe(`${API_ORIGIN}/sailings/${SAILING_ID}?user=a%26b%3Dc`);
  });

  it("refuses, in words, an answer for another sailing than the one asked for", async () => {
    const fake = new FakeFetch({ status: 200, body: { ...HISTORY, id: OTHER_SAILING_ID } });
    expect(await signedIn(fake.fetch).sailing(SAILING_ID, USER_ID)).toEqual({
      ok: false,
      error: WORDS.unexpected,
      signIn: false,
      notFound: false,
    });
  });
});

describe("sailingOf", () => {
  it("reads the route's whole answer", () => {
    expect(sailingOf(HISTORY)).toEqual(HISTORY);
  });

  it.each([
    ["no answer", undefined],
    ["no id", { ...HISTORY, id: undefined }],
    ["an id that is null", { ...HISTORY, id: null }],
    ["an uppercase id", { ...HISTORY, id: SAILING_ID.toUpperCase() }],
    ["a version 1 id", { ...HISTORY, id: "7c9e6679-7425-10de-944b-e07fc1f90ae7" }],
    ["an id of another variant", { ...HISTORY, id: "7c9e6679-7425-40de-744b-e07fc1f90ae7" }],
    ["a list", [HISTORY]],
    ["no versions", { ...HISTORY, versions: [] }],
    ["versions that are not a list", { ...HISTORY, versions: VERSION }],
    ["no listings", { ...HISTORY, listings: undefined }],
    ["an empty line", { ...HISTORY, line: "" }],
    ["a date that is not YYYY-MM-DD", { ...HISTORY, date: "2028-1-9" }],
    ["a number that is not whole", withVersion("number", 1.5)],
    ["a number of 0", withVersion("number", 0)],
    ["a number as text", withVersion("number", "1")],
    ["a read with a T and no Z", withVersion("firstRead", "2027-11-01T10:15:00")],
    ["a read with an offset", withVersion("lastRead", "2027-11-01T10:15:00+01:00")],
    ["a read that is a number", withVersion("lastRead", 1_830_000_000)],
    ["changes that are not words", withVersion("changes", [1])],
    ["no changes", withVersion("changes", null)],
    ["no record", withVersion("sailing", null)],
    ["a record with no itinerary", withRecord("itinerary", null)],
    ["an itinerary with no title", withRecord("itinerary", { code: "X" })],
    ["a record with no ship", withRecord("ship", "")],
    ["a record's departure as an instant", withRecord("departure", "2028-01-09T00:00:00Z")],
    ["a day with no stops", withRecord("days", [{ date: "2028-01-11", stops: [] }])],
    ["a day with no date", withRecord("days", [{ stops: [{ kind: "at_sea" }] }])],
    ["a stop of another kind", withStop({ kind: "beach" })],
    ["a port with no name", withStop({ kind: "port", arrival: null, departure: null })],
    ["a port with no times", withStop({ kind: "port", name: "Miami" })],
    [
      "a time with seconds",
      withStop({ kind: "port", name: "M", arrival: "08:00:00", departure: null }),
    ],
    ["a time past 23:59", withStop({ kind: "port", name: "M", arrival: "24:00", departure: null })],
    ["a time as a number", withStop({ kind: "port", name: "M", arrival: 8, departure: null })],
    [
      "a scenic cruising's time",
      withStop({ kind: "scenic_cruising", name: "S", start: "6:00", end: null }),
    ],
    ["a listing with no URL", { ...HISTORY, listings: [{ ...HISTORY.listings[0], url: "" }] }],
    [
      "a listing's URL that is not https",
      { ...HISTORY, listings: [{ ...HISTORY.listings[0], url: "javascript:alert(1)" }] },
    ],
    [
      "a listing's URL over plain http",
      { ...HISTORY, listings: [{ ...HISTORY.listings[0], url: "http://www.ncl.com/" }] },
    ],
    ["two versions of one number", { ...HISTORY, versions: [VERSION, VERSION] }],
    ["versions newest first", { ...HISTORY, versions: [{ ...VERSION, number: 2 }, VERSION] }],
    [
      "a listed that is text",
      { ...HISTORY, listings: [{ ...HISTORY.listings[0], listed: "yes" }] },
    ],
    [
      "a span with no last",
      { ...HISTORY, listings: [{ ...HISTORY.listings[0], spans: [{ first: "2027-11-01" }] }] },
    ],
  ])("refuses %s", (_why: string, value: unknown) => {
    expect(sailingOf(value)).toBeUndefined();
  });
});
