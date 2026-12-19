// The look check's rules (E0.12-T02-S02): what `look-measure.ts` measures in a page, and what each
// measurement MUST be, from the epic's "Rules for every story" and the mock's check. RFC 2119
// keywords; the capitals are load-bearing. `look-check.ts` runs it; `look.test.ts` tests it.
//
// - **Contrast**: every text MUST keep 7:1 against what is behind it, or 4.5:1 if it is large text,
//   WCAG's 24px, or 18.66px at a weight of 700 or more (WCAG 2.2's 1.4.6, AAA).
// - **Sizes**: the page's body text MUST be the size the design gives each width, 20px on a phone,
//   22px from 60rem of room and 24.75px at 2560 pixels, twice that at 200% text; and nothing read MAY
//   be under 18px, or 21px at 2560 (D210).
// - **Targets**: a button or a field MUST be at least 56px tall, and a link or a fold's summary 48px,
//   each in proportion to the root's size, at 200% text and past 2275 pixels, and at least 47.5px
//   wide, as the mock's check has it; and MUST be one
//   box, not broken across lines, and what a finger lands on MUST be the target itself. **A link
//   inside a sentence of body text is exempt from the size alone** (D256, WCAG 2.5.5's exception
//   for inline targets), on every page and never by a page's flag: a link whose line holds other
//   words of the same block. A link that stands alone, a button and a field are never exempt.
// - **Overflow**: nothing MAY reach past the window's right edge, and no word MAY be broken.
// - **Words**: each line a person reads MUST start with a capital, a digit or an address (AGENTS.md).
// - **The shell**: one `h1`, except in a loading state whose heading is not known yet, which draws
//   its title as a shape (`.bone.title`) and no `h1` (the architect, 2026-12-18); the header's links exactly as the page's session gives them, which
//   never hold "Sign out" (it is on `/settings` alone, D250); the wordmark and the footer's link on
//   the column's left edge, and the header's last item on its right edge on a wide screen; the skip
//   link shown when it has the focus.
// - **The Content Security Policy**: a page MUST NOT break it, nor throw.

/** A color as the browser draws it: red, green, blue from 0 to 255, and alpha from 0 to 255. */
export type Rgba = readonly [number, number, number, number];

/** A run of text, its size and weight, and its color and the opaque color behind it. */
export interface TextSample {
  readonly text: string;
  readonly size: number;
  readonly weight: number;
  readonly fore: Rgba;
  readonly back: Rgba;
}

/** What a target is: a button or a field, or a link or a fold's summary. */
export type TargetKind = "control" | "link";

/** A link, a button, a field or a summary, as a finger meets it. */
export interface TargetSample {
  readonly name: string;
  readonly kind: TargetKind;
  readonly width: number;
  readonly height: number;
  /** How many boxes it is drawn in: more than 1 is a link broken across lines. */
  readonly pieces: number;
  /** What a finger lands on instead of the target, at the middle or near an end; `null` if none. */
  readonly covered: string | null;
  /** Whether it is in `main`, the page, rather than in the shell around it. */
  readonly inMain: boolean;
  /**
   * Whether it is a link inside a sentence (D256): drawn inline, with other words of its block on
   * one of its lines. Such a link is exempt from the target's size, and from nothing else.
   */
  readonly inSentence: boolean;
}

/** Everything `look-measure.ts` measures in one page at one size. */
export interface Measurement {
  /** The root's font size, in px: the design's scale. */
  readonly root: number;
  /** `main`'s font size, in px: the page's body text. */
  readonly body: number;
  readonly texts: readonly TextSample[];
  readonly targets: readonly TargetSample[];
  /** How far the page reaches past the window's right edge, in px. */
  readonly over: number;
  /** Elements whose box reaches past the window's right edge. */
  readonly cut: readonly string[];
  /** Words broken across lines, each with whether it is in `main`. */
  readonly broken: readonly { readonly word: string; readonly inMain: boolean }[];
  /** Lines a person reads that start with a small letter. */
  readonly small: readonly string[];
  readonly h1: number;
  /** Whether `main` draws a heading's shape, `.bone.title`: a loading state's unknown heading. */
  readonly titleBone: boolean;
  /** The words of each item in the header's navigation, in order: none when signed out. */
  readonly nav: readonly string[];
  /** The column's left and right edges, inside `main`'s padding. */
  readonly column: readonly [number, number];
  readonly brandLeft: number | null;
  readonly footerLeft: number | null;
  readonly navRight: number | null;
  /** Whether the skip link is whole in the window once it has the focus. */
  readonly skipShown: boolean;
}

