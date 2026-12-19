import { describe, expect, it } from "vitest";

import { isPageId, onlyPages, signedInTrails } from "./measure-plan.ts";

describe("onlyPages", () => {
  const trails = onlyPages(signedInTrails(), ["new", "change"]);
  const recorded = trails.flatMap(({ steps }) =>
    steps.filter(({ record }) => record).map(({ page }) => page),
  );

  it("records the pages asked for alone, cold and warm", () => {
    expect(recorded.toSorted()).toStrictEqual(["change", "change", "new", "new"]);
  });

  it("walks every step of the warm walk, so each warm visit comes as in the whole walk", () => {
    const [walk] = trails;
    const [whole] = signedInTrails();
    expect(walk?.steps.map(({ page }) => page)).toStrictEqual(whole?.steps.map(({ page }) => page));
  });

  it("drops the cold trails of every other page", () => {
    expect(trails).toHaveLength(3);
  });
});

describe("isPageId", () => {
  it("knows the walk's pages and no others", () => {
    expect(isPageId("change")).toBe(true);
    expect(isPageId("toString")).toBe(false);
  });
});
