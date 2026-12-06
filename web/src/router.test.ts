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

  // The watch pages (E0.8-T03-S01).
  it("shows the new watch's form at /watches/new, never a watch called new", () => {
    expect(resolve("/watches/new")).toEqual({ page: "watchNew", params: {} });
  });

  it("shows a watch at /watches/{id}, its id decoded", () => {
    const id = "9d8c7b6a-5f4e-4d3c-8b2a-1f0e9d8c7b6a";
    expect(resolve(`/watches/${id}`)).toEqual({ page: "watch", params: { id } });
    expect(resolve("/watches/a%2Fb")).toEqual({ page: "watch", params: { id: "a/b" } });
  });

  it("shows a watch's form, filled in, at /watches/{id}/change", () => {
    const id = "9d8c7b6a-5f4e-4d3c-8b2a-1f0e9d8c7b6a";
    expect(resolve(`/watches/${id}/change`)).toEqual({ page: "watchChange", params: { id } });
  });

  it.each([
    "/watches/",
    "/watches/new/",
    "/watches/new/change",
    "/watches//change",
    "/watches/x/",
    "/watches/x/change/",
    "/watches/x/remove",
    "/watches/x/y/change",
    "/Watches/new",
    "/watches/%E0%A4%A",
  ])("shows Not found at the watch path %j", (pathname) => {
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