/** Where a page was measured. */
export interface Size {
  readonly width: number;
  /** 1, or 2 for a phone with its text at 200%. */
  readonly zoom: number;
}

/** The sizes every page is measured at (the epic): a phone, at 200% text too, a PC, and 2560. */
export const SIZES: readonly Size[] = [
  { width: 390, zoom: 1 },
  { width: 390, zoom: 2 },
  { width: 1280, zoom: 1 },
  { width: 2560, zoom: 1 },
];

/** A window's height at each width, as the mock's check and the reader's screens have it. */
export function heightOf(width: number): number {
  return width <= 390 ? 844 : width <= 1280 ? 800 : 1440;
}

/** The root's size, in px, at `width` and `zoom`: the browser's 16px, growing from 2275 pixels. */
export function rootOf({ width, zoom }: Size): number {
  return 16 * zoom + Math.min(Math.max(0, 0.007_031 * width - 16), 11.2);
}

/**
 * The body text's size meant at `size` (the mock's notes): 1.25rem, or 1.375rem from 60rem of room
 * in the column, which is the window less nothing, since the column is the page's container.
 */
export function bodyOf(size: Size): number {
  const root = rootOf(size);
  return (size.width / root >= 60 ? 1.375 : 1.25) * root;
}

/** The least size of any text read at `size`: 18px, or 21px at 2560 pixels (D210). */
export function leastTextOf({ width }: Size): number {
  return width >= 2560 ? 21 : 18;
}

/**
 * The least height of a target of `kind` at the root size `root`: 56px or 48px at 16px, and in
 * proportion to it, as the mock's check has it, so that a target grows with the text at 200% and
 * with the window past 2275 pixels. Half a pixel is allowed for rounding.
 */
export function leastHeightOf(kind: TargetKind, root: number): number {
  const floor = kind === "control" ? 56 : 48;
  return (floor - 0.5) * (root / 16);
}

/** The least width of any target, as the mock's check has it. */
export const LEAST_WIDTH = 47.5;

