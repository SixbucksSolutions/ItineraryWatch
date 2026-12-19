// Takes `measure-fonts.ts`' readings in the browser, through the Chrome DevTools Protocol
// (E0.12-T04-S02, D253). RFC 2119 keywords; the capitals are load-bearing.
//
// - **The first reading is asked for when Chrome reports the page's first contentful paint**
//   (`Page.lifecycleEvent`, `firstContentfulPaint`), and **one more every `INTERVAL_MS`** until the
//   page is read, so that text drawn after the first paint is read too; **the last is taken at
//   rest**, once the network is quiet. A reading is each text node's
//   `CSS.getPlatformFontsForNode`, read from the layout Chrome last made, which the protocol does
//   not bring up to date first.
// - **How near the first paint the first reading is** is kept with the sample (`firstLagMs`): the
//   time from the paint to the reading's own `performance.now()`. The first paint of a page whose
//   web font arrives late MAY be read a frame or two after it; a swap needs the font to arrive, which
//   takes at least a round trip.
// - **A new document drops the readings of the one before** (`init`), so that each page of a walk
//   has its own.
import type { CDPSession } from "playwright-core";

import { type FontReading, fontsOf, textNodesOf } from "./measure-fonts.ts";
import { sleep } from "./measure-network.ts";

/** Milliseconds between two readings, from the first paint until the page is read. */
export const INTERVAL_MS = 100;

/** Follows one tab's documents and reads the fonts each one's drawn text uses. */
export class FontReader {
  readonly #cdp: CDPSession;
  #mainFrame = "";
  /** Counts the tab's documents, so that a reading begun on one is not kept for the next. */
  #document = 0;
  #readings: FontReading[] = [];
  /** Whether the readings every `INTERVAL_MS` go on. */
  #reading = false;
  #polling: Promise<void> | null = null;

  private constructor(cdp: CDPSession) {
    this.#cdp = cdp;
  }

  /** Starts following `cdp`'s tab; it is called before the tab's first navigation. */
  public static async attach(cdp: CDPSession): Promise<FontReader> {
    const reader = new FontReader(cdp);
    await cdp.send("DOM.enable");
    await cdp.send("CSS.enable");
    await cdp.send("Page.enable");
    await cdp.send("Page.setLifecycleEventsEnabled", { enabled: true });
    const { frameTree } = await cdp.send("Page.getFrameTree");
    reader.#mainFrame = frameTree.frame.id;
    cdp.on("Page.frameNavigated", ({ frame }) => {
      if (frame.parentId === undefined) {
        reader.#mainFrame = frame.id;
      }
    });
    cdp.on("Page.lifecycleEvent", ({ frameId, name }) => {
      if (frameId !== reader.#mainFrame) {
        return;
      }
      if (name === "init") {
        reader.#document += 1;
        reader.#readings = [];
        reader.#reading = false;
        reader.#polling = null;
      } else if (name === "firstContentfulPaint" && reader.#polling === null) {
        reader.#reading = true;
        reader.#polling = reader.#poll(reader.#document);
      }
    });
    return reader;
  }

  /** Reads every `INTERVAL_MS` while `document` is the tab's and the page is not yet read. */
  async #poll(document: number): Promise<void> {
    while (document === this.#document && this.#reading) {
      await this.#keep(document);
      await sleep(INTERVAL_MS);
    }
  }

  /**
   * Takes one reading and keeps it if `document` is still the tab's. **A reading that fails ends the
   * readings every `INTERVAL_MS`**: the document went while it was read, and the next document's
   * readings start afresh at its first paint, or the tab was closed, and nothing is left to read.
   */
  async #keep(document: number): Promise<void> {
    try {
      const reading = await this.#read();
      if (document === this.#document) {
        this.#readings.push(reading);
      }
    } catch {
      if (document === this.#document) {
        this.#reading = false;
      }
    }
  }

  async #read(): Promise<FontReading> {
    const [{ root }, { result }] = await Promise.all([
      this.#cdp.send("DOM.getDocument", { depth: -1 }),
      this.#cdp.send("Runtime.evaluate", { expression: "performance.now()", returnByValue: true }),
    ]);
    const texts = textNodesOf(root);
    const fonts = await Promise.all(
      texts.map(async ({ nodeId }) => {
        try {
          const answer = await this.#cdp.send("CSS.getPlatformFontsForNode", { nodeId });
          return fontsOf(answer.fonts);
        } catch {
          return [];
        }
      }),
    );
    return {
      t: Number(result.value),
      nodes: texts.map(({ node, text }, index) => ({ node, text, fonts: fonts[index] ?? [] })),
    };
  }

  /**
   * The page's readings, the last taken now, at rest: it stops the readings every `INTERVAL_MS`
   * first. **A page with no reading at rest has no font to report, and fails the run.**
   */
  public async atRest(): Promise<readonly FontReading[]> {
    const polling = this.#polling;
    const document = this.#document;
    this.#reading = false;
    await polling;
    await this.#keep(document);
    if (this.#readings.length === 0) {
      throw new Error("The page's fonts could not be read.");
    }
    return this.#readings;
  }
}
