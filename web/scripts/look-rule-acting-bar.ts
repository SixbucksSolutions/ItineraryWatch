// The look check's `acting-bar` rule (D257, E0.12-T03-S05). RFC 2119 keywords; the capitals are
// load-bearing.
//
// Ported from the mock's `check.mjs`, "The bar of an admin acting as someone else": **the bar MUST
// be there exactly when the admin acts as someone, and MUST name them**; Admin MUST NOT be in the
// navigation; its words and Stop MUST stand on the column's edges; **however the page is scrolled
// it MUST stay in view**, keeping at least its height or 30% of the screen, Stop included, and MUST
// take no more than 30% of the screen once scrolled; it MUST be one line at 2560 pixels with text
// at 100%; and **it MUST cover neither a control that has the focus, nor the skip link's target,
// nor the skip link**.
//
// - **The judge works from what the page shows** (the brief): the bar's box, its words and the
//   navigation, as `measure` reads them. Whom the page is drawn acting as comes from the page's own
//   spec (`look-acting.ts`' `actingOf`), which is what the check asked the page for, never from the
//   app's state.
// - **`measure` runs in the page** and is self-contained; `judge` is pure. Like the mock's, it
//   scrolls the page, moves the focus and follows the skip link, and puts the page back at its top.
import { actingOf } from "./look-acting.ts";
import { ruleOf } from "./look-rule.ts";

/** What `measure` reads of the bar: its words, where it stands, and what it covers. */
export interface BarSample {
  /** Whether the bar is drawn. */
  readonly shown: boolean;
  /** The bar's text, its spaces collapsed. */
  readonly text: string;
  /** Whether the header's navigation holds Admin. */
  readonly adminInNav: boolean;
  /** How far the bar's words start from the column's left edge, and Stop ends from its right. */
  readonly wordsOff: number;
  readonly stopOff: number;
  /** The bar's height; its words' height, and their line's height. */
  readonly tall: number;
  readonly wordsTall: number;
  readonly lineTall: number;
  /** The window's height, and how far the page scrolls. */
  readonly window: number;
  readonly most: number;
  /** At the page's foot: how much of the bar is in view, and the top of Stop. */
  readonly shows: number;
  readonly stopTop: number;
  /** Each control in `main` the bar covers once it has the focus, with by how much. */
  readonly covered: readonly string[];
  /** How far the skip link's target, once followed, and the skip link, with the focus, are under it. */
  readonly targetUnder: number;
  readonly skipUnder: number;
}

/** A page with no bar. */
export const NO_BAR: BarSample = {
  shown: false,
  text: "",
  adminInNav: false,
  wordsOff: 0,
  stopOff: 0,
  tall: 0,
  wordsTall: 0,
  lineTall: 0,
  window: 0,
  most: 0,
  shows: 0,
  stopTop: 0,
  covered: [],
  targetUnder: 0,
  skipUnder: 0,
};

/** Each finding in `bar`, on a page drawn acting as `email`, or as nobody if `null`, at `width`. */
export function judgeBar(
  bar: BarSample,
  email: string | null,
  width: number,
  zoom: number,
): readonly string[] {
  if (email === null) {
    return bar.shown ? ["The acting bar is there for nobody"] : [];
  }
  if (!bar.shown) {
    return ["The acting bar is missing"];
  }
  const found: string[] = [];
  if (!bar.text.includes(`You are acting as ${email}`)) {
    found.push(`The acting bar does not name ${email}: "${bar.text}"`);
  }
  if (bar.adminInNav) {
    found.push("Admin is in the navigation while acting");
  }
  if (Math.abs(bar.wordsOff) > 0.6) {
    found.push(
      `The acting bar's words are ${bar.wordsOff.toFixed(1)}px off the column's left edge`,
    );
  }
  if (Math.abs(bar.stopOff) > 0.6) {
    found.push(`The acting bar's Stop is ${bar.stopOff.toFixed(1)}px off the column's right edge`);
  }
  if (width === 2560 && zoom === 1 && bar.wordsTall > bar.lineTall * 1.5) {
    found.push("The acting bar is on two lines at 2560");
  }
  const most = bar.window * 0.3;
  if (bar.most > 200 && (bar.shows < Math.min(bar.tall, most) - 1 || bar.stopTop < -0.5)) {
    found.push(`The acting bar leaves the view: ${Math.round(bar.shows)}px of it shows`);
  }
  if (bar.shows > most + 1 && bar.most > 400) {
    found.push(`The acting bar takes ${Math.round(bar.shows)}px, over 30% of the screen`);
  }
  found.push(...bar.covered.map((what) => `The acting bar covers ${what}`));
  if (bar.targetUnder > 0.5) {
    found.push(`The acting bar covers the skip link's target by ${Math.round(bar.targetUnder)}px`);
  }
  if (bar.skipUnder > 0.5) {
    found.push(`The skip link is under the acting bar by ${Math.round(bar.skipUnder)}px`);
  }
  return found;
}

