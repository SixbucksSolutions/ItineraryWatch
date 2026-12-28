import { describe, expect, it } from "vitest";

import {
  bodyOf,
  findings,
  heightOf,
  isLarge,
  leastHeightOf,
  leastRatioOf,
  leastTextOf,
  type Measurement,
  over,
  type PageSpec,
  ratioOf,
  type Rgba,
  rootOf,
  type Size,
  SIZES,
  type TargetSample,
  uncounted,
} from "./look.ts";

const PHONE: Size = { width: 390, zoom: 1 };
const WIDE: Size = { width: 2560, zoom: 1 };
const INK: Rgba = [16, 24, 32, 255];
const PAGE: Rgba = [255, 255, 255, 255];
const SHELL: PageSpec = { path: "/", signedIn: false, nav: [], rebuilt: true };
const OLD: PageSpec = { ...SHELL, rebuilt: false };
const ADMIN_NAV = ["Your watches", "Settings", "Admin"];

const LINK: TargetSample = {
  name: "Privacy policy",
  kind: "link",
  width: 140,
  height: 48,
  pieces: 1,
  covered: null,
  inMain: false,
  inSentence: false,
};

/** A phone's page that passes every rule. */
const CLEAN: Measurement = {
  root: 16,
  body: 20,
  texts: [{ text: "Your watches", size: 20, weight: 400, fore: INK, back: PAGE }],
  targets: [LINK, { ...LINK, name: "Sign in", kind: "control", height: 56, inMain: true }],
  over: 0,
  cut: [],
  broken: [],
  small: [],
  h1: 1,
  titleBone: false,
  nav: [],
  column: [24, 366],
  brandLeft: 24,
  footerLeft: 24,
  navRight: null,
  skipShown: true,
};

describe("the scale", () => {
  it("measures a phone, at 200% text too, a PC and 2560", () => {
    expect(SIZES).toEqual([
      { width: 390, zoom: 1 },
      { width: 390, zoom: 2 },
      { width: 1280, zoom: 1 },
      { width: 2560, zoom: 1 },
    ]);
    expect(SIZES.map((size) => heightOf(size.width))).toEqual([844, 844, 800, 1440]);
  });

  it("keeps the root at the browser's size up to 2275 pixels, then grows it", () => {
    expect(rootOf({ width: 2275, zoom: 1 })).toBeCloseTo(16, 2);
    expect(rootOf(WIDE)).toBeCloseTo(18, 2);
    expect(rootOf({ width: 3840, zoom: 1 })).toBeCloseTo(27, 2);
    expect(rootOf({ width: 9000, zoom: 1 })).toBe(27.2);
    expect(rootOf({ width: 390, zoom: 2 })).toBe(32);
  });

  it("gives the mock's body sizes: 20, 40 at 200%, 22, and 24.75 at 2560", () => {
    expect(SIZES.map((size) => Number(bodyOf(size).toFixed(2)))).toEqual([20, 40, 22, 24.75]);
  });

  it("allows nothing under 18px, or 21px at 2560", () => {
    expect(leastTextOf(PHONE)).toBe(18);
    expect(leastTextOf({ width: 1280, zoom: 1 })).toBe(18);
    expect(leastTextOf(WIDE)).toBe(21);
  });

  it("holds a control to 56px and a link to 48px, in proportion to the root", () => {
    expect(leastHeightOf("control", 16)).toBe(55.5);
    expect(leastHeightOf("link", 16)).toBe(47.5);
    expect(leastHeightOf("link", 32)).toBe(95);
    expect(leastHeightOf("control", 18)).toBeCloseTo(62.44, 2);
  });
});

describe("contrast", () => {
  it("is WCAG's ratio, 21 for black on white", () => {
    expect(ratioOf([0, 0, 0, 255], PAGE)).toBeCloseTo(21, 10);
    expect(ratioOf(PAGE, [0, 0, 0, 255])).toBeCloseTo(21, 10);
  });

  it("draws a color with alpha over its back first", () => {
    expect(over([0, 0, 0, 0], PAGE)).toEqual(PAGE);
    expect(over([0, 0, 0, 255], PAGE)).toEqual([0, 0, 0, 255]);
    expect(over([0, 0, 0, 128], PAGE)).toEqual([127, 127, 127, 255]);
  });

  it("holds large text, 24px or 18.66px bold, to 4.5:1, and the rest to 7:1", () => {
    expect([
      isLarge(24, 400),
      isLarge(23.9, 400),
      isLarge(18.66, 700),
      isLarge(18.66, 680),
    ]).toEqual([true, false, true, false]);
    expect([leastRatioOf(24, 400), leastRatioOf(20, 400)]).toEqual([4.5, 7]);
  });
});

