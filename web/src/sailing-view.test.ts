// The sailing page's path and its stops' words (E0.8-T03-S02, D67, D124).
import { describe, expect, it } from "vitest";

import { resolve } from "./router.ts";
import { sailingParams, stopText } from "./sailing.ts";
import type { Stop } from "./sailing-history.ts";
import { sailingPath } from "./sailing-path.ts";
import { LINES } from "./watch-api.ts";

/** A made-up ship's name holding a space, `(`, `)`, `*`, `'`, `!`, `%` and non-ASCII letters. */
const ODD_SHIP = "Ægir's (Mk*II)! 100% Ö";

/** The path `path`'s page names, decoded by the router, encoded again as the API's path is. */
function again(path: string): string | undefined {
  const params = sailingParams(path);
  return params === undefined ? undefined : sailingPath(params.line, params.ship, params.date);
}

describe("the sailing's path", () => {
  it("names each line the router accepts, and no other", () => {
    for (const { cruiseLine } of LINES) {
      expect(resolve(sailingPath(cruiseLine, "A Ship", "2028-01-17")).page).toBe("sailing");
    }
    expect(resolve(sailingPath("carnival", "A Ship", "2028-01-17")).page).toBe("notFound");
  });

  it("decodes the ship exactly as D124 encodes it, and the API's path is the page's", () => {
    for (const ship of [ODD_SHIP, "Celebrity Eclipse", "Norwegian Joy", "100%", "%20", "a%2Fb"]) {
      const path = sailingPath("norwegian", ship, "2028-01-17");
      const params = sailingParams(path);
      expect(params).toEqual({ line: "norwegian", ship, date: "2028-01-17" });
      expect(again(path)).toBe(path);
    }
    expect(sailingPath("norwegian", ODD_SHIP, "2028-01-17")).toBe(
      "/sailings/norwegian/%C3%86gir%27s%20%28Mk%2AII%29%21%20100%25%20%C3%96/2028-01-17",
    );
  });

  it.each([
    "/sailings/celebrity/Celebrity%20Eclipse",
    "/sailings/carnival/Ship/2028-01-17",
    "/sailings/Celebrity/Ship/2028-01-17",
    "/sailings/celebrity/Ship/2028-1-17",
    "/sailings/celebrity/Ship/20280117",
    "/sailings/celebrity/Ship/2028-01-17/",
    "/sailings/celebrity//2028-01-17",
    "/sailings/celebrity/%E0%A4%A/2028-01-17",
    "/sailings/celebrity/100%/2028-01-17",
    "/sailings/celebrity/a/b/2028-01-17",
  ])("names no sailing at %j", (pathname) => {
    expect(sailingParams(pathname)).toBeUndefined();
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