/** The relative luminance of an opaque color (WCAG 2.2). */
export function luminanceOf([red, green, blue]: Rgba): number {
  const [r = 0, g = 0, b = 0] = [red, green, blue].map((value) => {
    const channel = value / 255;
    return channel <= 0.040_45 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** `fore` drawn over the opaque `back`, as the reader sees it. */
export function over(fore: Rgba, back: Rgba): Rgba {
  const alpha = fore[3] / 255;
  const mix = (index: 0 | 1 | 2): number =>
    Math.round(fore[index] * alpha + back[index] * (1 - alpha));
  return [mix(0), mix(1), mix(2), 255];
}

/** The WCAG contrast ratio of a text's color, drawn over its back, against that back. */
export function ratioOf(fore: Rgba, back: Rgba): number {
  const [high, low] = [luminanceOf(over(fore, back)), luminanceOf(back)].toSorted((a, b) => b - a);
  return ((high ?? 0) + 0.05) / ((low ?? 0) + 0.05);
}

/** Whether a text of `size` px at `weight` is large text, which WCAG holds to 4.5:1. */
export function isLarge(size: number, weight: number): boolean {
  return size >= 24 || (size >= 18.66 && weight >= 700);
}

/** The least ratio a text of `size` px at `weight` MUST keep. */
export function leastRatioOf(size: number, weight: number): number {
  return isLarge(size, weight) ? 4.5 : 7;
}

/** How each page is checked: by its path, its session, and whether its own targets count yet. */
export interface PageSpec {
  readonly path: string;
  /** Whether the page is drawn for a signed-in admin, through the measuring tool's fakes. */
  readonly signedIn: boolean;
  /** The header's navigation the page MUST show (`Measurement.nav`). */
  readonly nav: readonly string[];
  /**
   * Whether the page is in the design yet. Until T03 rebuilds it, its own targets and its own words
   * broken across lines are measured and counted (`uncounted`), but only the shell's are findings,
   * since the page's markup decides both; every other rule holds on every page now.
   */
  readonly rebuilt: boolean;
}

/** Each finding in `m`, measured on `page` at `size`, in words; none means the page passes. */
export function findings(m: Measurement, page: PageSpec, size: Size): readonly string[] {
  const found: string[] = [];
  const body = bodyOf(size);
  if (Math.abs(m.body - body) > 0.1) {
    found.push(`Body text is ${m.body}px, not ${body.toFixed(2)}px`);
  }
  const least = leastTextOf(size);
  for (const text of m.texts) {
    if (text.size < least - 0.01) {
      found.push(`Text under ${least}px: ${text.size}px "${text.text}"`);
    }
    const ratio = ratioOf(text.fore, text.back);
    const floor = leastRatioOf(text.size, text.weight);
    if (ratio < floor) {
      found.push(`Contrast ${ratio.toFixed(2)} under ${floor}: "${text.text}"`);
    }
  }
  for (const target of m.targets) {
    if (!target.inMain || page.rebuilt) {
      found.push(...targetFindings(target, m.root));
    }
  }
  if (m.over > 0 || m.cut.length > 0) {
    found.push(
      `Overflow: ${Math.max(0, m.over)}px past the window, reaching past it: ${m.cut.join(", ")}`,
    );
  }
  for (const { word, inMain } of m.broken) {
    if (!inMain || page.rebuilt) {
      found.push(`A word broken across lines: "${word}"`);
    }
  }
  found.push(...m.small.map((line) => `A line starting with a small letter: "${line}"`));
  // A loading state that does not know its heading yet draws its shape, and no `h1`, alone.
  if (m.h1 !== 1 && !(m.h1 === 0 && m.titleBone)) {
    found.push(`${m.h1} h1 headings, not 1`);
  }
  if (m.nav.join(" | ") !== page.nav.join(" | ")) {
    found.push(`The header's navigation is [${m.nav.join(", ")}], not [${page.nav.join(", ")}]`);
  }
  found.push(...edgeFindings(m, size));
  if (!m.skipShown) {
    found.push("The skip link is not whole in the window when it has the focus");
  }
  return found;
}

/** Each finding of one target: its height, its width, its pieces and what covers it. */
export function targetFindings(target: TargetSample, root: number): string[] {
  const found: string[] = [];
  const height = leastHeightOf(target.kind, root);
  const sized = !(target.kind === "link" && target.inSentence);
  if (sized && (target.height < height || target.width < LEAST_WIDTH)) {
    found.push(
      `A ${target.kind} under ${height.toFixed(1)}px tall or ${LEAST_WIDTH}px wide: ${Math.round(target.width)} by ${Math.round(target.height)}, "${target.name}"`,
    );
  }
  if (target.pieces > 1) {
    found.push(`A ${target.kind} in ${target.pieces} pieces: "${target.name}"`);
  }
  if (target.covered !== null) {
    found.push(`A ${target.kind} covered by ${target.covered}: "${target.name}"`);
  }
  return found;
}

/** What `findings` leaves out of a page T03 has not rebuilt: its own targets and broken words. */
export function uncounted(m: Measurement, page: PageSpec, root: number): readonly string[] {
  if (page.rebuilt) {
    return [];
  }
  return [
    ...m.targets
      .filter((target) => target.inMain)
      .flatMap((target) => targetFindings(target, root)),
    ...m.broken.filter(({ inMain }) => inMain).map(({ word }) => `A word broken: "${word}"`),
  ];
}

const EDGE = 0.6;

function edgeFindings(m: Measurement, size: Size): string[] {
  const [left, right] = m.column;
  const found: string[] = [];
  const at = (what: string, edge: number | null, want: number): void => {
    if (edge !== null && Math.abs(edge - want) > EDGE) {
      found.push(`${what} is ${(edge - want).toFixed(1)}px off the column's edge`);
    }
  };
  at("The wordmark", m.brandLeft, left);
  at("The footer's link", m.footerLeft, left);
  if (size.width >= 1280 && size.zoom === 1) {
    at("The header's last item", m.navRight, right);
  }
  return found;
}
