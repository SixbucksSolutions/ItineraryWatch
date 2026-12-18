// The sailing page's path (E0.8-T03-S02, E0.8-T06-S01, D140).
import { describe, expect, it } from "vitest";

import { sailingId } from "./sailing.ts";
import { sailingHistoryPath, sailingPath } from "./sailing-history.ts";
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
