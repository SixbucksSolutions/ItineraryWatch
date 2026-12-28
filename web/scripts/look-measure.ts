// The look check's measuring, run inside the page by `look-check.ts` (E0.12-T02-S02), written again
// from the mock's `check.mjs`. RFC 2119 keywords; the capitals are load-bearing.
//
// **Each function here MUST be self-contained**: Playwright sends its source alone to the page, so
// it MUST NOT call anything outside itself, which is why each keeps its small helpers inside it.
// The only import is a type. They measure and judge nothing: `look.ts`' `findings` holds every
// rule, and is unit-tested. An `[inert]` subtree, the space the header holds for its links (D262),
// is laid out but never seen, and is measured no more than `.hidden-text` is.
import type { Measurement, Rgba, TargetSample, TextSample } from "./look.ts";

/** Every run of text a person reads, and every line that starts with a small letter. */
export function measureTexts(): Pick<Measurement, "texts" | "small"> {
  const canvas = Object.assign(document.createElement("canvas"), { width: 1, height: 1 });
  const paint = canvas.getContext("2d", { willReadFrequently: true });
  // A CSS color as the browser draws it, whatever its notation, read back from one pixel.
  const rgba = (color: string): Rgba => {
    if (paint === null) {
      throw new Error("No 2D canvas.");
    }
    paint.clearRect(0, 0, 1, 1);
    paint.fillStyle = color;
    paint.fillRect(0, 0, 1, 1);
    const [r = 0, g = 0, b = 0, a = 0] = paint.getImageData(0, 0, 1, 1).data;
    return [r, g, b, a];
  };
  // The first opaque background at or above `element`: what its text is drawn on.
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  const backOf = (element: Element): Rgba => {
    const color = rgba(getComputedStyle(element).backgroundColor);
    return color[3] === 255 || element.parentElement === null
      ? color
      : backOf(element.parentElement);
  };
  const texts: TextSample[] = [];
  const small: string[] = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const element = node.parentElement;
    const text = (node.textContent ?? "").trim();
    const hidden = element?.closest("[hidden], .hidden-text, [inert], script") !== null;
    if (element !== null && text !== "" && element.getClientRects().length > 0 && !hidden) {
      const style = getComputedStyle(element);
      texts.push({
        text: text.slice(0, 40),
        size: Number(style.fontSize.slice(0, -2)),
        weight: Number(style.fontWeight),
        fore: rgba(style.color),
        back: backOf(element),
      });
      const opens = element.matches("p, li, h1, h2, h3, h4, a, button, label, summary, dt, dd");
      if (opens && element.firstChild === node && !/^(?:[\p{Lu}\d“"'(]|https:)/u.test(text)) {
        small.push(text.slice(0, 40));
      }
    }
  }
  return { texts, small };
}

/** Every link, button, field and summary: its box, and what a finger lands on. */
// oxlint-disable-next-line max-lines-per-function -- Self-contained: it is sent to the browser whole.
export function measureTargets(): Pick<Measurement, "targets"> {
  const main = document.querySelector("main");
  const points = [
    [0.5, 0.5],
    [0.03, 0.12],
    [0.97, 0.88],
  ] as const;
  // A link inside a sentence (D256): drawn inline, and another word of its block, outside it,
  // stands on one of its lines. Punctuation alone beside a link that stands alone is not a word,
  // and nor is a word of another target or of what is not seen: a pair of links is not a sentence.
  const notWords =
    'a, button, summary, label, select, textarea, .hidden-text, [aria-hidden="true"], [inert]';
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  const inSentence = (element: HTMLElement): boolean => {
    if (!element.matches("a:not(.button)") || getComputedStyle(element).display !== "inline") {
      return false;
    }
    let block = element.parentElement;
    while (block !== null && getComputedStyle(block).display.startsWith("inline")) {
      block = block.parentElement;
    }
    const lines: [number, number][] = [];
    for (const line of element.getClientRects()) {
      lines.push([line.top, line.bottom]);
    }
    const words = document.createTreeWalker(block ?? element, NodeFilter.SHOW_TEXT);
    const range = document.createRange();
    for (let node = words.nextNode(); node !== null; node = words.nextNode()) {
      const counted = node.parentElement?.closest(notWords) === null;
      if (counted && /[\p{L}\p{N}]/u.test(node.textContent ?? "")) {
        range.selectNodeContents(node);
        for (const box of range.getClientRects()) {
          if (
            box.width > 1 &&
            lines.some(
              ([top, bottom]: readonly [number, number]) => box.top < bottom && box.bottom > top,
            )
          ) {
            return true;
          }
        }
      }
    }
    return false;
  };
  const targets: TargetSample[] = [];
  for (const element of document.querySelectorAll<HTMLElement>(
    "a, button, input, select, textarea, summary",
  )) {
    // The skip link is out of sight until it has the focus.
    element.focus({ preventScroll: true });
    const target = element.matches("[type=radio], [type=checkbox]")
      ? (element.closest("label") ?? element)
      : element;
    const box = target.getBoundingClientRect();
    if (box.width > 0 && target.closest("[hidden], .hidden-text, [inert]") === null) {
      target.scrollIntoView({ block: "center" });
      const at = target.getBoundingClientRect();
      // What a finger lands on, in the middle and near each end, MUST be the target itself.
      let other: Element | null | undefined;
      for (const [x, y] of points) {
        const hit = document.elementFromPoint(at.left + at.width * x, at.top + at.height * y);
        if (hit === null || !target.contains(hit)) {
          other = hit;
        }
      }
      targets.push({
        name: (target.textContent ?? "").trim().slice(0, 40) || element.id,
        kind: element.matches("button, input, select, textarea, .button") ? "control" : "link",
        width: box.width,
        height: box.height,
        pieces: target.getClientRects().length,
        covered:
          other === undefined
            ? null
            : `${other?.tagName.toLowerCase() ?? "nothing"}.${other?.getAttribute("class") ?? ""}`,
        inMain: main?.contains(element) === true,
        inSentence: inSentence(element),
      });
    }
    element.blur();
  }
  scrollTo(0, 0);
  return { targets };
}

/** Words broken across lines: a range over each word, drawn on more than one line. */
export function measureBroken(): Pick<Measurement, "broken"> {
  const main = document.querySelector("main");
  const skipped = "[hidden], .hidden-text, [inert], textarea, select, .address, script";
  const broken: { word: string; inMain: boolean }[] = [];
  const range = document.createRange();
  const words = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = words.nextNode(); node !== null; node = words.nextNode()) {
    const element = node.parentElement;
    const counted = element !== null && element.closest(skipped) === null;
    for (const word of counted ? (node.textContent ?? "").matchAll(/\S+/gu) : []) {
      range.setStart(node, word.index);
      range.setEnd(node, word.index + word[0].length);
      const tops = new Set<number>();
      for (const rect of range.getClientRects()) {
        if (rect.width > 1) {
          tops.add(Math.round(rect.top));
        }
      }
      if (tops.size > 1) {
        broken.push({ word: word[0], inMain: main?.contains(node) === true });
      }
    }
  }
  return { broken };
}

