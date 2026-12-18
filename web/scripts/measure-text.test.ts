import { describe, expect, it } from "vitest";

import { analyze, brief, type TextFrame, type TextNode } from "./measure-text.ts";

function node(
  id: number,
  text: string,
  font = "sans-serif",
  inView = true,
  drawn = true,
): TextNode {
  return { id, text, font, inView, drawn };
}

function frame(t: number, ...nodes: readonly TextNode[]): TextFrame {
  return { t, nodes };
}

describe("analyze", () => {
  it("finds nothing in a page drawn once", () => {
    const report = analyze([
      frame(100, node(1, "ItineraryWatch")),
      frame(200, node(1, "ItineraryWatch"), node(2, "Your watches")),
    ]);
    expect(report).toEqual({ replaced: [], fontChanges: [] });
  });

  it("finds a drawn text that is gone, with nothing in its place", () => {
    const report = analyze([
      frame(100, node(1, "Sign in"), node(2, "Footer")),
      frame(200, node(2, "Footer")),
    ]);
    expect(report.replaced).toEqual([{ before: "Sign in", after: null, t: 200 }]);
  });

  // D262: `.hidden-text` is for a screen reader, and not drawn, as the look check has it.
  it("does not count words in .hidden-text, which are not drawn", () => {
    const report = analyze([
      frame(100, node(1, "Loading your watches", "sans-serif", true, false), node(2, "Footer")),
      frame(200, node(2, "Footer")),
    ]);
    expect(report.replaced).toEqual([]);
  });

  it("finds a drawn text whose words changed, and the words that replaced it", () => {
    const report = analyze([frame(100, node(1, "Loading")), frame(200, node(1, "Your watches"))]);
    expect(report.replaced).toEqual([{ before: "Loading", after: "Your watches", t: 200 }]);
  });

  it("finds a text swapped for another node with other words", () => {
    const report = analyze([
      frame(100, node(1, "ItineraryWatch watches itinerary searches")),
      frame(200, node(2, "Your watches")),
    ]);
    expect(report.replaced).toHaveLength(1);
  });

  it("does not count a node made again with the same words", () => {
    const report = analyze([
      frame(100, node(1, "Privacy policy")),
      frame(200, node(2, "Privacy policy")),
    ]);
    expect(report.replaced).toEqual([]);
  });

  it("does not count a text that was never in the viewport, or that scrolled out of it", () => {
    const report = analyze([
      frame(100, node(1, "Below the fold", "sans-serif", false)),
      frame(200),
      frame(300, node(2, "Seen")),
      frame(400, node(2, "Seen", "sans-serif", false)),
      frame(500),
    ]);
    expect(report.replaced).toEqual([]);
  });

  it("finds a font family change on a drawn text, and not on a text that is not drawn", () => {
    const report = analyze([
      frame(100, node(1, "Hello", "system-ui"), node(2, "Below", "system-ui", false)),
      frame(200, node(1, "Hello", "Inter"), node(2, "Below", "Inter", false)),
    ]);
    expect(report.fontChanges).toEqual([{ text: "Hello", from: "system-ui", to: "Inter", t: 200 }]);
  });
});

describe("brief", () => {
  it("cuts a long text and leaves a short one", () => {
    expect(brief("short")).toBe("short");
    expect(brief("x".repeat(80))).toBe(`${"x".repeat(59)}…`);
  });
});
