// The detector of text drawn and then replaced (E0.12-T02-S01, D246; the epic's "nothing drawn is
// replaced by other words", the mock's ruling 7). RFC 2119 keywords; the capitals are load-bearing.
//
// The page's recorder (`measure-page.ts`) snapshots the text it draws on each animation frame
// whose snapshot differs from the one before. **This module reads those snapshots in Node**, so
// that the diffing is unit-tested:
//
// - **A text is replaced** when a text node that was drawn in the viewport is gone, or holds other
//   words, in a later snapshot, and **no node of that snapshot holds the old words**: a node the
//   page made again with the same words is not a replacement, since nothing the reader read changed.
// - **A font change** is a drawn text node whose computed `font-family` changed.

/** One text node in a snapshot. */
export interface TextNode {
  /** The page's own number for the node, kept while the node lives. */
  readonly id: number;
  /** Its words, with white space collapsed. */
  readonly text: string;
  /** Its parent's computed `font-family`. */
  readonly font: string;
  /** Whether it is in the viewport. */
  readonly inView: boolean;
  /**
   * Whether it is drawn: not inside `.hidden-text`, words for a screen reader that nobody sees
   * (D262), which are never counted as replaced.
   */
  readonly drawn: boolean;
}

/** The rendered text nodes at one animation frame. */
export interface TextFrame {
  /** Milliseconds from the navigation's start. */
  readonly t: number;
  readonly nodes: readonly TextNode[];
}

/** A text that was drawn and then replaced. */
export interface Replaced {
  readonly before: string;
  /** The words that took its place, or `null` when the node went with nothing in its place. */
  readonly after: string | null;
  readonly t: number;
}

/** A drawn text whose font family changed. */
export interface FontChange {
  readonly text: string;
  readonly from: string;
  readonly to: string;
  readonly t: number;
}

/** What the detector found. */
export interface TextReport {
  readonly replaced: readonly Replaced[];
  readonly fontChanges: readonly FontChange[];
}

/** Read `frames`, in the order they were taken. */
export function analyze(frames: readonly TextFrame[]): TextReport {
  const drawn = new Map<number, TextNode>();
  const replaced: Replaced[] = [];
  const fontChanges: FontChange[] = [];
  for (const { t, nodes: all } of frames) {
    const nodes = all.filter(({ drawn: shown }) => shown);
    const frame = { t, nodes };
    const current = new Map(frame.nodes.map((node) => [node.id, node]));
    const words = new Set(frame.nodes.filter(({ inView }) => inView).map(({ text }) => text));
    for (const [id, before] of drawn) {
      const now = current.get(id);
      if (now?.text === before.text) {
        if (now.font !== before.font) {
          fontChanges.push({ text: before.text, from: before.font, to: now.font, t: frame.t });
        }
      } else if (!words.has(before.text)) {
        replaced.push({ before: before.text, after: now?.text ?? null, t: frame.t });
      }
      if (now?.inView === true) {
        drawn.set(id, now);
      } else {
        drawn.delete(id);
      }
    }
    for (const node of frame.nodes) {
      if (node.inView && !drawn.has(node.id)) {
        drawn.set(node.id, node);
      }
    }
  }
  return { replaced, fontChanges };
}

/** A text cut to `limit` characters for the record, with an ellipsis when it was cut. */
export function brief(text: string, limit = 60): string {
  return text.length <= limit ? text : `${text.slice(0, limit - 1)}…`;
}
