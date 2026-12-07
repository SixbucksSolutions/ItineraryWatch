import { describe, expect, it } from "vitest";

import { type AdminLine, type AdminSearch, adminLineOf, adminSearchOf } from "./admin-api.ts";
import {
  capsTexts,
  choiceOf,
  durationText,
  lineView,
  NEVER,
  REMINDER_CHOICES,
  reminderOf,
  reminderText,
  searchView,
  storedNotice,
  timeText,
  withPaused,
} from "./admin-view.ts";
import {
  CELEBRITY_LINE,
  FAILING_SEARCH,
  NORWEGIAN_LINE,
  READ_SEARCH,
  UNCHECKED_SEARCH,
} from "./admin-fixtures.ts";

const NONE_PAUSED = { reminderDays: 7, pausedLines: [] } as const;
const CELEBRITY_PAUSED = { reminderDays: 7, pausedLines: ["celebrity"] } as const;
const LISBON = { stored: "Europe/Lisbon", browser: "Asia/Tokyo" } as const;

function search(value: unknown): AdminSearch {
  const read = adminSearchOf(value);
  if (read === undefined) {
    throw new Error("Not a search.");
  }
  return read;
}

function line(value: unknown): AdminLine {
  const read = adminLineOf(value);
  if (read === undefined) {
    throw new Error("Not a line.");
  }
  return read;
}

describe("durationText", () => {
  it.each([
    [0, "0 ms"],
    [850, "850 ms"],
    [999, "999 ms"],
    [1000, "1.0 s"],
    [12_300, "12.3 s"],
    [59_949, "59.9 s"],
    [59_950, "1 min"],
    [125_000, "2 min 5 s"],
    [3_599_000, "59 min 59 s"],
    [3_600_000, "1 h"],
    [3_900_000, "1 h 5 min"],
    [780_000, "13 min"],
  ])("shows %i ms as %s", (ms: number, text: string) => {
    expect(durationText(ms)).toBe(text);
  });
});

describe("the reminder setting", () => {
  it("offers every day, every 2 to 30 days, and never, in that order", () => {
    expect(REMINDER_CHOICES).toHaveLength(31);
    expect(REMINDER_CHOICES[0]).toEqual({ value: "1", label: "Every day" });
    expect(REMINDER_CHOICES[1]).toEqual({ value: "2", label: "Every 2 days" });
    expect(REMINDER_CHOICES[29]).toEqual({ value: "30", label: "Every 30 days" });
    expect(REMINDER_CHOICES[30]).toEqual({ value: NEVER, label: "Never" });
  });

  it("words each setting", () => {
    expect(reminderText(1)).toBe("Every day");
    expect(reminderText(7)).toBe("Every 7 days");
    expect(reminderText(null)).toBe("Never");
  });

  it("goes from a setting to the select's value and back", () => {
    for (const days of [1, 2, 7, 30, null]) {
      expect(reminderOf(choiceOf(days))).toBe(days);
    }
  });

  it.each(["0", "31", "", "7.0", "Never", "seven"])("reads no setting from %j", (value: string) => {
    expect(reminderOf(value)).toBeUndefined();
  });
});

describe("withPaused", () => {
  it("pauses a line, keeping the reminder and the lines' order", () => {
    expect(withPaused({ reminderDays: 3, pausedLines: ["norwegian"] }, "celebrity", true)).toEqual({
      reminderDays: 3,
      pausedLines: ["celebrity", "norwegian"],
    });
  });

  it("resumes a line, and changes nothing for a line already as asked", () => {
    expect(withPaused(CELEBRITY_PAUSED, "celebrity", false)).toEqual(NONE_PAUSED);
    expect(withPaused(CELEBRITY_PAUSED, "celebrity", true)).toEqual(CELEBRITY_PAUSED);
  });
});

describe("storedNotice", () => {
  it("says what was stored", () => {
    expect(storedNotice({ reminderDays: 3, pausedLines: [] })).toBe(
      "Stored: admins are reminded of a search that keeps failing every 3 days; no cruise line is paused.",
    );
    expect(storedNotice({ reminderDays: null, pausedLines: ["celebrity", "norwegian"] })).toBe(
      "Stored: admins are never reminded of a search that keeps failing; paused: Celebrity Cruises, Norwegian Cruise Line.",
    );
  });
});

