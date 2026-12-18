import { describe, expect, it } from "vitest";

import { judge, rule } from "./look-rule-select-text.ts";

describe("select-text", () => {
  it("passes a select whose chosen text fits its room, or fills it exactly", () => {
    expect(judge([])).toStrictEqual([]);
    expect(judge([{ text: "Lisbon", width: 60, room: 200 }])).toStrictEqual([]);
    expect(judge([{ text: "Lisbon", width: 200, room: 200 }])).toStrictEqual([]);
  });

  it("names each select whose chosen text is wider than its room", () => {
    expect(
      judge([
        { text: "Lisbon", width: 60, room: 200 },
        { text: "Buenos Aires, Argentina", width: 201, room: 200 },
        { text: "Port-of-Spain", width: 300, room: 100 },
      ]),
    ).toStrictEqual([
      `A select's chosen text is cut off: "Buenos Aires, Argentina"`,
      `A select's chosen text is cut off: "Port-of-Spain"`,
    ]);
  });

  it("is named for its module, and has a fault of its own", () => {
    expect(rule.name).toBe("select-text");
    expect(Object.keys(rule.plants)).toStrictEqual(["select-cut"]);
  });
});
