import { describe, expect, it } from "vitest";

import { type AdminLine, type AdminSearch, adminLineOf, adminSearchOf } from "./admin-api.ts";
import {
  leadSentence,
  noFailing,
  pausedWords,
  reminderSaved,
  stoppedTag,
  useWords,
} from "./admin-lead.ts";
import {
  capsText,
  choiceOf,
  durationText,
  lineView,
  NEVER,
  type Piece,
  REMINDER_CHOICES,
  reminderOf,
  reminderText,
  searchView,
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

/** A sentence's pieces as the words a person reads. */
function said(pieces: readonly Piece[] | null): string | null {
  return pieces === null ? null : pieces.map(({ text }) => text).join("");
}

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

describe("the words of a change", () => {
  it("says a line that was paused, or resumed", () => {
    expect(pausedWords("celebrity", true)).toBe("Celebrity Cruises is paused.");
    expect(pausedWords("norwegian", false)).toBe("Norwegian Cruise Line is being read again.");
  });

  it("says what reminder was stored", () => {
    expect(reminderSaved(null)).toBe("Saved. The admins are never reminded.");
    expect(reminderSaved(1)).toBe("Saved. The admins are reminded every day.");
    expect(reminderSaved(3)).toBe("Saved. The admins are reminded every 3 days.");
  });
});

describe("searchView", () => {
  it("shows a failing search with its reason, its check, its last read day and its failing day", () => {
    const view = searchView(search(FAILING_SEARCH), NONE_PAUSED, LISBON);
    expect(view).toEqual(
      expect.objectContaining({
        key: FAILING_SEARCH.id,
        line: "Celebrity Cruises",
        url: FAILING_SEARCH.url,
        outside: "See this search on Celebrity's site",
        paused: null,
      }),
    );
    expect(said(view.failing)).toBe("Failing since 2029-03-05");
    expect(said(view.status)).toBe(
      "The site listed no sailings without saying there were none. Checked 2029-03-07 10:00am. Last read successfully for 2029-03-04.",
    );
  });

  it("gives a day and a time of day each as a piece of its own, to be drawn whole", () => {
    const { status } = searchView(search(FAILING_SEARCH), NONE_PAUSED, LISBON);
    expect(status.filter(({ kind }) => kind !== "text")).toEqual([
      { kind: "day", text: "2029-03-07" },
      { kind: "clock", text: "10:00am" },
      { kind: "day", text: "2029-03-04" },
    ]);
  });

  it("shows a read search's count, in the browser's zone, labelled, with none stored", () => {
    const view = searchView(search(READ_SEARCH), NONE_PAUSED, {
      stored: null,
      browser: "Asia/Tokyo",
    });
    expect(view.line).toBe("Norwegian Cruise Line");
    expect(view.outside).toBe("See this search on Norwegian's site");
    expect(view.failing).toBeNull();
    expect(said(view.status)).toBe("12\u00A0sailings found, read 2029-03-07 7:02pm GMT+9.");
  });

  it("counts one sailing in the singular", () => {
    const one = search({
      ...READ_SEARCH,
      latestCheck: { ...READ_SEARCH.latestCheck, sailings: 1 },
    });
    expect(said(searchView(one, NONE_PAUSED, LISBON).status)).toBe(
      "1\u00A0sailing found, read 2029-03-07 10:02am.",
    );
  });

  it("says a search with no check has had none", () => {
    const view = searchView(search(UNCHECKED_SEARCH), NONE_PAUSED, LISBON);
    expect(said(view.status)).toBe("Not checked yet. Never read successfully.");
    expect(view.failing).toBeNull();
    expect(view.paused).toBeNull();
  });

  it("says a failed search was never read, and a reason this page does not know", () => {
    const never = search({
      ...FAILING_SEARCH,
      lastReadDay: null,
      latestCheck: { ...FAILING_SEARCH.latestCheck, reason: "a_new_reason" },
    });
    expect(said(searchView(never, NONE_PAUSED, LISBON).status)).toBe(
      "It could not be read, for a reason this page does not know. Checked 2029-03-07 10:00am. Never read successfully.",
    );
  });

  it("shows a paused line's search as paused, not failing", () => {
    const paused = search({ ...FAILING_SEARCH, paused: true, failing: false, failingSince: null });
    const view = searchView(paused, CELEBRITY_PAUSED, LISBON);
    expect(view.failing).toBeNull();
    expect(view.paused).toBe("Paused with its cruise line.");
  });

  it("follows the page's settings once a pause is stored", () => {
    const view = searchView(search(FAILING_SEARCH), CELEBRITY_PAUSED, LISBON);
    expect(view.failing).toBeNull();
    expect(view.paused).toBe("Paused with its cruise line.");
  });
});

describe("lineView", () => {
  it("shows a line's use, saying plainly when its time is not known", () => {
    const view = lineView(line(CELEBRITY_LINE), NONE_PAUSED, null);
    expect(view).toEqual(
      expect.objectContaining({
        cruiseLine: "celebrity",
        name: "Celebrity Cruises",
        paused: false,
        facts: [
          "2\u00A0searches checked, with 3\u00A0requests.",
          "Time taken: not known, since a check did not record it.",
          "At most 5\u00A0pages a read, 24\u00A0cruises a page.",
        ],
        toggle: "Pause Celebrity Cruises",
      }),
    );
    expect(said(view.state)).toBe("Being read every day.");
  });

  it("shows a line's time taken in a unit a person reads", () => {
    expect(lineView(line(NORWEGIAN_LINE), NONE_PAUSED, null).facts).toEqual([
      "1\u00A0search checked, with 25\u00A0requests.",
      "Time taken: 12.3 s.",
      "At most 49\u00A0requests a read. A read stops after 13 min.",
    ]);
  });

  it("shows no time, and not 0, for a line with no check on the day", () => {
    const idle = line({ ...NORWEGIAN_LINE, checks: 0, requests: 0, elapsedMs: 0 });
    expect(timeText(idle)).toBeNull();
    expect(lineView(idle, NONE_PAUSED, null).facts[0]).toBe("No search was checked.");
    expect(lineView(idle, NONE_PAUSED, null).facts).toHaveLength(2);
  });

  it("offers to resume a paused line", () => {
    const view = lineView(line(CELEBRITY_LINE), CELEBRITY_PAUSED, null);
    expect(view.paused).toBe(true);
    expect(view.toggle).toBe("Resume Celebrity Cruises");
    expect(said(view.state)).toBe("Paused. Its searches are not read from the next day on.");
  });

  it("says a running line has not been read since the day checks stopped", () => {
    const view = lineView(line(CELEBRITY_LINE), NONE_PAUSED, "2029-03-04");
    expect(said(view.state)).toBe("Not read since 2029-03-04.");
    expect(lineView(line(CELEBRITY_LINE), CELEBRITY_PAUSED, "2029-03-04").paused).toBe(true);
  });
});

describe("capsText", () => {
  it("words each cap, pages with their size, and names one it does not know", () => {
    expect(
      capsText([
        { name: "maxPages", value: 1 },
        { name: "maxRequests", value: 1 },
        { name: "pageSize", value: 1 },
        { name: "newCap", value: 3 },
      ]),
    ).toBe(
      "At most 1\u00A0page a read, 1\u00A0cruise a page. At most 1\u00A0request a read. newCap: 3.",
    );
  });

  it("words a page size with no pages on its own", () => {
    expect(capsText([{ name: "pageSize", value: 24 }])).toBe("24\u00A0cruises a page.");
  });
});

describe("the page's opening sentence (tie 7)", () => {
  it.each([
    [1, [], false, "1\u00A0search is failing. No cruise line is paused."],
    [2, ["celebrity"], false, "2\u00A0searches are failing. Celebrity Cruises is paused."],
    [
      0,
      ["celebrity", "norwegian"],
      false,
      "No search is failing. Celebrity Cruises and Norwegian Cruise Line are paused.",
    ],
    [0, [], true, "No search was failing then. No cruise line is paused."],
  ] as const)("for %i failing, paused %j, stopped %s", (failing, paused, stopped, words) => {
    expect(leadSentence(failing, paused, stopped)).toBe(words);
  });
});

describe("where checks have stopped", () => {
  it("says so, with the day of the last, and where no search was failing", () => {
    expect(said(stoppedTag("2029-03-04"))).toBe("Checks have stopped. The last was on 2029-03-04.");
    expect(said(noFailing("2029-03-04"))).toBe("No search was failing on 2029-03-04.");
    expect(said(noFailing(null))).toBe("No search is failing.");
    expect(said(useWords("2029-03-07"))).toBe("Use on 2029-03-07, a day in UTC.");
  });
});
