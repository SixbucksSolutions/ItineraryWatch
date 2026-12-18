// The design's color tokens, read from `app.css`, and the pairs in which they are used, each with
// the WCAG contrast it MUST keep (E0.12-T02-S02, D208). RFC 2119 keywords; the capitals are
// load-bearing.
//
// **Every pair MUST meet its ratio in light and in dark**: 7:1 for text (WCAG 2.2's 1.4.6, AAA),
// 4.5:1 for large text, and 3:1 for a field's or a button's edge and the focus ring (1.4.11).
// `tokens.test.ts` reads the stylesheet itself, so a token changed there is checked here. The
// ratio is WCAG's own: (L1 + 0.05) / (L2 + 0.05), each L the sRGB color's relative luminance.

/** A color scheme. */
export type Scheme = "light" | "dark";

/** What a pair is, which sets the ratio it MUST keep. */
export type Use = "text" | "large" | "edge";

/** The least ratio each use MUST keep. */
export const LEAST: Readonly<Record<Use, number>> = { text: 7, large: 4.5, edge: 3 };

/** A token drawn on another, by their names without `--`, and what it is used for. */
export interface Pair {
  readonly fore: string;
  readonly back: string;
  readonly use: Use;
  /** Where the design uses it, in words. */
  readonly where: string;
}

/** Every pair of tokens the design draws one on the other (the mock's "Tokens" table). */
export const PAIRS: readonly Pair[] = [
  { fore: "ink", back: "page", use: "text", where: "Text" },
  { fore: "ink", back: "quiet", use: "text", where: "Text in a quiet panel or message" },
  { fore: "ink", back: "marked", use: "text", where: "Text in a marked panel or day" },
  { fore: "soft", back: "page", use: "text", where: "Soft text" },
  { fore: "soft", back: "quiet", use: "text", where: "Soft text in a quiet panel" },
  { fore: "link", back: "page", use: "text", where: "A link, an outlined button's words" },
  { fore: "link", back: "quiet", use: "text", where: "A link in a quiet panel" },
  { fore: "link", back: "marked", use: "text", where: "A link in a marked panel" },
  { fore: "link-strong", back: "page", use: "text", where: "A link under the pointer" },
  {
    fore: "link-strong",
    back: "quiet",
    use: "text",
    where: "An outlined button under the pointer",
  },
  { fore: "on-link", back: "link", use: "text", where: "A main button's words, the skip link" },
  { fore: "on-link", back: "link-strong", use: "text", where: "A main button under the pointer" },
  { fore: "on-mark", back: "mark", use: "text", where: "A tag of news" },
  { fore: "bad", back: "page", use: "text", where: "A field's error, a removal's button" },
  { fore: "bad", back: "quiet", use: "text", where: "A failure's words in a message" },
  { fore: "on-bad", back: "bad", use: "text", where: "A removal's button under the pointer" },
  { fore: "good", back: "quiet", use: "text", where: "A saved message's words" },
  { fore: "good", back: "page", use: "text", where: "A saved message's words, outlined" },
  { fore: "on-acting", back: "acting", use: "text", where: "The acting bar's words" },
  { fore: "acting", back: "on-acting", use: "text", where: "The acting bar's Stop" },
  { fore: "edge", back: "page", use: "edge", where: "A field's or a button's edge" },
  { fore: "edge", back: "quiet", use: "edge", where: "A disabled button's edge" },
  { fore: "link", back: "page", use: "edge", where: "The focus ring" },
  { fore: "link", back: "quiet", use: "edge", where: "The focus ring in a quiet panel" },
];

/** Each token's value in one scheme, by its name without `--`. */
export type Tokens = Readonly<Record<string, string>>;

const DECLARATION = /--(?<name>[a-z-]+):\s*(?<value>#[0-9a-f]{6})\s*;/giu;

function declared(block: string): Tokens {
  const found: Record<string, string> = {};
  for (const match of block.matchAll(DECLARATION)) {
    const { name, value } = match.groups ?? {};
    if (name !== undefined && value !== undefined) {
      found[name] = value.toLowerCase();
    }
  }
  return found;
}

/**
 * Return the color tokens of `css`, the stylesheet's text: light from the first `:root` block
 * that sets `color-scheme: light`, and dark from the one inside `prefers-color-scheme: dark`,
 * each a six-digit hex color. It throws when either is missing.
 */
export function tokensOf(css: string): Readonly<Record<Scheme, Tokens>> {
  const light = /:root\s*\{\s*color-scheme:\s*light;(?<body>[^}]*)\}/u.exec(css)?.groups?.["body"];
  const dark = /@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{(?<body>[^}]*)\}/u.exec(
    css,
  )?.groups?.["body"];
  if (light === undefined || dark === undefined) {
    throw new Error("The stylesheet has no light or no dark tokens.");
  }
  return { light: declared(light), dark: declared(dark) };
}

/** The relative luminance of `hex`, a six-digit sRGB color such as `#0b3f8c` (WCAG 2.2). */
export function luminance(hex: string): number {
  const match = /^#(?<r>[0-9a-f]{2})(?<g>[0-9a-f]{2})(?<b>[0-9a-f]{2})$/iu.exec(hex);
  if (match?.groups === undefined) {
    throw new Error(`${hex} is not a six-digit hex color.`);
  }
  const [r = 0, g = 0, b = 0] = [match.groups["r"], match.groups["g"], match.groups["b"]].map(
    (part) => {
      const channel = Number.parseInt(part ?? "0", 16) / 255;
      return channel <= 0.040_45 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
    },
  );
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** The WCAG contrast ratio of two six-digit hex colors, from 1 to 21, in either order. */
export function contrast(one: string, other: string): number {
  const [high, low] = [luminance(one), luminance(other)].toSorted((a, b) => b - a);
  return ((high ?? 0) + 0.05) / ((low ?? 0) + 0.05);
}

/** A pair that does not keep its ratio in a scheme, or names a token the scheme lacks. */
export interface Failure {
  readonly scheme: Scheme;
  readonly pair: Pair;
  readonly ratio: number | null;
}

/** Each pair of `pairs` that does not keep its least ratio in `tokens`' scheme `scheme`. */
export function failures(
  scheme: Scheme,
  tokens: Tokens,
  pairs: readonly Pair[] = PAIRS,
): readonly Failure[] {
  return pairs.flatMap((pair): Failure[] => {
    const fore = tokens[pair.fore];
    const back = tokens[pair.back];
    if (fore === undefined || back === undefined) {
      return [{ scheme, pair, ratio: null }];
    }
    const ratio = contrast(fore, back);
    return ratio < LEAST[pair.use] ? [{ scheme, pair, ratio }] : [];
  });
}
