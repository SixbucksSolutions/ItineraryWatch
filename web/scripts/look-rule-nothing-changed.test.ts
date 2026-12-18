import { describe, expect, it } from "vitest";

import type { PageSpec } from "./look.ts";
import { judge, rule } from "./look-rule-nothing-changed.ts";

const PAGE: PageSpec = { path: "/", signedIn: true, nav: [], rebuilt: true };
const PHONE = { width: 390, zoom: 1 } as const;

describe("nothing-changed", () => {
  it("passes 'Nothing changed' with its day, where no check failed or stopped", () => {
    const said = [{ text: "Nothing changed on 2028-12-01.", dated: true, doubt: false }];
    expect(judge(said, PAGE, PHONE)).toEqual([]);
  });

  it("finds 'Nothing changed' with no day", () => {
    expect(judge([{ text: "Nothing changed.", dated: false, doubt: false }], PAGE, PHONE)).toEqual([
      '"Nothing changed" with no day: "Nothing changed."',
    ]);
  });

  it("finds 'Nothing changed' where checks have stopped or a check failed", () => {
    const said = [{ text: "Nothing changed on 2028-12-01.", dated: true, doubt: true }];
    expect(judge(said, PAGE, PHONE)).toEqual([
      '"Nothing changed" where a check failed or checks have stopped: "Nothing changed on 2028-12-01."',
    ]);
  });

  it("has its own faults", () => {
    expect(Object.keys(rule.plants)).toEqual(["nothing-changed", "nothing-doubted"]);
  });
});