export const rule = ruleOf<BarSample>({
  name: "acting-bar",
  // oxlint-disable-next-line max-lines-per-function -- Self-contained: it is sent to the browser whole.
  measure: () => {
    const bar = document.querySelector<HTMLElement>(".acting");
    // As check.mjs: no "Admin" anywhere in the header's text, nor a link to `/admin`.
    const site = document.querySelector(".site");
    const adminInNav =
      site !== null &&
      ((site.textContent ?? "").includes("Admin") ||
        site.querySelector('a[href="/admin"]') !== null);
    const text = (bar?.textContent ?? "").replaceAll(/\s+/gu, " ").trim();
    const none = {
      shown: false,
      text,
      adminInNav,
      wordsOff: 0,
      stopOff: 0,
      tall: 0,
      wordsTall: 0,
      lineTall: 0,
      window: innerHeight,
      most: 0,
      shows: 0,
      stopTop: 0,
      covered: [],
      targetUnder: 0,
      skipUnder: 0,
    };
    const main = document.querySelector("main");
    const words = bar?.querySelector("p") ?? null;
    const stop = bar?.querySelector("button") ?? null;
    if (
      bar === null ||
      bar.getClientRects().length === 0 ||
      main === null ||
      words === null ||
      stop === null
    ) {
      return none;
    }
    // oxlint-disable-next-line unicorn/consistent-function-scoping -- Self-contained, as above.
    const px = (value: string): number => Number(value.replace("px", ""));
    const style = getComputedStyle(main);
    const column = main.getBoundingClientRect();
    const left = column.left + px(style.paddingLeft);
    const right = column.right - px(style.paddingRight);
    const box = (): DOMRect => bar.getBoundingClientRect();
    const wordsOff = words.getBoundingClientRect().left - left;
    const stopOff = stop.getBoundingClientRect().right - right;
    const tall = box().height;
    const wordsTall = words.getBoundingClientRect().height;
    const lineTall = px(getComputedStyle(words).lineHeight);
    scrollTo(0, 1e6);
    const root = document.documentElement;
    const most = Math.max(0, root.scrollHeight - innerHeight);
    const shows = box().bottom;
    const stopTop = stop.getBoundingClientRect().top;
    // Each control in the page, from its foot up, given the focus: none MAY be under the bar.
    const covered: string[] = [];
    const focusable = [
      ...main.querySelectorAll<HTMLElement>("a, button, input, textarea, select, summary"),
    ];
    for (const element of focusable.toReversed()) {
      if (element.getClientRects().length === 0) {
        continue;
      }
      element.focus();
      const target =
        (element.matches("input[type=radio]") ? element.closest("label") : null) ?? element;
      const at = target.getBoundingClientRect();
      const under = box().bottom - at.top;
      // A control taller than the room under the bar cannot be whole in view.
      if (under > 0.5 && at.height < innerHeight - box().bottom) {
        const name = (element.textContent ?? "").trim().slice(0, 30) || element.id;
        covered.push(`${Math.round(under)}px of ${name}`);
      }
    }
    // The skip link, followed from the page's foot, and the skip link itself with the focus.
    scrollTo(0, 1e6);
    const skip = document.querySelector<HTMLAnchorElement>(".skip");
    let targetUnder = 0;
    let skipUnder = 0;
    if (skip !== null) {
      skip.click();
      const target = document.querySelector(skip.hash);
      targetUnder = target === null ? 0 : box().bottom - target.getBoundingClientRect().top;
      skip.focus();
      skipUnder = box().bottom - skip.getBoundingClientRect().top;
    }
    if (document.activeElement instanceof HTMLElement) {
      document.activeElement.blur();
    }
    scrollTo(0, 0);
    return {
      ...none,
      shown: true,
      wordsOff,
      stopOff,
      tall,
      wordsTall,
      lineTall,
      most,
      shows,
      stopTop,
      covered,
      targetUnder,
      skipUnder,
    };
  },
  judge: (bar, page, size) => judgeBar(bar, actingOf(page)?.email ?? null, size.width, size.zoom),
  plants: {
    // A bar that scrolls away with the page, as one that is not sticky would.
    "acting-scrolls": () => {
      for (const bar of document.querySelectorAll<HTMLElement>(".acting")) {
        bar.style.position = "static";
      }
    },
    // A page whose scroll padding and skip link do not follow the bar: the focus goes under it.
    "acting-covers": () => {
      document.documentElement.style.scrollPaddingTop = "0px";
      for (const skip of document.querySelectorAll<HTMLElement>(".skip")) {
        skip.style.setProperty("top", "0.5rem", "important");
      }
    },
  },
});
