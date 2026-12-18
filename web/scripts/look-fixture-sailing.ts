// The sailing page's own fake data for the look check (E0.12-T03-S03, D257). RFC 2119 keywords;
// the capitals are load-bearing.
//
// The walk's world holds one sailing, whose changes are weeks old (`measure-world.ts`, which MUST
// NOT change). **This fixture adds four, each answered by `GET /sailings/{id}?user=` alone**, with
// made-up ids and the shapes of `crates/README.md`'s `api-lambda` section:
//
// - **`FRESH_SAILING_ID`**: three versions, the newest read yesterday (a change in the last 7
//   days, so yellow) and the one before two weeks ago (an earlier change, plain), with a scenic
//   cruising, a day of two stops, a port with no times, and every kind of time change.
// - **`GONE_SAILING_ID`**: one version, last listed the day before yesterday, so no longer listed
//   since yesterday (yellow), with an itinerary that has no code.
// - **`GONE_CHANGED_SAILING_ID`**: two versions, changed yesterday and last listed yesterday, so
//   that "No longer listed" comes before "What changed" (D265).
// - **`ONCE_SAILING_ID`**: two versions, listed, its one change three weeks old (plain), so that
//   its earlier itinerary is the one fold "The itinerary before that change".
//
// **Its reads are dated from the day it answers**, so that what is news stays news on any day the
// check runs: "yesterday" is the UTC day before the request.
import type { FakeAnswer, FakeRequest, Fixture } from "./measure-fakes.ts";
import { json } from "./measure-fakes.ts";
import { SEARCH_URLS, USER_ID } from "./measure-world.ts";

/** The sailing with a change in the last 7 days and one older, a made-up UUIDv4. */
export const FRESH_SAILING_ID = "6f1d2c3b-4a5e-4f60-8172-93a4b5c6d7e8";

/** The sailing no longer listed, a made-up UUIDv4. */
export const GONE_SAILING_ID = "7a2e3d4c-5b6f-4071-9283-a4b5c6d7e8f9";

/** The sailing with one change, weeks old, a made-up UUIDv4. */
export const ONCE_SAILING_ID = "8b3f4e5d-6c70-4182-a394-b5c6d7e8f9a0";

/** The sailing no longer listed and changed yesterday, a made-up UUIDv4. */
export const GONE_CHANGED_SAILING_ID = "9c4a5f6e-7d81-4293-b4a5-c6d7e8f9a0b1";

/** The `YYYY-MM-DD` UTC day `days` after `today`, or before it when `days` is negative. */
function dayFrom(today: string, days: number): string {
  return new Date(Date.parse(`${today}T00:00:00Z`) + days * 86_400_000).toISOString().slice(0, 10);
}

type Stop = Readonly<Record<string, unknown>>;

const port = (name: string, arrival: string | null, departure: string | null): Stop => ({
  kind: "port",
  name,
  arrival,
  departure,
});
const SEA: Stop = { kind: "at_sea" };

/** The fresh sailing's days, its newest version's; `swap` puts other stops on some of them. */
function freshDays(swap: Readonly<Record<number, readonly Stop[]>>): Record<string, unknown>[] {
  const days: (readonly Stop[])[] = [
    [port("Fort Lauderdale, Florida", null, "16:30")],
    [SEA],
    [port("George Town, Grand Cayman", "08:00", "16:00")],
    [SEA],
    [port("Cartagena, Colombia", "07:00", "15:00")],
    [
      { kind: "scenic_cruising", name: "Gatun Lake, Panama", start: "06:30", end: "11:00" },
      port("Colón, Panama", "14:00", "20:00"),
    ],
    [port("Puerto Limón, Costa Rica", "08:00", "18:00")],
    [SEA],
    [port("Roatán, Honduras", null, null)],
    [port("Costa Maya, Mexico", "08:00", "17:00")],
    [SEA],
    [port("Fort Lauderdale, Florida", "07:00", null)],
  ];
  return days.map((stops, index) => ({
    date: dayFrom("2027-05-14", index),
    stops: swap[index] ?? stops,
  }));
}

/** A record of the fresh sailing. */
function freshRecord(swap: Readonly<Record<number, readonly Stop[]>>): Record<string, unknown> {
  return {
    cruiseLine: "celebrity",
    ship: "Celebrity Aurora",
    departure: "2027-05-14",
    itinerary: { code: "AU11C514", title: "11 Night Panama Canal and Caribbean" },
    days: freshDays(swap),
  };
}

/** A version: its number, record, reads from day `from` to day `to`, and the API's words. */
function version(
  number: number,
  sailing: Readonly<Record<string, unknown>>,
  from: string,
  to: string,
): Record<string, unknown> {
  return {
    number,
    sailing,
    firstRead: `${from}T11:04:12Z`,
    lastRead: `${to}T11:04:12Z`,
    changes: number === 1 ? [] : ["The itinerary changed."],
  };
}

