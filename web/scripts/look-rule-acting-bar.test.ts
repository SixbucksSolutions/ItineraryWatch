import { describe, expect, it } from "vitest";

import { ACTING_PAGES, actingOf, HAROLD, LONG, storageOf } from "./look-acting.ts";
import { type BarSample, judgeBar, judgeHeld, NO_BAR, rule } from "./look-rule-acting-bar.ts";
import type { PageSpec } from "./look.ts";

const EMAIL = HAROLD.email;

/** A bar that passes: named, on the column's edges, in view, covering nothing, on a long page. */
const GOOD: BarSample = {
  ...NO_BAR,
  shown: true,
  text: `You are acting as ${EMAIL} Stop acting as this person`,
  tall: 60,
  wordsTall: 22.5,
  lineTall: 22.5,
  window: 844,
  most: 900,
  shows: 60,
  stopTop: 2,
};

describe("acting-bar", () => {
  it("passes a page drawn for nobody with no bar, and one acting with a sound bar", () => {
    expect(judgeBar(NO_BAR, null, 390, 1)).toStrictEqual([]);
    expect(judgeBar(GOOD, EMAIL, 390, 1)).toStrictEqual([]);
    expect(judgeBar(GOOD, EMAIL, 2560, 1)).toStrictEqual([]);
  });

  it("finds a bar where nobody is acted as, and none where someone is", () => {
    expect(judgeBar(GOOD, null, 390, 1)).toStrictEqual(["The acting bar is there for nobody"]);
    expect(judgeBar(NO_BAR, EMAIL, 390, 1)).toStrictEqual(["The acting bar is missing"]);
  });

  it("finds a bar that names someone else, and Admin in the navigation", () => {
    expect(judgeBar({ ...GOOD, adminInNav: true }, LONG.email, 390, 1)).toStrictEqual([
      `The acting bar does not name ${LONG.email}: "${GOOD.text}"`,
      "Admin is in the navigation while acting",
    ]);
  });

  it("finds words or Stop off the column's edges by more than 0.6px", () => {
    expect(judgeBar({ ...GOOD, wordsOff: 0.6, stopOff: -0.6 }, EMAIL, 390, 1)).toStrictEqual([]);
    expect(judgeBar({ ...GOOD, wordsOff: 3, stopOff: -24 }, EMAIL, 390, 1)).toStrictEqual([
      "The acting bar's words are 3.0px off the column's left edge",
      "The acting bar's Stop is -24.0px off the column's right edge",
    ]);
  });

  it("judges the note in the bar's place for staying in view and covering nothing, and nothing else", () => {
    const held: BarSample = {
      ...GOOD,
      text: "You are no longer acting as someone.",
      wordsTall: 90,
    };
    expect(judgeHeld(held)).toStrictEqual([]);
    expect(judgeHeld({ ...held, wordsOff: 3, stopOff: -24 })).toStrictEqual([]);
    expect(judgeHeld(NO_BAR)).toStrictEqual(["The note in the acting bar's place is missing"]);
    expect(
      judgeHeld({
        ...held,
        shows: 0,
        covered: ["40px of Settings"],
        targetUnder: 30,
        skipUnder: 9,
      }),
    ).toStrictEqual([
      "The note in the acting bar's place leaves the view: 0px of it shows",
      "The note in the acting bar's place covers 40px of Settings",
      "The note in the acting bar's place covers the skip link's target by 30px",
      "The skip link is under the note in the acting bar's place by 9px",
    ]);
  });

  it("finds a bar on two lines at 2560 with text at 100%, and nowhere else", () => {
    const two = { ...GOOD, wordsTall: 70 };
    expect(judgeBar(two, EMAIL, 2560, 1)).toStrictEqual(["The acting bar is on two lines at 2560"]);
    expect(judgeBar(two, EMAIL, 1280, 1)).toStrictEqual([]);
    expect(judgeBar(two, EMAIL, 390, 2)).toStrictEqual([]);
  });

  it("finds a bar that leaves the view as the page scrolls, Stop included", () => {
    expect(judgeBar({ ...GOOD, shows: 0 }, EMAIL, 390, 1)).toStrictEqual([
      "The acting bar leaves the view: 0px of it shows",
    ]);
    expect(judgeBar({ ...GOOD, stopTop: -10 }, EMAIL, 390, 1)).toStrictEqual([
      "The acting bar leaves the view: 60px of it shows",
    ]);
    // A page that hardly scrolls is not judged so.
    expect(judgeBar({ ...GOOD, shows: 0, most: 150 }, EMAIL, 390, 1)).toStrictEqual([]);
  });

  it("holds a tall bar to 30% of the screen, keeping that much and its Stop in view", () => {
    const tall = { ...GOOD, tall: 400, shows: 253, stopTop: 140 };
    expect(judgeBar(tall, EMAIL, 390, 2)).toStrictEqual([]);
    expect(judgeBar({ ...tall, shows: 400, stopTop: 290 }, EMAIL, 390, 2)).toStrictEqual([
      "The acting bar takes 400px, over 30% of the screen",
    ]);
  });

  it("finds a focus, a skip link's target or the skip link under the bar", () => {
    const under = { ...GOOD, covered: ["12px of Make a new watch"], targetUnder: 8, skipUnder: 30 };
    expect(judgeBar(under, EMAIL, 390, 1)).toStrictEqual([
      "The acting bar covers 12px of Make a new watch",
      "The acting bar covers the skip link's target by 8px",
      "The skip link is under the acting bar by 30px",
    ]);
  });

  it("judges a page by whom its spec acts as", () => {
    const plain: PageSpec = { path: "/", signedIn: true, nav: [], rebuilt: true };
    expect(actingOf(plain)).toBeNull();
    expect(storageOf(plain)).toStrictEqual({});
    expect(ACTING_PAGES.map((page) => storageOf(page)).at(0)).toStrictEqual({
      "itinerarywatch.acting": JSON.stringify(HAROLD),
    });
    expect(ACTING_PAGES.every(({ nav }) => !nav.includes("Admin"))).toBe(true);
  });

  it("is named for its module, and has faults of its own", () => {
    expect(rule.name).toBe("acting-bar");
    expect(Object.keys(rule.plants)).toStrictEqual(["acting-scrolls", "acting-covers"]);
  });
});
