import { describe, expect, it } from "vitest";

import {
  type DomNode,
  type FontNode,
  type FontReading,
  fontName,
  fontsIn,
  fontsOf,
  platformFontsOf,
  swapsOf,
  textNodesOf,
} from "./measure-fonts.ts";

let next = 0;

function element(
  nodeName: string,
  children: readonly DomNode[] = [],
  attributes: readonly string[] = [],
): DomNode {
  next += 1;
  return {
    nodeId: next,
    backendNodeId: 1000 + next,
    nodeType: 1,
    nodeName,
    nodeValue: "",
    attributes,
    children,
  };
}

function text(nodeValue: string): DomNode {
  next += 1;
  return { nodeId: next, backendNodeId: 1000 + next, nodeType: 3, nodeName: "#text", nodeValue };
}

const INTER = "Inter Variable (web)";
const SYSTEM = "DejaVu Sans";

function at(node: number, words: string, ...fonts: readonly string[]): FontNode {
  return { node, text: words, fonts };
}

function reading(t: number, ...nodes: readonly FontNode[]): FontReading {
  return { t, nodes };
}

describe("textNodesOf", () => {
  it("finds the text nodes with words, in document order, with white space collapsed", () => {
    const heading = text("  Your\n  watches ");
    const lead = text("Two of them");
    const root = element("#document", [
      element("HTML", [
        element("BODY", [element("H1", [heading]), text("   "), element("P", [lead])]),
      ]),
    ]);
    expect(textNodesOf(root)).toEqual([
      { nodeId: heading.nodeId, node: heading.backendNodeId, text: "Your watches" },
      { nodeId: lead.nodeId, node: lead.backendNodeId, text: "Two of them" },
    ]);
  });

  // D262: `.hidden-text` is for a screen reader, and not drawn, as `measure-text.ts` has it.
  it("leaves out scripts, styles, the head and words in .hidden-text", () => {
    const shown = text("Shown");
    const root = element("BODY", [
      element("HEAD", [element("TITLE", [text("A title")])]),
      element("SCRIPT", [text("let a = 1;")]),
      element("STYLE", [text("p { color: red }")]),
      element("NOSCRIPT", [text("Turn on scripts")]),
      element("P", [text("Loading your watches")], ["role", "status", "class", "x hidden-text"]),
      element("P", [shown], ["class", "lead"]),
    ]);
    expect(textNodesOf(root).map(({ text: words }) => words)).toEqual(["Shown"]);
  });
});

describe("fontsOf", () => {
  it("names a web font as such, leaves out a font that drew no glyph, and sorts them once each", () => {
    expect(
      fontsOf([
        { familyName: "Inter Variable", isCustomFont: true, glyphCount: 12 },
        { familyName: "DejaVu Sans", isCustomFont: false, glyphCount: 1 },
        { familyName: "Inter Variable", isCustomFont: true, glyphCount: 3 },
        { familyName: "Noto Emoji", isCustomFont: false, glyphCount: 0 },
      ]),
    ).toEqual(["DejaVu Sans", INTER]);
  });

  it("names a system font by its family alone", () => {
    expect(fontName({ familyName: SYSTEM, isCustomFont: false, glyphCount: 4 })).toBe(SYSTEM);
  });
});

describe("swapsOf", () => {
  it("finds nothing in a page drawn once in one font", () => {
    expect(
      swapsOf([
        reading(100, at(1, "ItineraryWatch", INTER)),
        reading(200, at(1, "ItineraryWatch", INTER), at(2, "Your watches", INTER)),
      ]),
    ).toEqual([]);
  });

  // The planted case of E0.12-T04-S02: a web font 800ms late, with `font-display: swap`.
  it("finds text drawn in the system's font and then in the web font, its words the same", () => {
    expect(
      swapsOf([
        reading(20, at(1, "A heading", SYSTEM), at(2, "Some words", SYSTEM)),
        reading(420, at(1, "A heading", SYSTEM), at(2, "Some words", SYSTEM)),
        reading(840, at(1, "A heading", INTER), at(2, "Some words", INTER)),
      ]),
    ).toEqual([
      { text: "A heading", from: [SYSTEM], to: [INTER], t: 840 },
      { text: "Some words", from: [SYSTEM], to: [INTER], t: 840 },
    ]);
  });

  // `font-display: optional` with the font late: drawn in the system's font, and never swapped.
  it("finds nothing in a page drawn in the system's font to the end", () => {
    expect(
      swapsOf([reading(20, at(1, "A heading", SYSTEM)), reading(2000, at(1, "A heading", SYSTEM))]),
    ).toEqual([]);
  });

  it("does not count changed words as a swap: that is text replaced", () => {
    expect(
      swapsOf([reading(20, at(1, "Loading", SYSTEM)), reading(900, at(1, "Your watches", INTER))]),
    ).toEqual([]);
  });

  it("does not count a node made again with other fonts, since it is another node", () => {
    expect(
      swapsOf([reading(20, at(1, "Settings", SYSTEM)), reading(900, at(2, "Settings", INTER))]),
    ).toEqual([]);
  });

  it("passes over a reading in which the node is not drawn, and compares with the last drawn", () => {
    expect(
      swapsOf([
        reading(20, at(1, "Settings", SYSTEM)),
        reading(120, at(1, "Settings")),
        reading(220, at(1, "Settings", INTER)),
      ]),
    ).toEqual([{ text: "Settings", from: [SYSTEM], to: [INTER], t: 220 }]);
  });
});

describe("platformFontsOf", () => {
  it("gives the fonts at the first reading and at rest, the swaps, and the first one's lag", () => {
    const fonts = platformFontsOf(
      [
        reading(130, at(1, "A heading", SYSTEM)),
        reading(900, at(1, "A heading", INTER), at(2, "More", INTER)),
      ],
      111.6,
    );
    expect(fonts).toEqual({
      readings: 2,
      firstLagMs: 18,
      atFirst: [SYSTEM],
      atRest: [INTER],
      swaps: [{ text: "A heading", from: [SYSTEM], to: [INTER], t: 900 }],
    });
  });

  // `toBe` compares with `Object.is`, so it tells 0 from -0.
  it("gives the lag in whole milliseconds, and 0, never -0, for a reading just before the paint", () => {
    expect(platformFontsOf([reading(100.2, at(1, "A", INTER))], 100.4).firstLagMs).toBe(0);
  });

  it("gives no lag without a first contentful paint, and no fonts without a reading", () => {
    expect(platformFontsOf([], null)).toEqual({
      readings: 0,
      firstLagMs: null,
      atFirst: [],
      atRest: [],
      swaps: [],
    });
    expect(fontsIn(reading(5))).toEqual([]);
  });
});
