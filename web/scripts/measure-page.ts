/// <reference lib="dom" />
// The recorder `measure.ts` puts in every page before the page's own scripts run (E0.12-T02-S01,
// D246). RFC 2119 keywords; the capitals are load-bearing.
//
// `installRecorder` is passed to Playwright's `addInitScript`, which sends its source to the
// browser: **it MUST be self-contained**, using nothing declared outside it. It records, from the
// start of the document, the layout shifts, the largest contentful paint, the first contentful
// paint, and the text the page draws on each animation frame (read by `measure-text.ts`). **It
// changes nothing on the page**: it observes, and writes one `sessionStorage` key as the page is
// left, so that the next page of the walk can report how much the page it left had shifted by
// then, which is "Cumulative Layout Shift through going to another page".
import type { TextFrame } from "./measure-text.ts";

/** One layout shift. */
export interface Shift {
  readonly value: number;
  readonly t: number;
  /** Whether it followed the reader's input, which the metric leaves out. */
  readonly input: boolean;
  /** The elements that moved, by tag and class. */
  readonly sources: readonly string[];
}

/** What the recorder holds for the page, read by `Recorder.read`. */
export interface Reading {
  readonly frames: readonly TextFrame[];
  readonly shifts: readonly Shift[];
  /** The largest contentful paint so far, or `null`. */
  readonly lcp: { readonly t: number; readonly size: number; readonly element: string } | null;
  /** The first contentful paint, or `null`. */
  readonly fcp: number | null;
  /** The families of the web fonts that finished loading. */
  readonly fonts: readonly string[];
  /** The previous page's total shift as it was left, or `null` on a first load. */
  readonly previous: { readonly shift: number; readonly path: string } | null;
  /** Milliseconds from the navigation's start when it was read. */
  readonly now: number;
}

/** The fields of a `layout-shift` entry this recorder reads. */
interface ShiftEntry extends PerformanceEntry {
  readonly value: number;
  readonly hadRecentInput: boolean;
  readonly sources?: readonly { readonly node: Node | null }[];
}

/** The fields of a `largest-contentful-paint` entry this recorder reads. */
interface PaintEntry extends PerformanceEntry {
  readonly size: number;
  readonly element: Element | null;
}

/** The recorder's own handle on `window`. */
export interface Recorder {
  readonly read: () => Reading;
  readonly stop: () => void;
}

/** The expression that reads the recorder in the page. */
export const READ_EXPRESSION = "window.__itinerarywatchMeasure.read()";

/** The expression that stops the recorder's frame loop. */
export const STOP_EXPRESSION = "window.__itinerarywatchMeasure.stop()";

/** The `sessionStorage` key the page's last shift total is left under. */
export const PREVIOUS_KEY = "__itinerarywatchMeasurePrevious";

// oxlint-disable-next-line max-lines-per-function -- Self-contained: it is sent to the browser whole.
export function installRecorder(previousKey: string): void {
  const shifts: Shift[] = [];
  const frames: TextFrame[] = [];
  let lcp: Reading["lcp"] = null;
  let fcp: number | null = null;
  let stopped = false;
  let previous: Reading["previous"] = null;
  try {
    const stored = globalThis.sessionStorage.getItem(previousKey);
    globalThis.sessionStorage.removeItem(previousKey);
    previous = stored === null ? null : (JSON.parse(stored) as Reading["previous"]);
  } catch {
    previous = null;
  }
  const label = (element: Element | null): string => {
    if (element === null) {
      return "";
    }
    const classes = element.getAttribute("class");
    return `${element.tagName.toLowerCase()}${classes === null || classes === "" ? "" : `.${classes}`}`;
  };

  const observe = (type: string, onEntries: (entries: PerformanceEntryList) => void): void => {
    try {
      new PerformanceObserver((list) => {
        onEntries(list.getEntries());
      }).observe({ type, buffered: true });
    } catch {
      // The browser does not offer this entry type.
    }
  };
  observe("layout-shift", (entries) => {
    for (const entry of entries as unknown as readonly ShiftEntry[]) {
      shifts.push({
        value: entry.value,
        t: entry.startTime,
        input: entry.hadRecentInput,
        sources: (entry.sources ?? []).map(({ node }) =>
          node instanceof Element ? label(node) : (node?.nodeName ?? ""),
        ),
      });
    }
  });
  observe("largest-contentful-paint", (entries) => {
    for (const entry of entries as unknown as readonly PaintEntry[]) {
      lcp = { t: entry.startTime, size: entry.size, element: label(entry.element) };
    }
  });
  observe("paint", (entries) => {
    for (const entry of entries) {
      if (entry.name === "first-contentful-paint") {
        fcp = entry.startTime;
      }
    }
  });

  const range = document.createRange();
  const ids = new WeakMap<Node, number>();
  let nextId = 0;
  let last = "";
  const snapshot = (): void => {
    const root = document.body ?? document.documentElement;
    const nodes: TextFrame["nodes"][number][] = [];
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const fonts = new Map<Element, string>();
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const text = (node.nodeValue ?? "").replaceAll(/\s+/gu, " ").trim();
      const parent = node.parentElement;
      if (
        text === "" ||
        parent === null ||
        ["SCRIPT", "STYLE", "NOSCRIPT"].includes(parent.tagName)
      ) {
        continue;
      }
      if (!parent.checkVisibility({ opacityProperty: true, visibilityProperty: true })) {
        continue;
      }
      range.selectNodeContents(node);
      const box = range.getBoundingClientRect();
      if (box.width === 0 || box.height === 0) {
        continue;
      }
      let id = ids.get(node);
      if (id === undefined) {
        nextId += 1;
        id = nextId;
        ids.set(node, id);
      }
      let font = fonts.get(parent);
      if (font === undefined) {
        font = getComputedStyle(parent).fontFamily;
        fonts.set(parent, font);
      }
      const inView =
        box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;
      // Words in `.hidden-text` are for a screen reader, and not drawn (D262), as `look-measure.ts`
      // has it.
      const drawn = parent.closest(".hidden-text") === null;
      nodes.push({ id, text, font, inView, drawn });
    }
    const key = JSON.stringify(nodes);
    if (key !== last) {
      last = key;
      frames.push({ t: performance.now(), nodes });
    }
  };
  const loop = (): void => {
    if (stopped) {
      return;
    }
    snapshot();
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);

  addEventListener("pagehide", () => {
    try {
      const shift = shifts.filter(({ input }) => !input).reduce((sum, { value }) => sum + value, 0);
      globalThis.sessionStorage.setItem(
        previousKey,
        JSON.stringify({ shift, path: location.pathname }),
      );
    } catch {
      // No storage: the next page reports no previous page.
    }
  });

  const recorder: Recorder = {
    read: () => ({
      frames,
      shifts,
      lcp,
      fcp,
      fonts: [...document.fonts]
        .filter(({ status }) => status === "loaded")
        .map(({ family }) => family),
      previous,
      now: performance.now(),
    }),
    stop: () => {
      stopped = true;
    },
  };
  Object.defineProperty(globalThis, "__itinerarywatchMeasure", { value: recorder });
}
