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
