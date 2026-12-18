// The made-up data the fakes answer with (E0.12-T02-S01, D246). RFC 2119 keywords; the capitals are
// load-bearing: **every value here MUST be made up**, with `example.com` addresses and made-up ids,
// and none MAY be a real id, token or address. The sizes are those of a small account: a few
// watches, a dozen sailings a search, a sailing of a few versions; they are the baseline's
// fixture, so a change to them changes every number, and T04 MUST measure with the same ones.

/** The fake user's id, a UUIDv4. */
export const USER_ID = "5b0a7e14-2c3d-4f8e-9a61-0d1e2f3a4b5c";

/** The fake user's address. */
export const USER_EMAIL = "admin@example.com";

/** The watch every walk opens, a UUIDv4. */
export const WATCH_ID = "a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d";

/** The fake watches: their ids and titles, the first the walk's. */
export const WATCHES = [
  { id: WATCH_ID, title: "Spring in the Mediterranean" },
  { id: "b2c3d4e5-f6a7-4b8c-9d0e-1f2a3b4c5d6e", title: "Alaska in July" },
  { id: "c3d4e5f6-a7b8-4c9d-8e1f-2a3b4c5d6e7f", title: "Caribbean at Christmas" },
] as const;

/** The sailing every walk opens, a UUIDv4. */
export const SAILING_ID = "d4e5f6a7-b8c9-4d0e-9f2a-3b4c5d6e7f80";

/** The search URLs of the walk's watch, one a line, on each line's own site. */
export const SEARCH_URLS = {
  celebrity:
    "https://www.celebritycruises.com/cruises?destination=MED&departureDate=2027-04&ship=ALL&duration=7-9",
  norwegian:
    "https://www.ncl.com/cruise-search?destination=MED&departure=2027-04&duration=7-10&ports=ALL",
} as const;

const SHIPS = {
  celebrity: ["Celebrity Beyond", "Celebrity Apex", "Celebrity Edge", "Celebrity Ascent"],
  norwegian: ["Norwegian Prima", "Norwegian Viva", "Norwegian Epic", "Norwegian Getaway"],
} as const;

type Line = keyof typeof SHIPS;

/** A made-up UUIDv4 from `n`, so that the sailings' ids are the same on every run. */
export function sailingId(line: Line, n: number): string {
  const tail = (line === "celebrity" ? 0x100 : 0x200) + n;
  return `e5f6a7b8-c9d0-4e1f-8a3b-${tail.toString(16).padStart(12, "0")}`;
}

/**
 * What changed from each version of a sailing to the next, in the API's words (`summary`'s), as the
 * walk's sailing's history and every changed sailing's `changes` give them.
 */
const CHANGE_WORDS = [
  "Day 3: Marseille replaces Genoa.",
  "Day 5: Rome (Civitavecchia) departure changed from 18:00 to 19:30.",
] as const;

/** A sailing's changes on `days`, newest first: each `changed`, or `removed` once it is not listed. */
function changesOn(days: readonly string[], listed: boolean): Record<string, unknown>[] {
  return days.map((day) =>
    listed
      ? { day, kind: "changed", words: [...CHANGE_WORDS] }
      : { day, kind: "removed", words: [] },
  );
}

/**
 * A sailing's `changeDays`, `changes` and `lastChangeDay` (`crates/README.md`, `api-lambda`,
 * E0.12-T02-S03, E0.12-T04-S01, D247, D251, D269): the UTC days of its changes in the last 7 UTC
 * days counting today, newest first and each once; one change for each of those days, its kind and
 * its words; and the newest of them, else the day of an older change, else `null`. **Every sailing
 * was first listed before the window**, so none is new in it; one listed is changed, and one no
 * longer listed (last listed 2026-12-12) was removed on a day after it. The walk's "today" is
 * 2026-12-17, the day the other made-up dates are about.
 */
function changesOf(n: number, listed: boolean): Record<string, unknown> {
  const of = (days: readonly string[], lastChangeDay: string | null) => ({
    changeDays: days,
    changes: changesOn(days, listed),
    lastChangeDay,
  });
  switch (n % 4) {
    case 0:
      return of(["2026-12-17", "2026-12-14"], "2026-12-17");
    case 1:
      return of(["2026-12-15"], "2026-12-15");
    case 2:
      return of([], "2026-12-02");
    default:
      return of([], null);
  }
}

/** One listed sailing of a search, as `GET /sailings?watch=` gives it. */
export function listedSailing(line: Line, n: number): Record<string, unknown> {
  const ship = SHIPS[line][n % SHIPS[line].length] ?? "Ship";
  const day = String(1 + ((n * 3) % 27)).padStart(2, "0");
  const listed = n % 6 !== 5;
  return {
    id: n === 0 && line === "celebrity" ? SAILING_ID : sailingId(line, n),
    line,
    ship,
    date: `2027-0${4 + Math.floor(n / 6)}-${day}`,
    listed,
    firstListed: "2026-11-30",
    lastListed: listed ? "2026-12-17" : "2026-12-12",
    latestVersion: 1 + (n % 3),
    ...changesOf(n, listed),
  };
}

/**
 * The checks' two facts that `GET /watches` and `GET /sailings?watch=` give beside their lists
 * (`crates/README.md`, `api-lambda`, E0.12-T02-S03, D247): the newest day of a check, and whether
 * the checks have stopped, which they have not.
 */
export const CHECKS_FACTS = { lastCheckDay: "2026-12-17", checksStopped: false } as const;

const PORTS = [
  "Barcelona",
  "Palma de Mallorca",
  "Marseille",
  "Genoa",
  "Florence / Pisa (Livorno)",
  "Rome (Civitavecchia)",
  "Naples",
  "Messina",
  "Valletta",
  "Santorini",
] as const;

