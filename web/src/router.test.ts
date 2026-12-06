import { describe, expect, it } from "vitest";

import { resolve } from "./router.ts";

describe("resolve", () => {
  it("shows the home page at /", () => {
    expect(resolve("/")).toEqual({ page: "home", params: {} });
  });

  it.each(["", "/watches", "/index.html", "//", "/ ", "/%E0%A4%A", "/privacy", "/HOME"])(
    "shows Not found at %j",
    (pathname) => {
      expect(resolve(pathname)).toEqual({ page: "notFound", params: {} });
    },
  );
});
