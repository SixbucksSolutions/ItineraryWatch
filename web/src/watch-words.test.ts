import { describe, expect, it } from "vitest";

import { count, date, moment, plain, weekday, weekdayOf, words } from "./watch-words.ts";

describe("watch-words", () => {
  it("names a date's weekday in UTC", () => {
    expect(weekdayOf("2028-01-09")).toBe("Sunday");
    expect(weekdayOf("2028-02-29")).toBe("Tuesday");
    expect(weekdayOf("not a date")).toBe("");
  });

  it("keeps dates and times apart from the words around them", () => {
    const sentence = words("Departs ", weekday("2028-01-09"), " and ", date("2028-01-10"), ".");
    expect(sentence[1]).toStrictEqual({ kind: "weekday", weekday: "Sunday", date: "2028-01-09" });
    expect(plain(sentence)).toBe("Departs Sunday 2028-01-09 and 2028-01-10.");
  });

  it("writes a moment as time.ts does, its date and its time apart", () => {
    const piece = moment("2028-01-09T15:04:00Z", { stored: null, browser: "America/New_York" });
    expect(piece).toStrictEqual({
      kind: "instant",
      iso: "2028-01-09T15:04:00Z",
      date: "2028-01-09",
      time: "10:04am EST",
    });
    expect(moment("soon", { stored: null, browser: undefined })).toStrictEqual({
      kind: "text",
      text: "soon",
    });
  });

  it("counts a thing, its number and its word on one line", () => {
    expect([count(1, "sailing"), count(2, "sailing")]).toStrictEqual([
      "1\u00A0sailing",
      "2\u00A0sailings",
    ]);
  });
});