/** One day of a sailing's itinerary: a port with its times, or a day at sea. */
function itineraryDay(index: number, shift: number): Record<string, unknown> {
  const date = `2027-04-${String(10 + index).padStart(2, "0")}`;
  if (index % 4 === 2) {
    return { date, stops: [{ kind: "at_sea" }] };
  }
  const name = PORTS[(index + shift) % PORTS.length] ?? "Port";
  return {
    date,
    stops: [{ kind: "port", name, arrival: index === 0 ? null : "07:00", departure: "18:00" }],
  };
}

/** One version of the walk's sailing: its record, its reads and what changed from the one before. */
function sailingVersion(number: number): Record<string, unknown> {
  return {
    number,
    sailing: {
      cruiseLine: "celebrity",
      ship: "Celebrity Beyond",
      departure: "2027-04-10",
      itinerary: { code: "BYM7", title: "7 Night Western Mediterranean" },
      days: Array.from({ length: 8 }, (_, index) => itineraryDay(index, number - 1)),
    },
    firstRead: `2026-12-0${number}T09:31:${String(10 + number).padStart(2, "0")}Z`,
    lastRead: number === 3 ? "2026-12-17T09:31:20Z" : `2026-12-0${number + 3}T09:31:14Z`,
    changes: number === 1 ? [] : [...CHANGE_WORDS],
  };
}

/** The walk's sailing's history, as `GET /sailings/{id}?user=` gives it. */
export function sailingHistory(): Record<string, unknown> {
  return {
    id: SAILING_ID,
    line: "celebrity",
    ship: "Celebrity Beyond",
    date: "2027-04-10",
    versions: [1, 2, 3].map((number) => sailingVersion(number)),
    listings: [
      {
        cruiseLine: "celebrity",
        url: SEARCH_URLS.celebrity,
        listed: true,
        spans: [{ first: "2026-11-30", last: "2026-12-17" }],
      },
    ],
  };
}

/** `GET /sailings?watch=`'s answer for the walk's watch: its two searches and their sailings. */
export function watchSailings(): Record<string, unknown> {
  return {
    ...CHECKS_FACTS,
    searches: (["celebrity", "norwegian"] as const).map((line) => ({
      cruiseLine: line,
      url: SEARCH_URLS[line],
      latestCheck: {
        day: "2026-12-17",
        readAt: "2026-12-17T09:31:20Z",
        outcome: "read",
        sailings: 12,
      },
      lastReadDay: "2026-12-17",
      sailings: Array.from({ length: 12 }, (_, n) => listedSailing(line, n)),
    })),
  };
}

/** The walk's watch, as `GET /watches/{id}` gives it. */
export function watch(): Record<string, unknown> {
  return {
    id: WATCH_ID,
    title: WATCHES[0].title,
    searches: [
      { cruiseLine: "celebrity", url: SEARCH_URLS.celebrity },
      { cruiseLine: "norwegian", url: SEARCH_URLS.norwegian },
    ],
  };
}

/** One of `adminSearches`' searches: its line's own, its number and what its latest check was. */
function adminSearch(
  n: number,
  standing: Readonly<Record<string, unknown>>,
): Record<string, unknown> {
  const line = n % 2 === 0 ? "celebrity" : "norwegian";
  return {
    id: `${n.toString(16).padStart(2, "0")}${"ab".repeat(31)}`,
    cruiseLine: line,
    url: `${SEARCH_URLS[line]}&n=${String(n)}`,
    paused: n === 5,
    ...standing,
  };
}

/** `GET /admin/searches`' answer: six searches, two failing, one on a paused line. */
export function adminSearches(): Record<string, unknown> {
  const read = { day: "2026-12-17", readAt: "2026-12-17T09:31:20Z", outcome: "read", sailings: 12 };
  const failed = {
    day: "2026-12-17",
    readAt: "2026-12-17T09:31:40Z",
    outcome: "failed",
    reason: "The line's site did not answer in time.",
  };
  const today = {
    failing: false,
    failingSince: null,
    lastReadDay: "2026-12-17",
    latestCheck: read,
  };
  return {
    searches: [
      adminSearch(0, {
        failing: true,
        failingSince: "2026-12-15",
        lastReadDay: "2026-12-14",
        latestCheck: failed,
      }),
      adminSearch(1, {
        failing: true,
        failingSince: "2026-12-17",
        lastReadDay: "2026-12-16",
        latestCheck: failed,
      }),
      adminSearch(2, today),
      adminSearch(3, today),
      adminSearch(4, today),
      adminSearch(5, { failing: false, failingSince: null, lastReadDay: null, latestCheck: null }),
    ],
  };
}

/** `GET /admin/lines`' answer. */
export function adminLines(): Record<string, unknown> {
  return {
    day: "2026-12-17",
    lines: [
      {
        cruiseLine: "celebrity",
        paused: false,
        checks: 3,
        requests: 18,
        elapsedMs: 41_200,
        caps: { maxPages: 20, pageSize: 50 },
      },
      {
        cruiseLine: "norwegian",
        paused: false,
        checks: 3,
        requests: 9,
        elapsedMs: 22_800,
        caps: { maxRequests: 40, deadlineSeconds: 240 },
      },
    ],
  };
}

/** `GET /admin/settings`' answer, the defaults. */
export function adminSettings(): Record<string, unknown> {
  return { reminderDays: 7, pausedLines: [] };
}

/** The user, as `POST /login` and `GET /users/{id}` give it: an admin, with no stored zone. */
export function user(): Record<string, unknown> {
  return { id: USER_ID, email: USER_EMAIL, timeZone: "America/New_York", admin: true };
}
