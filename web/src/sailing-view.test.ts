// The sailing page's path and its stops' words (E0.8-T03-S02, E0.8-T06-S01, D67, D140).
import { describe, expect, it } from "vitest";

import { sailingId, stopText } from "./sailing.ts";
import { type Stop, sailingHistoryPath, sailingPath } from "./sailing-history.ts";
import { SAILING_ID, USER_ID } from "./testing.ts";

describe("the sailing's path", () => {
  it("is /sailings/{id}, on the web app and the API alike, and the page reads its id back", () => {
    expect(sailingPath(SAILING_ID)).toBe(`/sailings/${SAILING_ID}`);
    expect(sailingId(sailingPath(SAILING_ID))).toBe(SAILING_ID);
  });

  it("asks the API for the sailing with the caller's user id as one query value", () => {
    expect(sailingHistoryPath(SAILING_ID, USER_ID)).toBe(`/sailings/${SAILING_ID}?user=${USER_ID}`);
    expect(sailingHistoryPath(SAILING_ID, "a&b=c")).toBe(`/sailings/${SAILING_ID}?user=a%26b%3Dc`);
  });

  it.each([
    "/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
    `/sailings/${SAILING_ID.toUpperCase()}`,
    `/sailings/${SAILING_ID}/`,
    `/sailings/${SAILING_ID}/x`,
    "/sailings/7c9e6679-7425-10de-944b-e07fc1f90ae7",
    "/sailings/7c9e6679-7425-40de-044b-e07fc1f90ae7",
    `/watches/${SAILING_ID}`,
  ])("names no sailing at %j", (pathname) => {
    expect(sailingId(pathname)).toBeUndefined();
  });
});

describe("a stop's words", () => {
  it.each<[Stop, string]>([
    [{ kind: "at_sea" }, "At sea"],
    [
      { kind: "port", name: "Oranjestad", arrival: "08:00", departure: "17:00" },
      "Oranjestad, arrives 8:00am, departs 5:00pm",
    ],
    [{ kind: "port", name: "Miami", arrival: null, departure: "16:00" }, "Miami, departs 4:00pm"],
    [{ kind: "port", name: "Miami", arrival: "00:30", departure: null }, "Miami, arrives 12:30am"],
    [{ kind: "port", name: "Miami", arrival: null, departure: null }, "Miami"],
    [
      { kind: "scenic_cruising", name: "Panama Canal", start: "06:00", end: "12:00" },
      "Panama Canal (scenic cruising), starts 6:00am, ends 12:00pm",
    ],
    [
      { kind: "scenic_cruising", name: "Glacier Bay", start: null, end: "23:59" },
      "Glacier Bay (scenic cruising), ends 11:59pm",
    ],
  ])("words %j as %j", (stop, words) => {
    expect(stopText(stop)).toBe(words);
  });
});
