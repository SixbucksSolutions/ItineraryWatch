import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  contrast,
  failures,
  LEAST,
  luminance,
  PAIRS,
  type Pair,
  type Scheme,
  tokensOf,
} from "./tokens.ts";

const CSS = readFileSync(new URL("app.css", import.meta.url), "utf8");
const TOKENS = tokensOf(CSS);
const SCHEMES: readonly Scheme[] = ["light", "dark"];

// The mock's "Tokens" table (its notes.md), the specification: each token's value in light and in
// dark.
const TABLE: Readonly<Record<string, readonly [string, string]>> = {
  page: ["#ffffff", "#0f151c"],
  quiet: ["#f1f4f8", "#1a232d"],
  ink: ["#101820", "#f1f4f7"],
  soft: ["#3d4854", "#bec8d2"],
  link: ["#0b3f8c", "#a9ccff"],
  "on-link": ["#ffffff", "#0b1c33"],
  mark: ["#ffd740", "#ffd740"],
  "on-mark": ["#101820", "#101820"],
  marked: ["#fff6d1", "#332b0a"],
  bad: ["#8c1515", "#ffb3aa"],
  "on-bad": ["#ffffff", "#3a0704"],
  good: ["#0a4f30", "#95dfb5"],
  acting: ["#00504f", "#7cdcd2"],
  "on-acting": ["#ffffff", "#06201f"],
  edge: ["#5d6a77", "#8796a5"],
};

// The table's last column, "Lowest ratio measured as used", each with the pair that gives it.
const LOWEST: readonly (readonly [Scheme, string, string, number])[] = [
  ["light", "ink", "quiet", 16.22],
  ["dark", "ink", "marked", 12.76],
  ["light", "soft", "page", 9.32],
  ["dark", "soft", "page", 10.82],
  ["light", "link", "marked", 9.2],
  ["dark", "link", "marked", 8.57],
  ["light", "on-link", "link", 9.98],
  ["dark", "on-link", "link", 10.4],
  ["light", "on-mark", "mark", 12.82],
  ["dark", "on-mark", "mark", 12.82],
  ["light", "ink", "marked", 16.49],
  ["dark", "ink", "marked", 12.76],
  ["light", "bad", "quiet", 8.52],
  ["dark", "bad", "quiet", 9.29],
  ["light", "on-bad", "bad", 9.4],
  ["dark", "on-bad", "bad", 10.13],
  ["light", "good", "quiet", 8.76],
  ["dark", "good", "quiet", 10.21],
  ["light", "on-acting", "acting", 9.29],
  ["dark", "on-acting", "acting", 10.55],
  ["light", "edge", "quiet", 5.02],
  ["dark", "edge", "quiet", 5.25],
];

describe("the stylesheet's tokens", () => {
  it.each(Object.entries(TABLE))(
    "hold the mock's value for --%s, light and dark",
    (name, values) => {
      expect([TOKENS.light[name], TOKENS.dark[name]]).toEqual(values);
    },
  );

  it.each(LOWEST)(
    "give the mock's measured ratio in %s for %s on %s, %d",
    (scheme, fore, back, ratio) => {
      const tokens = TOKENS[scheme];
      expect([tokens[fore], tokens[back]]).toEqual([expect.any(String), expect.any(String)]);
      expect(contrast(String(tokens[fore]), String(tokens[back]))).toBeCloseTo(ratio, 2);
    },
  );

  it("set the same tokens in light and in dark", () => {
    expect(Object.keys(TOKENS.dark).toSorted()).toEqual(Object.keys(TOKENS.light).toSorted());
  });

  it.each(SCHEMES)("keep every pair at its WCAG ratio, in %s", (scheme) => {
    expect(failures(scheme, TOKENS[scheme])).toEqual([]);
  });

  it("hold text to 7:1, large text to 4.5:1, and an edge to 3:1", () => {
    expect(LEAST).toEqual({ text: 7, large: 4.5, edge: 3 });
    expect(PAIRS.filter((pair) => pair.use === "text").length).toBeGreaterThan(15);
  });

  it("name only tokens the stylesheet sets", () => {
    const names = Object.keys(TOKENS.light);
    const named = new Set(PAIRS.flatMap((pair) => [pair.fore, pair.back]));
    expect([...named].filter((name) => !names.includes(name))).toEqual([]);
  });
});

describe("failures", () => {
  const text: Pair = { fore: "a", back: "b", use: "text", where: "Text" };
  const large: Pair = { ...text, use: "large" };
  const edge: Pair = { ...text, use: "edge" };

  it("refuses text under 7:1, and passes it at 7:1", () => {
    // #595959 on white is 7.00:1, and #5a5a5a 6.94:1.
    expect(failures("light", { a: "#595959", b: "#ffffff" }, [text])).toEqual([]);
    expect(failures("light", { a: "#5a5a5a", b: "#ffffff" }, [text])).toEqual([
      { scheme: "light", pair: text, ratio: contrast("#5a5a5a", "#ffffff") },
    ]);
  });

  it("refuses large text under 4.5:1, and an edge under 3:1", () => {
    // #767676 on white is 4.54:1, #777777 4.48:1; #949494 3.03:1, #959595 2.99:1.
    expect(failures("dark", { a: "#767676", b: "#ffffff" }, [large])).toEqual([]);
    expect(failures("dark", { a: "#777777", b: "#ffffff" }, [large])).toHaveLength(1);
    expect(failures("dark", { a: "#949494", b: "#ffffff" }, [edge])).toEqual([]);
    expect(failures("dark", { a: "#959595", b: "#ffffff" }, [edge])).toHaveLength(1);
  });

  it("refuses a pair that names a token the scheme lacks", () => {
    expect(failures("light", { a: "#000000" }, [text])).toEqual([
      { scheme: "light", pair: text, ratio: null },
    ]);
  });

  it("finds a planted fault in the stylesheet's own tokens", () => {
    const planted = tokensOf(CSS.replace("--soft: #3d4854;", "--soft: #6b7682;"));
    expect(failures("light", planted.light).map((failure) => failure.pair.fore)).toContain("soft");
  });
});

describe("contrast", () => {
  it("is 21 for black on white, either way round, and 1 for a color on itself", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 10);
    expect(contrast("#ffffff", "#000000")).toBeCloseTo(21, 10);
    expect(contrast("#0b3f8c", "#0b3f8c")).toBe(1);
  });

  it("reads luminance as WCAG does, with its linear part below 0.04045", () => {
    expect(luminance("#ffffff")).toBe(1);
    expect(luminance("#000000")).toBe(0);
    expect(luminance("#0a0a0a")).toBeCloseTo(10 / 255 / 12.92, 12);
  });

  it("refuses a color that is not six hex digits", () => {
    expect(() => luminance("#fff")).toThrow("#fff");
    expect(() => luminance("red")).toThrow("red");
  });
});

describe("tokensOf", () => {
  it("refuses a stylesheet with no dark tokens", () => {
    expect(() => tokensOf(":root { color-scheme: light; --ink: #000000; }")).toThrow("tokens");
  });
});
