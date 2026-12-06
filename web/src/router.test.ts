import { describe, expect, it } from "vitest";

import { resolve } from "./router.ts";
import { sailingPath } from "./sailing-path.ts";

describe("resolve", () => {
  it("shows the home page at /", () => {
    expect(resolve("/")).toEqual({ page: "home", params: {} });
  });

  it("shows the settings page at /settings", () => {
    expect(resolve("/settings")).toEqual({ page: "settings", params: {} });
  });

  it("shows the privacy policy at /privacy", () => {
    expect(resolve("/privacy")).toEqual({ page: "privacy", params: {} });
  });

  // A sailing's history (E0.8-T03-S02).
  it("shows a sailing's history, its ship decoded once", () => {
    expect(resolve("/sailings/celebrity/Celebrity%20Eclipse/2028-01-17")).toEqual({
      page: "sailing",
      params: { line: "celebrity", ship: "Celebrity Eclipse", date: "2028-01-17" },
    });
    expect(
      resolve("/sailings/norwegian/%C3%86gir%27s%20%28Mk%2AII%29%21%20100%25/2028-02-29"),
    ).toEqual({
      page: "sailing",
      params: { line: "norwegian", ship: "Ægir's (Mk*II)! 100%", date: "2028-02-29" },
    });
    expect(resolve("/sailings/celebrity/A%2520B/2028-01-17")).toEqual({
      page: "sailing",
      params: { line: "celebrity", ship: "A%20B", date: "2028-01-17" },
    });
  });

  // The summary's own test link (`crates/summary/tests/summary_api/links.rs`,
  // `a_ships_name_is_one_percent_encoded_segment`), byte for byte: the page the summary links MUST
  // resolve, and `sailingPath` MUST name it again exactly.
  it("resolves the summary's own test link, and names it again byte for byte", () => {
    const path = "/sailings/celebrity/%C3%91and%C3%BA%20Star%2F%CE%A9%20~_-./2028-01-05";
    const route = resolve(path);
    expect(route).toEqual({
      page: "sailing",
      params: { line: "celebrity", ship: "Ñandú Star/Ω ~_-.", date: "2028-01-05" },
    });
    const { line = "", ship = "", date = "" } = route.params;
    expect(sailingPath(line, ship, date)).toBe(path);
  });

  it.each([
    "/sailings",
    "/sailings/celebrity/Ship",
    "/sailings/carnival/Ship/2028-01-17",
    "/sailings/CELEBRITY/Ship/2028-01-17",
    "/sailings/celebrity/Ship/2028-01-7",
    "/sailings/celebrity/Ship/2028-01-17T00:00",
    "/sailings/celebrity/Ship/2028-01-17/",
    "/sailings/celebrity//2028-01-17",
    "/sailings/celebrity/%E0%A4%A/2028-01-17",
    "/sailings/celebrity/50%/2028-01-17",
    "/Sailings/celebrity/Ship/2028-01-17",
  ])("shows Not found for a sailing's path at %j", (pathname) => {
    expect(resolve(pathname)).toEqual({ page: "notFound", params: {} });
  });

  it.each([
    "",
    "/watches",
    "/index.html",
    "//",
    "/ ",
    "/%E0%A4%A",
    "/HOME",
    "/settings/",
    "/Settings",
    "/settings/x",
    "/privacy/",
    "/Privacy",
  ])("shows Not found at %j", (pathname) => {
    expect(resolve(pathname)).toEqual({ page: "notFound", params: {} });
  });
});