describe("findings", () => {
  it("finds nothing on a page that keeps every rule", () => {
    expect(findings(CLEAN, SHELL, PHONE)).toEqual([]);
  });

  it.each<[string, Partial<Measurement>, string]>([
    ["a body of the wrong size", { body: 18 }, "Body text is 18px, not 20.00px"],
    [
      "text under 18px",
      { texts: [{ text: "Fine print", size: 16, weight: 400, fore: INK, back: PAGE }] },
      'Text under 18px: 16px "Fine print"',
    ],
    [
      "text under 7:1",
      { texts: [{ text: "Gray", size: 20, weight: 400, fore: [119, 119, 119, 255], back: PAGE }] },
      'Contrast 4.48 under 7: "Gray"',
    ],
    ["a short link", { targets: [{ ...LINK, height: 30 }] }, "A link under 47.5px tall"],
    [
      "a narrow link",
      { targets: [{ ...LINK, width: 30 }] },
      "A link under 47.5px tall or 47.5px wide",
    ],
    ["a short control", { targets: [{ ...LINK, kind: "control" }] }, "A control under 55.5px"],
    ["a link in pieces", { targets: [{ ...LINK, pieces: 2 }] }, "A link in 2 pieces"],
    ["a covered link", { targets: [{ ...LINK, covered: "div.cover" }] }, "covered by div.cover"],
    ["overflow", { over: 12, cut: ["div.wide"] }, "Overflow: 12px past the window"],
    ["a box past the edge", { cut: ["div.wide"] }, "reaching past it: div.wide"],
    ["a broken word", { broken: [{ word: "Disembarkation", inMain: false }] }, '"Disembarkation"'],
    ["a small letter", { small: ["planted"] }, 'A line starting with a small letter: "planted"'],
    ["two h1s", { h1: 2 }, "2 h1 headings, not 1"],
    ["no h1", { h1: 0 }, "0 h1 headings, not 1"],
    ["two h1s beside a heading's shape", { h1: 2, titleBone: true }, "2 h1 headings, not 1"],
    ["the wordmark off the edge", { brandLeft: 30 }, "The wordmark is 6.0px off"],
    ["the footer off the edge", { footerLeft: 23 }, "The footer's link is -1.0px off"],
    ["a hidden skip link", { skipShown: false }, "The skip link is not whole"],
  ])("finds %s", (_, change, words) => {
    expect(findings({ ...CLEAN, ...change }, SHELL, PHONE).join("\n")).toContain(words);
  });

  // A loading state whose heading is not known yet draws its shape, and no `h1`.
  it("exempts no h1 beside a heading's shape", () => {
    expect(findings({ ...CLEAN, h1: 0, titleBone: true }, SHELL, PHONE)).toStrictEqual([]);
  });

  it("holds large text to 4.5:1 alone", () => {
    const gray: Rgba = [119, 119, 119, 255];
    const big = { text: "Big", size: 24.75, weight: 400, fore: gray, back: PAGE };
    expect(findings({ ...CLEAN, texts: [big] }, SHELL, PHONE)).toEqual([
      'Contrast 4.48 under 4.5: "Big"',
    ]);
  });

  it("allows 0.6px off an edge, and checks the header's right edge on a wide screen alone", () => {
    expect(findings({ ...CLEAN, brandLeft: 24.5, navRight: 300 }, SHELL, PHONE)).toEqual([]);
    const wide = { ...CLEAN, root: 18, body: 24.75, texts: [], targets: [], navRight: 300 };
    expect(findings(wide, SHELL, WIDE)).toEqual([
      "The header's last item is -66.0px off the column's edge",
    ]);
  });

  it("holds the header's navigation to the page's session", () => {
    const admin = { ...SHELL, signedIn: true, nav: ADMIN_NAV };
    expect(findings({ ...CLEAN, nav: ADMIN_NAV }, admin, PHONE)).toEqual([]);
    expect(findings({ ...CLEAN, nav: ADMIN_NAV.slice(1) }, admin, PHONE)).toEqual([
      "The header's navigation is [Settings, Admin], not [Your watches, Settings, Admin]",
    ]);
    expect(findings({ ...CLEAN, nav: ADMIN_NAV }, SHELL, PHONE)).toHaveLength(1);
  });

  // D256: WCAG 2.5.5's exception for a link inside a sentence, as one rule for every page.
  it("exempts a link inside a sentence from the target's size, and from nothing else", () => {
    const inline = { ...LINK, height: 30, width: 40, inMain: true, inSentence: true };
    expect(findings({ ...CLEAN, targets: [inline] }, SHELL, PHONE)).toEqual([]);
    expect(findings({ ...CLEAN, targets: [{ ...inline, pieces: 2 }] }, SHELL, PHONE)).toEqual([
      'A link in 2 pieces: "Privacy policy"',
    ]);
    expect(
      findings({ ...CLEAN, targets: [{ ...inline, covered: "div.cover" }] }, SHELL, PHONE),
    ).toHaveLength(1);
  });

  it("never exempts a link that stands alone, a button or a field", () => {
    const alone = { ...LINK, height: 30, inMain: true };
    expect(findings({ ...CLEAN, targets: [alone] }, SHELL, PHONE)).toEqual([
      'A link under 47.5px tall or 47.5px wide: 140 by 30, "Privacy policy"',
    ]);
    const control = { ...alone, kind: "control" as const, inSentence: true };
    expect(findings({ ...CLEAN, targets: [control] }, SHELL, PHONE)).toHaveLength(1);
  });

  it("counts only the shell's targets and broken words on a page T03 has not rebuilt", () => {
    const page = {
      ...CLEAN,
      targets: [{ ...LINK, height: 30, inMain: true }],
      broken: [{ word: "sign-in", inMain: true }],
    };
    expect(findings(page, OLD, PHONE)).toEqual([]);
    expect(uncounted(page, OLD, 16)).toEqual([
      'A link under 47.5px tall or 47.5px wide: 140 by 30, "Privacy policy"',
      'A word broken: "sign-in"',
    ]);
    expect(findings(page, SHELL, PHONE)).toHaveLength(2);
    expect(uncounted(page, SHELL, 16)).toEqual([]);
  });
});
