import { describe, expect, it } from "vitest";

import { resolve } from "./router.ts";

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
