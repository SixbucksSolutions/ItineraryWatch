import { readdirSync } from "node:fs";

import { describe, expect, it } from "vitest";

import type { PageSpec, Size } from "./look.ts";
import { FIXTURES } from "./look-fixtures.ts";
import { PLANTS } from "./look-plant.ts";
import { type InPage, ruleOf } from "./look-rule.ts";
import { RULES } from "./look-rules.ts";

const PAGE: PageSpec = { path: "/", signedIn: false, nav: [], rebuilt: true };
const PHONE: Size = { width: 390, zoom: 1 };

/** The names of the modules `look-<kind>-<name>.ts` in this folder, not their tests. */
function modulesOf(kind: "rule" | "fixture"): string[] {
  const pattern = new RegExp(`^look-${kind}-(?<name>[a-z0-9-]+)\\.ts$`, "u");
  return readdirSync(import.meta.dirname)
    .map((file) => pattern.exec(file)?.groups?.["name"])
    .filter((name) => name !== undefined);
}

/** Playwright's `evaluate`, as a test has it: the function run here. */
const evaluate: InPage = (inPage) => Promise.resolve(inPage());

describe("ruleOf", () => {
  const rule = ruleOf({
    name: "toy",
    measure: () => 2,
    judge: (count, page, size) => (count > 1 ? [`${count} on ${page.path} at ${size.width}`] : []),
    plants: {
      "toy-fault": () => {
        throw new Error("Not planted here.");
      },
    },
  });

  it("measures through the page's evaluate and judges what it read", async () => {
    await expect(rule.check(evaluate, PAGE, PHONE)).resolves.toStrictEqual(["2 on / at 390"]);
  });

  it("keeps the rule's name and faults", () => {
    expect(rule.name).toBe("toy");
    expect(Object.keys(rule.plants)).toStrictEqual(["toy-fault"]);
  });
});

describe("RULES", () => {
  const names = RULES.map((rule) => rule.name);

  it("registers every look-rule module, by its own name, in the order of the names", () => {
    expect(names).toStrictEqual(modulesOf("rule").toSorted());
  });

  it("gives each rule at least one fault, none of whose names another holds", () => {
    const faults = RULES.flatMap((rule) => Object.keys(rule.plants));
    expect(RULES.filter((rule) => Object.keys(rule.plants).length === 0)).toStrictEqual([]);
    expect(new Set([...faults, ...PLANTS]).size).toBe(faults.length + PLANTS.length);
  });
});

describe("FIXTURES", () => {
  it("registers every look-fixture module", () => {
    expect(FIXTURES).toHaveLength(modulesOf("fixture").length);
  });
});
