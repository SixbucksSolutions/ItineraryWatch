import { describe, expect, it } from "vitest";

import type { SailingHistory } from "./sailing-history.ts";
import { OTHER_SAILING_ID, SAILING_ID } from "./testing.ts";
import type { ListedSailing, SearchSailings } from "./watch-api.ts";
import { changedIds, kindOn, linesOn, listRow, newsDays } from "./watch-news.ts";
import { plain } from "./watch-words.ts";

const URL = "https://www.celebritycruises.com/cruise-search?made-up=1";

function listed(more: Partial<ListedSailing>): ListedSailing {
  return {
    id: SAILING_ID,
    line: "celebrity",
    ship: "Celebrity Made Up",
    date: "2029-03-14",
    listed: true,
    firstListed: "2028-11-02",
    lastListed: "2028-12-01",
    changeDays: [],
    lastChangeDay: null,
    ...more,
  };
}

function version(number: number, firstRead: string, title: string, changes: readonly string[]) {
  return {
    number,
    sailing: {
      cruiseLine: "celebrity",
      ship: "Celebrity Made Up",
      departure: "2029-03-14",
      itinerary: { code: "MU7", title },
      days: [],
    },
    firstRead: `${firstRead}T10:00:05Z`,
    lastRead: `${firstRead}T10:00:05Z`,
    changes,
  };
}

const HISTORY: SailingHistory = {
  id: SAILING_ID,
  line: "celebrity",
  ship: "Celebrity Made Up",
  date: "2029-03-14",
  versions: [
    version(1, "2028-11-02", "7 Night Made Up", []),
    version(2, "2028-11-27", "7 Night Made Up", ["The first change."]),
    version(3, "2028-11-30", "8 Night Made Up", ["The second change.", "And its other part."]),
  ],
  listings: [
    {
      cruiseLine: "celebrity",
      url: URL,
      listed: true,
      spans: [
        { first: "2028-11-02", last: "2028-11-20" },
        { first: "2028-11-25", last: "2028-12-01" },
      ],
    },
  ],
};

function search(sailings: readonly ListedSailing[]): SearchSailings {
  return { cruiseLine: "celebrity", url: URL, latestCheck: null, lastReadDay: null, sailings };
}

describe("kindOn", () => {
  it("is a removal on a day after the last listing of a sailing no longer listed", () => {
    const gone = listed({ listed: false, lastListed: "2028-11-29" });
    expect(kindOn(gone, "2028-11-30")).toBe("gone");
    expect(kindOn(gone, "2028-11-28")).toBe("changed");
  });

  it("is a listing on its first listed day, or on the first day of a span of its history", () => {
    expect(kindOn(listed({ firstListed: "2028-11-30" }), "2028-11-30")).toBe("new");
    expect(kindOn(listed({}), "2028-11-25", HISTORY)).toBe("new");
    expect(kindOn(listed({}), "2028-11-25")).toBe("changed");
  });

  it("is a change on any other day", () => {
    expect(kindOn(listed({}), "2028-11-30", HISTORY)).toBe("changed");
  });
});

describe("linesOn", () => {
  it("gives the API's words of the version the day's check read", () => {
    expect(linesOn("changed", "2028-11-30", HISTORY)).toStrictEqual([
      "The second change.",
      "And its other part.",
    ]);
    expect(linesOn("changed", "2028-11-27", HISTORY, "2028-11-30")).toStrictEqual([
      "The first change.",
    ]);
  });

  it("matches a check read after midnight UTC to its change day, not the day it was read", () => {
    expect(linesOn("changed", "2028-11-26", HISTORY, "2028-11-30")).toStrictEqual([
      "The first change.",
    ]);
    expect(linesOn("changed", "2028-11-28", HISTORY, "2028-11-30")).toStrictEqual([]);
  });

  it("gives a new sailing's itinerary, and nothing for a removal or with no history", () => {
    expect(linesOn("new", "2028-11-25", HISTORY)).toStrictEqual(["7 Night Made Up."]);
    expect(linesOn("gone", "2028-11-30", HISTORY)).toStrictEqual([]);
    expect(linesOn("changed", "2028-11-30")).toStrictEqual([]);
    expect(linesOn("changed", "2028-11-03", HISTORY, "2028-11-27")).toStrictEqual([]);
    expect(linesOn("new", "2028-12-01", HISTORY)).toStrictEqual(["8 Night Made Up."]);
  });
});

describe("changedIds", () => {
  it("names each sailing changed in the last 7 days once, and none with no id", () => {
    const searches = [
      search([
        listed({ changeDays: ["2028-12-01", "2028-11-29"] }),
        listed({ id: OTHER_SAILING_ID }),
        listed({ id: null, changeDays: ["2028-12-01"] }),
      ]),
      search([listed({ changeDays: ["2028-12-01"] })]),
    ];
    expect(changedIds(searches)).toStrictEqual([SAILING_ID]);
  });
});

describe("newsDays", () => {
  it("groups the changes by day, newest first, each day's rows by their sailings' dates", () => {
    const days = newsDays(
      [
        search([
          listed({ ship: "Late", date: "2029-05-01", changeDays: ["2028-11-30"] }),
          listed({
            id: null,
            ship: "Early",
            date: "2029-01-01",
            changeDays: ["2028-11-30", "2028-11-26"],
          }),
        ]),
      ],
      { [SAILING_ID]: HISTORY },
    );
    expect(days.map((day) => [plain(day.heading), day.rows.map((row) => row.name)])).toStrictEqual([
      ["On Thursday 2028-11-30", ["Early", "Late"]],
      ["On Sunday 2028-11-26", ["Early"]],
    ]);
    expect(days[0]?.rows[0]?.href).toBeNull();
    expect(days[0]?.rows[1]?.lines).toStrictEqual(["The second change.", "And its other part."]);
    expect(new Set(days.flatMap((day) => day.rows.map((row) => row.id))).size).toBe(3);
  });
});

describe("listRow", () => {
  it("tags a sailing's newest news with its day, else says when it last changed or was listed", () => {
    const none = {};
    const news = listRow(listed({ changeDays: ["2028-11-30"] }), "r", none);
    expect(plain(news.tag?.words)).toBe("Changed on 2028-11-30");
    expect(news.lines).toStrictEqual([]);
    expect(plain(listRow(listed({ lastChangeDay: "2028-10-01" }), "r", none).soft)).toBe(
      "Last changed 2028-10-01.",
    );
    expect(
      plain(listRow(listed({ listed: false, lastListed: "2028-10-02" }), "r", none).soft),
    ).toBe("Last listed 2028-10-02.");
    expect(listRow(listed({}), "r", none).soft).toBeNull();
  });
});