describe("searchView", () => {
  it("shows a failing search with its line, URL, check, last read day and failing day", () => {
    expect(searchView(search(FAILING_SEARCH), NONE_PAUSED, LISBON)).toEqual({
      key: FAILING_SEARCH.id,
      line: "Celebrity Cruises",
      url: FAILING_SEARCH.url,
      check:
        "Checked for 2029-03-07, read 2029-03-07 10:00am: it could not be read: the site listed no sailings without saying there were none.",
      lastRead: "Last read successfully for 2029-03-04.",
      failing: "Failing since 2029-03-05.",
      paused: null,
    });
  });

  it("shows a read search's count, in the browser's zone, labelled, with none stored", () => {
    expect(
      searchView(search(READ_SEARCH), NONE_PAUSED, { stored: null, browser: "Asia/Tokyo" }),
    ).toEqual(
      expect.objectContaining({
        line: "Norwegian Cruise Line",
        check: "Checked for 2029-03-07, read 2029-03-07 7:02pm GMT+9: 12 sailings found.",
        lastRead: "Last read successfully for 2029-03-07.",
        failing: null,
      }),
    );
  });

  it("says a search with no check has had none", () => {
    expect(searchView(search(UNCHECKED_SEARCH), NONE_PAUSED, LISBON)).toEqual(
      expect.objectContaining({
        check: "Not checked yet.",
        lastRead: "Never read successfully.",
        failing: null,
        paused: null,
      }),
    );
  });

  it("shows a paused line's search as paused, not failing", () => {
    const paused = search({ ...FAILING_SEARCH, paused: true, failing: false, failingSince: null });
    expect(searchView(paused, CELEBRITY_PAUSED, LISBON)).toEqual(
      expect.objectContaining({
        failing: null,
        paused: "Paused: its cruise line's checks are paused.",
      }),
    );
  });

  it("follows the page's settings once a pause is stored", () => {
    expect(searchView(search(FAILING_SEARCH), CELEBRITY_PAUSED, LISBON)).toEqual(
      expect.objectContaining({ failing: null, paused: expect.any(String) as unknown }),
    );
  });
});

describe("lineView", () => {
  it("shows a line's use, saying plainly when its time is not known", () => {
    expect(lineView(line(CELEBRITY_LINE), NONE_PAUSED)).toEqual({
      cruiseLine: "celebrity",
      name: "Celebrity Cruises",
      paused: false,
      state: "Not paused.",
      use: "2 searches checked today, with 3 requests.",
      time: "Time taken: not known, since a check today did not record it.",
      caps: ["At most 5 pages a read.", "24 cruises a page."],
      toggle: "Pause",
    });
  });

  it("shows a line's time taken in a unit a person reads", () => {
    expect(lineView(line(NORWEGIAN_LINE), NONE_PAUSED)).toEqual(
      expect.objectContaining({
        use: "1 search checked today, with 25 requests.",
        time: "Time taken: 12.3 s.",
        caps: ["At most 49 requests a read.", "A read stops after 13 min."],
      }),
    );
  });

  it("shows no time, and not 0, for a line with no check today", () => {
    const idle = line({ ...NORWEGIAN_LINE, checks: 0, requests: 0, elapsedMs: 0 });
    expect(timeText(idle)).toBeNull();
    expect(lineView(idle, NONE_PAUSED).use).toBe("No search checked today.");
  });

  it("offers to resume a paused line", () => {
    expect(lineView(line(CELEBRITY_LINE), CELEBRITY_PAUSED)).toEqual(
      expect.objectContaining({
        paused: true,
        state: "Paused: its searches are not queued from the next day's dispatch.",
        toggle: "Resume",
      }),
    );
  });
});

describe("capsTexts", () => {
  it("words a single cap, and names one it does not know", () => {
    expect(
      capsTexts([
        { name: "maxPages", value: 1 },
        { name: "maxRequests", value: 1 },
        { name: "pageSize", value: 1 },
        { name: "newCap", value: 3 },
      ]),
    ).toEqual([
      "At most 1 page a read.",
      "At most 1 request a read.",
      "1 cruise a page.",
      "newCap: 3.",
    ]);
  });
});
