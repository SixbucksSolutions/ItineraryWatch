import { describe, expect, it } from "vitest";

import type { PageName } from "./router.ts";
import { waitsForSession } from "./shell.ts";

describe("waitsForSession", () => {
  it("draws the privacy policy and 'Not found' at once, which do not depend on the session", () => {
    expect(waitsForSession("privacy")).toBe(false);
    expect(waitsForSession("notFound")).toBe(false);
  });

  it("makes every other page wait for the session", () => {
    const pages: readonly PageName[] = [
      "home",
      "settings",
      "sailing",
      "admin",
      "watchNew",
      "watch",
      "watchChange",
    ];
    expect(pages.filter((page) => !waitsForSession(page))).toEqual([]);
  });
});
