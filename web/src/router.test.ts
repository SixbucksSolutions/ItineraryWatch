import { describe, expect, it } from "vitest";

import { resolve } from "./router.ts";
import { SAILING_ID } from "./testing.ts";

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

  // The admin page (E0.9-T03-S01): `/admin` alone; the page itself is "Not found" to all but an admin.
  it("shows the admin page at /admin", () => {
    expect(resolve("/admin")).toEqual({ page: "admin", params: {} });
  });

  it.each(["/admin/", "/admin/searches", "/Admin", "/admins"])(
    "shows Not found at %j",
    (pathname: string) => {
      expect(resolve(pathname)).toEqual({ page: "notFound", params: {} });
    },
  );

  // A sailing's history by its UUIDv4 id (E0.8-T03-S02, E0.8-T06-S01, D140).
  it("shows a sailing's history at /sailings/{id}, for a UUIDv4 in lowercase", () => {
    expect(resolve(`/sailings/${SAILING_ID}`)).toEqual({
      page: "sailing",
      params: { id: SAILING_ID },
    });
    for (const variant of ["8", "9", "a", "b"]) {
      const id = `0a1b2c3d-4e5f-4a6b-${variant}c7d-8e9f0a1b2c3d`;
      expect(resolve(`/sailings/${id}`)).toEqual({ page: "sailing", params: { id } });
    }
  });

  // D124's old path is gone, with no redirect (D140, 3): the summaries sent before T06 carry it.
  it.each([
    "/sailings/celebrity/Celebrity%20Eclipse/2028-01-17",
    "/sailings/norwegian/Norwegian%20Joy/2028-01-09",
    "/sailings/celebrity/%C3%91and%C3%BA%20Star%2F%CE%A9%20~_-./2028-01-05",
  ])("shows Not found at the old sailing path %j", (pathname) => {
    expect(resolve(pathname)).toEqual({ page: "notFound", params: {} });
  });

  it.each([
    ["no id", "/sailings"],
    ["an empty id", "/sailings/"],
    ["an uppercase id", "/sailings/7C9E6679-7425-40DE-944B-E07FC1F90AE7"],
    ["an id partly uppercase", "/sailings/7c9e6679-7425-40de-944B-e07fc1f90ae7"],
    ["a version 1 id", "/sailings/7c9e6679-7425-10de-944b-e07fc1f90ae7"],
    ["a version 5 id", "/sailings/7c9e6679-7425-50de-944b-e07fc1f90ae7"],
    ["a variant of 7", "/sailings/7c9e6679-7425-40de-744b-e07fc1f90ae7"],
    ["a variant of c", "/sailings/7c9e6679-7425-40de-c44b-e07fc1f90ae7"],
    ["no hyphens", "/sailings/7c9e6679742540de944be07fc1f90ae7"],
    ["braces", "/sailings/{7c9e6679-7425-40de-944b-e07fc1f90ae7}"],
    ["a URN", "/sailings/urn:uuid:7c9e6679-7425-40de-944b-e07fc1f90ae7"],
    ["a short id", "/sailings/7c9e6679-7425-40de-944b-e07fc1f90ae"],
    ["a long id", "/sailings/7c9e6679-7425-40de-944b-e07fc1f90ae70"],
    ["a percent-encoded hyphen", "/sailings/7c9e6679%2D7425-40de-944b-e07fc1f90ae7"],
    ["a trailing slash", "/sailings/7c9e6679-7425-40de-944b-e07fc1f90ae7/"],
    ["an extra segment", "/sailings/7c9e6679-7425-40de-944b-e07fc1f90ae7/history"],
    ["a segment before the id", "/sailings/x/7c9e6679-7425-40de-944b-e07fc1f90ae7"],
    ["an uppercase route", "/Sailings/7c9e6679-7425-40de-944b-e07fc1f90ae7"],
  ])("shows Not found for a sailing with %s", (_why: string, pathname: string) => {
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
