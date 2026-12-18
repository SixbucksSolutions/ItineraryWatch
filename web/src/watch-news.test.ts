import { describe, expect, it } from "vitest";

import { SAILING_ID } from "./testing.ts";
import type { ListedSailing, SailingChange, SearchSailings } from "./watch-api.ts";
import { kindOf, linesOf, listRow, newsDays } from "./watch-news.ts";
import { plain } from "./watch-words.ts";

const URL = "https://www.celebritycruises.com/cruise-search?made-up=1";

/** A listed sailing, its `changeDays` the days of `changes` unless `more` gives them. */
function listed(more: Partial<ListedSailing>): ListedSailing {
  const changes = more.changes ?? [];
  return {
    id: SAILING_ID,
    line: "celebrity",
    ship: "Celebrity Made Up",
    date: "2029-03-14",
    listed: true,
    firstListed: "2028-11-02",
    lastListed: "2028-12-01",
    changeDays: changes.map(({ day }) => day),
    changes,
    lastChangeDay: changes[0]?.day ?? null,
    ...more,
  };
}

function changed(day: string, ...words: readonly string[]): SailingChange {
  return { day, kind: "changed", words };
}

function made(day: string, ...words: readonly string[]): SailingChange {
  return { day, kind: "new", words };
}

function removed(day: string): SailingChange {
  return { day, kind: "removed", words: [] };
}

function search(sailings: readonly ListedSailing[]): SearchSailings {
  return { cruiseLine: "celebrity", url: URL, latestCheck: null, lastReadDay: null, sailings };
}

describe("kindOf", () => {
  it("is the API's kind, its removal told as no longer listed", () => {
    expect(kindOf(made("2028-11-30"))).toBe("new");
    expect(kindOf(changed("2028-11-30"))).toBe("changed");
    expect(kindOf(removed("2028-11-30"))).toBe("gone");
  });
});

describe("linesOf", () => {
  it("gives a changed sailing's words as the API gives them", () => {
    expect(
      linesOf(changed("2028-11-30", "The second change.", "And its other part")),
    ).toStrictEqual(["The second change.", "And its other part"]);
    expect(linesOf(changed("2028-11-30"))).toStrictEqual([]);
  });

  it("gives a new sailing's title with a period, unless it ends in one, ! or ?", () => {
    expect(linesOf(made("2028-11-30", "7 Night Made Up"))).toStrictEqual(["7 Night Made Up."]);
    for (const title of ["7 Night Made Up.", "Made Up!", "Made Up?"]) {
      expect(linesOf(made("2028-11-30", title))).toStrictEqual([title]);
    }
    expect(linesOf(made("2028-11-30"))).toStrictEqual([]);
  });

  it("gives nothing for a sailing no longer listed", () => {
    expect(linesOf({ day: "2028-11-30", kind: "removed", words: ["Never shown"] })).toStrictEqual(
      [],
    );
  });
});

describe("newsDays", () => {
  it("groups the changes by day, newest first, each day's rows by their sailings' dates", () => {
    const days = newsDays([
      search([
        listed({
          ship: "Late",
          date: "2029-05-01",
          changes: [changed("2028-11-30", "The second change.", "And its other part.")],
        }),
        listed({
          id: null,
          ship: "Early",
          date: "2029-01-01",
          changes: [removed("2028-11-30"), made("2028-11-26", "8 Night Made Up")],
        }),
      ]),
    ]);
    expect(days.map((day) => [plain(day.heading), day.rows.map((row) => row.name)])).toStrictEqual([
      ["On Thursday 2028-11-30", ["Early", "Late"]],
      ["On Sunday 2028-11-26", ["Early"]],
    ]);
    // A sailing with no id has no link, and its kind and words all the same.
    expect(days[0]?.rows[0]?.href).toBeNull();
    expect(days[0]?.rows[0]?.tag?.kind).toBe("gone");
    expect(days[1]?.rows[0]?.href).toBeNull();
    expect(days[1]?.rows[0]?.tag?.kind).toBe("new");
    expect(days[1]?.rows[0]?.lines).toStrictEqual(["8 Night Made Up."]);
    expect(days[0]?.rows[1]?.tag?.kind).toBe("changed");
    expect(days[0]?.rows[1]?.lines).toStrictEqual(["The second change.", "And its other part."]);
    expect(new Set(days.flatMap((day) => day.rows.map((row) => row.id))).size).toBe(3);
  });

  it("has no day when nothing changed", () => {
    expect(newsDays([search([listed({ lastChangeDay: "2028-10-01" })])])).toStrictEqual([]);
  });
});

describe("listRow", () => {
  it("tags a sailing's newest change with its kind and day, else says when it last changed or was listed", () => {
    const news = listRow(
      listed({ changes: [made("2028-11-30", "7 Night"), changed("2028-11-27", "Was")] }),
      "r",
    );
    expect(plain(news.tag?.words)).toBe("New on 2028-11-30");
    expect(news.tag?.kind).toBe("new");
    expect(news.lines).toStrictEqual([]);
    const gone = listRow(listed({ listed: false, changes: [removed("2028-11-29")] }), "r");
    expect(plain(gone.tag?.words)).toBe("No longer listed on 2028-11-29");
    expect(plain(listRow(listed({ lastChangeDay: "2028-10-01" }), "r").soft)).toBe(
      "Last changed 2028-10-01.",
    );
    expect(plain(listRow(listed({ listed: false, lastListed: "2028-10-02" }), "r").soft)).toBe(
      "Last listed 2028-10-02.",
    );
    expect(listRow(listed({}), "r").soft).toBeNull();
  });
});