/** The page's scale, its overflow, its headings and the shell's edges. */
export function measureLayout(): Omit<Measurement, "texts" | "small" | "targets" | "broken"> {
  const main = document.querySelector("main");
  const hiddenBy = "[hidden], .hidden-text, [inert]";
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  const shown = (element: Element | null): element is Element =>
    element !== null && element.getClientRects().length > 0 && element.closest(hiddenBy) === null;
  const cut: string[] = [];
  for (const element of document.querySelectorAll("header *, main *, footer *")) {
    if (shown(element) && element.getBoundingClientRect().right > innerWidth + 0.5) {
      cut.push(`${element.tagName.toLowerCase()}.${element.getAttribute("class") ?? ""}`);
    }
  }
  const style = main === null ? null : getComputedStyle(main);
  const box = main?.getBoundingClientRect();
  const edge = (selector: string, side: "left" | "right"): number | null => {
    const element = document.querySelector(selector);
    return shown(element) ? element.getBoundingClientRect()[side] : null;
  };
  const skip = document.querySelector<HTMLElement>(".skip");
  skip?.focus();
  const at = skip?.getBoundingClientRect();
  const skipShown =
    at !== undefined &&
    at.top >= 0 &&
    at.left >= 0 &&
    at.bottom <= innerHeight &&
    at.right <= innerWidth;
  skip?.blur();
  return {
    root: Number(getComputedStyle(document.documentElement).fontSize.slice(0, -2)),
    body: Number(style?.fontSize.slice(0, -2) ?? 0),
    over: document.documentElement.scrollWidth - innerWidth,
    cut,
    h1: document.querySelectorAll("h1").length,
    titleBone: document.querySelector("main .bone.title") !== null,
    nav: Array.from(
      document.querySelectorAll(".site nav > *"),
      // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
      (item) => (item.textContent ?? "").trim(),
    ),
    column: [
      (box?.left ?? 0) + Number(style?.paddingLeft.slice(0, -2) ?? 0),
      (box?.right ?? 0) - Number(style?.paddingRight.slice(0, -2) ?? 0),
    ],
    brandLeft: edge(".brand", "left"),
    footerLeft: edge("footer a", "left"),
    navRight: edge(".site nav > :last-child", "right"),
    skipShown,
  };
}
