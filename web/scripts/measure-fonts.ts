// The fonts Chrome drew a page's text in, and whether any drawn text changed font: the epic's "No
// font swap" (E0.12-T04-S02, D253). RFC 2119 keywords; the capitals are load-bearing.
//
// **The computed `font-family` cannot show a swap**: a face that arrives late draws under the same
// family (D253, found by E0.12-T02-S01's review). **This module reads what Chrome itself used**: the
// Chrome DevTools Protocol's `CSS.getPlatformFontsForNode`, asked of every text node, which names
// the fonts its laid-out glyphs were shaped with, a web font marked as such. `measure-font-reader.ts`
// takes the readings in the browser; this module reads them in Node, so that it is unit-tested.
//
// - **A reading** is every text node that is laid out and visible to Chrome (the protocol leaves
//   out text with `visibility: hidden` and text with no layout), less the words in `.hidden-text`,
//   which a screen reader reads and nobody sees (D262), and in `script`, `style`, `noscript` and
//   `template`.
// - **A swap** is a text node whose words stayed the same from one reading to the next while the
//   fonts its glyphs were drawn in changed. Changed words are not a swap: they are text replaced,
//   which `measure-text.ts` counts.

/** A node of `DOM.getDocument`'s tree, as far as this module reads it. */
export interface DomNode {
  readonly nodeId: number;
  readonly backendNodeId: number;
  readonly nodeType: number;
  readonly nodeName: string;
  readonly nodeValue: string;
  /** Names and values, one after the other, as the protocol gives them. */
  readonly attributes?: readonly string[];
  readonly children?: readonly DomNode[];
}

/** One font a text node's glyphs were drawn in, as `CSS.getPlatformFontsForNode` gives it. */
export interface PlatformFont {
  readonly familyName: string;
  readonly isCustomFont: boolean;
  readonly glyphCount: number;
}

/** A text node to read: its id for this reading, its id for its life, and its words. */
export interface TextOf {
  readonly nodeId: number;
  readonly node: number;
  readonly text: string;
}

/** One text node in a reading. */
export interface FontNode {
  /** Its `backendNodeId`, which stays the node's while it lives, across readings. */
  readonly node: number;
  /** Its words, with white space collapsed. */
  readonly text: string;
  /** The fonts its glyphs were drawn in, by `fontName`, sorted; none when it is not drawn. */
  readonly fonts: readonly string[];
}

/** Every drawn text node's fonts at one moment. */
export interface FontReading {
  /** Milliseconds from the navigation's start. */
  readonly t: number;
  readonly nodes: readonly FontNode[];
}

/** A drawn text whose font changed while its words did not. */
export interface FontSwap {
  readonly text: string;
  readonly from: readonly string[];
  readonly to: readonly string[];
  readonly t: number;
}

/** What one page's readings say, as a sample of `measure.ts` holds it. */
export interface PlatformFonts {
  /** How many readings were taken, the one at rest included. */
  readonly readings: number;
  /**
   * Whole milliseconds from the first contentful paint to the first reading, or `null` without one;
   * a little below 0 when the reading was timed before the paint's own time.
   */
  readonly firstLagMs: number | null;
  /** The fonts of the drawn text in the first reading. */
  readonly atFirst: readonly string[];
  /** The fonts of the drawn text at rest, in the last reading. */
  readonly atRest: readonly string[];
  readonly swaps: readonly FontSwap[];
}

/** The elements whose text is never drawn, by `nodeName`. */
const SKIPPED = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "HEAD"]);

/** Whether an element's `class` attribute holds `hidden-text`. */
function isHiddenText(attributes: readonly string[] | undefined): boolean {
  const list = attributes ?? [];
  for (let index = 0; index + 1 < list.length; index += 2) {
    if (list[index] === "class" && (list[index + 1] ?? "").split(/\s+/u).includes("hidden-text")) {
      return true;
    }
  }
  return false;
}

/** The text nodes under `root` whose words could be drawn, in document order. */
export function textNodesOf(root: DomNode): readonly TextOf[] {
  const found: TextOf[] = [];
  const visit = (node: DomNode): void => {
    if (node.nodeType === 3) {
      const text = node.nodeValue.replaceAll(/\s+/gu, " ").trim();
      if (text !== "") {
        found.push({ nodeId: node.nodeId, node: node.backendNodeId, text });
      }
      return;
    }
    if (SKIPPED.has(node.nodeName) || isHiddenText(node.attributes)) {
      return;
    }
    for (const child of node.children ?? []) {
      visit(child);
    }
  };
  visit(root);
  return found;
}

/** A font's name for the record: its family, and "(web)" when the page loaded it. */
export function fontName({ familyName, isCustomFont }: PlatformFont): string {
  return isCustomFont ? `${familyName} (web)` : familyName;
}

/** The names of `fonts` that drew at least one glyph, sorted and each once. */
export function fontsOf(fonts: readonly PlatformFont[]): readonly string[] {
  return [
    ...new Set(fonts.filter(({ glyphCount }) => glyphCount > 0).map((font) => fontName(font))),
  ].toSorted();
}

function same(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((name, index) => name === b[index]);
}

/**
 * The swaps in `readings`, taken in order: each text node, followed by its `node`, is compared with
 * its last reading in which it was drawn, and **its fonts changing while its words stayed the same
 * is a swap**. A reading in which it is not drawn (no fonts) is passed over.
 */
export function swapsOf(readings: readonly FontReading[]): readonly FontSwap[] {
  const last = new Map<number, FontNode>();
  const swaps: FontSwap[] = [];
  for (const { t, nodes } of readings) {
    for (const now of nodes) {
      if (now.fonts.length === 0) {
        continue;
      }
      const before = last.get(now.node);
      if (before?.text === now.text && !same(before.fonts, now.fonts)) {
        swaps.push({ text: now.text, from: before.fonts, to: now.fonts, t });
      }
      last.set(now.node, now);
    }
  }
  return swaps;
}

/** The fonts of every drawn text in `reading`, sorted and each once. */
export function fontsIn(reading: FontReading | undefined): readonly string[] {
  return [...new Set((reading?.nodes ?? []).flatMap(({ fonts }) => fonts))].toSorted();
}

/** What a page's `readings` say, its first contentful paint at `fcpMs`. */
export function platformFontsOf(
  readings: readonly FontReading[],
  fcpMs: number | null,
): PlatformFonts {
  const [first] = readings;
  return {
    readings: readings.length,
    // Whole milliseconds, and never `-0`: a reading may be timed a little before the paint's own
    // time, which Chrome gives the frame as it is shown.
    firstLagMs: first === undefined || fcpMs === null ? null : Math.round(first.t - fcpMs) + 0,
    atFirst: fontsIn(first),
    atRest: fontsIn(readings.at(-1)),
    swaps: swapsOf(readings),
  };
}
