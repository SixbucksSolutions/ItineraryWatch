import { describe, expect, it } from "vitest";

import { instant, localTime } from "./time.ts";

describe("localTime", () => {
  it.each([
    ["00:00", "12:00am"],
    ["01:34", "1:34am"],
    ["11:59", "11:59am"],
    ["12:00", "12:00pm"],
    ["12:56", "12:56pm"],
    ["16:00", "4:00pm"],
    ["23:05", "11:05pm"],
  ])("shows %s as %s", (value, shown) => {
    expect(localTime(value)).toBe(shown);
  });

  it.each(["", "4:00", "24:00", "12:60", "12:00:00", "noon"])("refuses %j", (value) => {
    expect(localTime(value)).toBeUndefined();
  });
});

describe("instant", () => {
  it("shows a time in the stored zone, unlabelled", () => {
    expect(
      instant("2029-04-27T05:34:00Z", { stored: "Asia/Tokyo", browser: "America/Chicago" }),
    ).toBe("2029-04-27 2:34pm");
  });

  it("shows a time in the browser's zone, labelled, when none is stored", () => {
    expect(instant("2031-11-07T12:56:00Z", { stored: null, browser: "America/Chicago" })).toBe(
      "2031-11-07 6:56am CST",
    );
  });

  it("crosses the date line into the zone's own date", () => {
    expect(instant("2029-04-27T20:00:00Z", { stored: "Asia/Tokyo", browser: undefined })).toBe(
      "2029-04-28 5:00am",
    );
  });

  it("shows midnight as 12:00am", () => {
    expect(instant("2029-04-27T00:00:00Z", { stored: "UTC", browser: undefined })).toBe(
      "2029-04-27 12:00am",
    );
  });

  it("falls back to the browser's zone for a stored zone Intl does not know", () => {
    expect(
      instant("2031-11-07T12:56:00Z", { stored: "Nowhere/Else", browser: "America/Chicago" }),
    ).toBe("2031-11-07 6:56am CST");
  });

  it("falls back to UTC, labelled, when no zone is known", () => {
    expect(instant("2031-11-07T12:56:00Z", { stored: null, browser: undefined })).toBe(
      "2031-11-07 12:56pm UTC",
    );
  });

  it.each(["", "2031-11-07", "yesterday", "2031-13-45T00:00:00Z"])("refuses %j", (value) => {
    expect(instant(value, { stored: "UTC", browser: undefined })).toBeUndefined();
  });
});