/** The fresh sailing's history on `today`. */
function fresh(today: string): Record<string, unknown> {
  const before = dayFrom(today, -14);
  const yesterday = dayFrom(today, -1);
  return {
    id: FRESH_SAILING_ID,
    line: "celebrity",
    ship: "Celebrity Aurora",
    date: "2027-05-14",
    versions: [
      version(
        1,
        freshRecord({
          2: [port("Cozumel, Mexico", "08:00", "17:00")],
          4: [port("Cartagena, Colombia", "08:00", "15:00")],
          6: [port("Puerto Limón, Costa Rica", "08:00", "17:00")],
          8: [port("Roatán, Honduras", "08:00", "17:00")],
        }),
        dayFrom(today, -30),
        dayFrom(before, -1),
      ),
      version(
        2,
        freshRecord({
          2: [port("Cozumel, Mexico", "08:00", "17:00")],
          6: [port("Puerto Limón, Costa Rica", "08:00", "17:00")],
        }),
        before,
        dayFrom(yesterday, -1),
      ),
      version(3, freshRecord({}), yesterday, today),
    ],
    listings: [
      {
        cruiseLine: "celebrity",
        url: SEARCH_URLS.celebrity,
        listed: true,
        spans: [
          { first: dayFrom(today, -30), last: dayFrom(today, -22) },
          { first: dayFrom(today, -19), last: today },
        ],
      },
    ],
  };
}

/** The gone and once-changed sailings' record; `changed` gives its fifth day another port. */
function goneRecord(ship: string, changed: boolean): Record<string, unknown> {
  const ports = [
    port("San Juan, Puerto Rico", null, "20:00"),
    port("Philipsburg, St. Maarten", "08:00", "17:00"),
    port("Basseterre, St. Kitts and Nevis", "08:00", "18:00"),
    SEA,
    port(changed ? "Bridgetown, Barbados" : "Castries, St. Lucia", "08:00", "18:00"),
    port("St. John's, Antigua", "08:00", "17:00"),
    SEA,
    port("San Juan, Puerto Rico", "06:00", null),
  ];
  return {
    cruiseLine: "norwegian",
    ship,
    departure: "2027-06-22",
    itinerary: { code: "", title: "7 Night Southern Caribbean" },
    days: ports.map((stop, index) => ({ date: dayFrom("2027-06-22", index), stops: [stop] })),
  };
}

/** The gone sailing's history on `today`: last listed the day before yesterday. */
function gone(today: string): Record<string, unknown> {
  const last = dayFrom(today, -2);
  return {
    id: GONE_SAILING_ID,
    line: "norwegian",
    ship: "Norwegian Halcyon",
    date: "2027-06-22",
    versions: [version(1, goneRecord("Norwegian Halcyon", true), dayFrom(today, -40), last)],
    listings: [
      {
        cruiseLine: "norwegian",
        url: SEARCH_URLS.norwegian,
        listed: false,
        spans: [{ first: dayFrom(today, -40), last }],
      },
    ],
  };
}

/** The once-changed sailing's history on `today`: changed three weeks ago, listed today. */
function once(today: string): Record<string, unknown> {
  return {
    id: ONCE_SAILING_ID,
    line: "norwegian",
    ship: "Norwegian Lark",
    date: "2027-06-22",
    versions: [
      version(1, goneRecord("Norwegian Lark", false), dayFrom(today, -40), dayFrom(today, -22)),
      version(2, goneRecord("Norwegian Lark", true), dayFrom(today, -21), today),
    ],
    listings: [
      {
        cruiseLine: "norwegian",
        url: SEARCH_URLS.norwegian,
        listed: true,
        spans: [{ first: dayFrom(today, -40), last: today }],
      },
    ],
  };
}

/** The sailing changed yesterday and no longer listed since today, on `today`. */
function goneChanged(today: string): Record<string, unknown> {
  const yesterday = dayFrom(today, -1);
  return {
    id: GONE_CHANGED_SAILING_ID,
    line: "norwegian",
    ship: "Norwegian Wren",
    date: "2027-06-22",
    versions: [
      version(1, goneRecord("Norwegian Wren", false), dayFrom(today, -40), dayFrom(today, -2)),
      version(2, goneRecord("Norwegian Wren", true), yesterday, yesterday),
    ],
    listings: [
      {
        cruiseLine: "norwegian",
        url: SEARCH_URLS.norwegian,
        listed: false,
        spans: [{ first: dayFrom(today, -40), last: yesterday }],
      },
    ],
  };
}

/** Each sailing's history on a day, by its path. */
const HISTORIES: Readonly<Record<string, (today: string) => Record<string, unknown>>> = {
  [`/sailings/${FRESH_SAILING_ID}`]: fresh,
  [`/sailings/${GONE_SAILING_ID}`]: gone,
  [`/sailings/${ONCE_SAILING_ID}`]: once,
  [`/sailings/${GONE_CHANGED_SAILING_ID}`]: goneChanged,
};

/** The UTC day of now. */
function utcToday(): string {
  return new Date().toISOString().slice(0, 10);
}

/** The four sailings' histories, for the fake user alone (D125); anything else is the world's. */
export const fixture: Fixture = (
  request: Readonly<FakeRequest>,
  headers: Readonly<Record<string, string>>,
): FakeAnswer | undefined => {
  if (request.method !== "GET" || request.query["user"] !== USER_ID) {
    return undefined;
  }
  const history = HISTORIES[request.pathname];
  return history === undefined ? undefined : json(200, history(utcToday()), headers);
};
