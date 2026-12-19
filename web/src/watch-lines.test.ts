import { describe, expect, it } from "vitest";

import { SAILING_ID } from "./testing.ts";
import type { SearchSailings, WatchSailings } from "./watch-api.ts";
import {
  answerOf,
  checkSentence,
  foldLabel,
  NOT_CHECKED,
  reasonSentence,
  stateOf,
  topOf,
} from "./watch-lines.ts";
import { checkSentence as pageCheckSentence } from "./watch-page.ts";
import { plain } from "./watch-words.ts";

const CELEBRITY = "https://www.celebritycruises.com/cruise-search?made-up=1";
const ZONES = { stored: "Europe/Lisbon", browser: "Asia/Tokyo" } as const;
const READ = {
  day: "2028-12-01",
  readAt: "2028-12-01T10:00:05Z",
  outcome: "read",
  sailings: 3,
} as const;

/** One search of `GET /sailings?watch=`, read. */
function search(more: Partial<SearchSailings>): SearchSailings {
  return {
    cruiseLine: "celebrity",
    url: CELEBRITY,
    latestCheck: {
      day: "2028-12-01",
      readAt: "2028-12-01T10:00:05Z",
      outcome: "read",
      sailings: 0,
    },
    lastReadDay: "2028-12-01",
    sailings: [],
    ...more,
  };
}

/** An answer of `GET /sailings?watch=`. */
function answer(searches: readonly SearchSailings[], stopped = false): WatchSailings {
  return { searches, lastCheckDay: "2028-12-01", checksStopped: stopped };
}

describe("answerOf", () => {
  it("is nothing when no search has been checked", () => {
    expect(answerOf(answer([search({ latestCheck: null, lastReadDay: null })]))).toBeNull();
  });

  it("says no sailings were found, with the day", () => {
    expect(answerOf(answer([search({})]))?.lines.map(({ words }) => plain(words))).toStrictEqual([
      "No sailings found on 2028-12-01.",
    ]);
  });

  it("says each failed search calmly, each read one had no changes, and never Nothing changed", () => {
    const failed = search({
      cruiseLine: "norwegian",
      latestCheck: {
        day: "2028-12-01",
        readAt: "2028-12-01T10:00:05Z",
        outcome: "failed",
        reason: "refused",
      },
      lastReadDay: null,
    });
    const said = answerOf(answer([search({}), failed]));
    expect(said?.calm).toBe(true);
    expect(said?.lines.map(({ words }) => plain(words))).toStrictEqual([
      "ItineraryWatch could not check Norwegian Cruise Line on 2028-12-01. It will try again tomorrow.",
      "Celebrity Cruises was checked on 2028-12-01, with no changes.",
    ]);
    expect(said?.lines.map(({ failed: marked }) => marked)).toStrictEqual([true, false]);
  });

  it("says above the news that a read search had no changes when its sailings' changes are none", () => {
    const failed = search({
      cruiseLine: "norwegian",
      latestCheck: {
        day: "2028-12-01",
        readAt: "2028-12-01T10:00:05Z",
        outcome: "failed",
        reason: "refused",
      },
      lastReadDay: null,
    });
    const sailing = {
      id: SAILING_ID,
      line: "celebrity" as const,
      ship: "Celebrity A",
      date: "2029-03-14",
      listed: true,
      firstListed: "2028-10-01",
      lastListed: "2028-12-01",
      lastChangeDay: "2028-12-01",
    };
    const told = {
      day: "2028-12-01",
      kind: "changed",
      words: ["Nassau is now Bimini."],
    } as const;
    const lines = (changeDays: readonly string[], changes: readonly (typeof told)[]) =>
      topOf([search({ sailings: [{ ...sailing, changeDays, changes }] }), failed]).map(
        ({ words }) => plain(words),
      );
    // D269: the news, and so whether a search had any, is drawn from `changes` alone.
    expect(lines(["2028-12-01"], [])).toContain(
      "Celebrity Cruises was checked on 2028-12-01, with no changes.",
    );
    expect(lines([], [told])).not.toContain(
      "Celebrity Cruises was checked on 2028-12-01, with no changes.",
    );
  });

  it("gives the last change's day beside Nothing changed and its date", () => {
    const listed = {
      id: SAILING_ID,
      line: "celebrity" as const,
      ship: "Celebrity A",
      date: "2029-03-14",
      listed: true,
      firstListed: "2028-10-01",
      lastListed: "2028-12-01",
      changeDays: [],
      changes: [],
      lastChangeDay: "2028-11-03",
    };
    const said = answerOf(answer([search({ sailings: [listed] })]));
    expect(said?.lines.map(({ words }) => plain(words))).toStrictEqual([
      "Nothing changed on 2028-12-01.",
    ]);
    expect(plain(said?.last)).toBe("The last change was on 2028-11-03.");
  });
});

describe("a line's words", () => {
  it("counts its sailings in its fold's label", () => {
    expect([foldLabel(0), foldLabel(1), foldLabel(13)]).toStrictEqual([
      "More about this search",
      "See the sailing",
      "See all 13\u00A0sailings",
    ]);
  });

  it("says a read with no sailings, and when it was read, in the stored zone", () => {
    expect(plain(stateOf(search({}), 0, ZONES))).toBe(
      "Last checked 2028-12-01 10:00am. Celebrity's site listed no sailings. You will get an email when one appears.",
    );
  });

  it("says a failed check's reason as a sentence, never its code", () => {
    expect(reasonSentence("challenge")).toBe("The site answered with a bot challenge.");
    expect(reasonSentence("made_up_reason")).toBe(
      "The search could not be read, for a reason this page does not know.",
    );
  });
});

describe("checkSentence, /admin's words for a check", () => {
  it("is the one /admin reads through a watch's page", () => {
    expect(pageCheckSentence).toBe(checkSentence);
  });

  it("says a check in words, a failed one's reason never by its code", () => {
    expect(checkSentence(null, ZONES)).toBe(NOT_CHECKED);
    expect(checkSentence({ ...READ, outcome: "read", sailings: 1 }, ZONES)).toBe(
      "Checked for 2028-12-01, read 2028-12-01 10:00am: 1 sailing found.",
    );
    expect(
      checkSentence(
        { day: "2028-12-01", readAt: "2028-12-01T10:00:05Z", outcome: "failed", reason: "refused" },
        ZONES,
      ),
    ).toBe(
      "Checked for 2028-12-01, read 2028-12-01 10:00am: it could not be read: the site refused the request.",
    );
  });
});
