import { describe, expect, it } from "vitest";

import {
  ActAs,
  type ActAsView,
  chosenOf,
  CLOSED,
  type KeyPress,
  optionId,
  optionsOf,
} from "./act-as.ts";
import { type Geometry, mostOf, placement } from "./act-as-place.ts";
import { countWords, noneWords, wrongWords } from "./act-as-words.ts";
import type { AdminUser } from "./admin-api.ts";
import { USERS_ANSWER } from "./admin-fixtures.ts";

const [ARNOLD, HAROLD, LONG]: readonly [AdminUser, AdminUser, AdminUser] = USERS_ANSWER.users;
const PEOPLE: readonly AdminUser[] = USERS_ANSWER.users;

interface Driven {
  readonly who: ActAs;
  readonly views: ActAsView[];
  readonly acted: AdminUser[];
  readonly said: string[];
}

/** The field over `people`, with every hook it calls recorded. */
function driven(people: readonly AdminUser[] = PEOPLE): Driven {
  const views: ActAsView[] = [];
  const acted: AdminUser[] = [];
  const said: string[] = [];
  const who = new ActAs(people, {
    show: (view) => {
      views.push(view);
    },
    place: () => {
      said.push("place");
    },
    reveal: (index) => {
      said.push(`reveal ${index}`);
    },
    focus: () => {
      said.push("focus");
    },
    act: (person) => {
      acted.push(person);
    },
  });
  return { who, views, acted, said };
}

/** A key press, and whether its default was stopped. */
function press(key: string, altKey = false): KeyPress & { readonly stopped: () => boolean } {
  let stopped = false;
  return {
    key,
    altKey,
    isComposing: false,
    preventDefault: () => {
      stopped = true;
    },
    stopped: () => stopped,
  };
}

function submission(): { readonly preventDefault: () => void; readonly prevented: () => boolean } {
  let prevented = false;
  return {
    preventDefault: () => {
      prevented = true;
    },
    prevented: () => prevented,
  };
}

describe("the matching", () => {
  it("narrows to the addresses holding what was typed anywhere in them, in any case", () => {
    expect(optionsOf(PEOPLE, " OLD", false)).toStrictEqual([
      { id: ARNOLD.id, email: ARNOLD.email, before: "arn", hit: "old", after: "@example.org" },
      { id: HAROLD.id, email: HAROLD.email, before: "har", hit: "old", after: "@example.com" },
    ]);
    expect(optionsOf(PEOPLE, "Whitcombe", false).map(({ hit }) => hit)).toStrictEqual([
      "whitcombe",
    ]);
    expect(optionsOf(PEOPLE, "zebra", false)).toStrictEqual([]);
  });

  it("lists everyone, with no match, when nothing is typed or all are asked for", () => {
    for (const options of [optionsOf(PEOPLE, "", false), optionsOf(PEOPLE, "old", true)]) {
      expect(options.map(({ before, hit }) => [before, hit])).toStrictEqual(
        PEOPLE.map(({ email }) => [email, ""]),
      );
    }
  });

  it("chooses a person only while the field holds their whole address, in any case", () => {
    expect(chosenOf(PEOPLE, "  HAROLD@example.com ")).toBe(HAROLD);
    expect(chosenOf(PEOPLE, "harold")).toBeNull();
    expect(chosenOf(PEOPLE, "")).toBeNull();
  });

  it("says how many, or that none has what was typed, in the mock's words", () => {
    expect(countWords(3, "", false)).toBe("3 people to choose from.");
    expect(countWords(1, "x", true)).toBe("1 person to choose from.");
    expect(countWords(2, "old", false)).toBe("2 people match.");
    expect(countWords(1, "whit", false)).toBe("1 person matches.");
    expect(countWords(0, " zebra ", false)).toBe("No address has “zebra” in it.");
    expect(noneWords("zebra")).toBe("No address has “zebra” in it.");
  });

  it("says why nobody was acted as, in the mock's words", () => {
    expect(wrongWords("  ")).toBe("Choose a person from the list first.");
    expect(wrongWords(" harold ")).toBe(
      "“harold” is not a whole address. Choose a person from the list.",
    );
  });
});

describe("ActAs", () => {
  it("starts with nobody chosen and the list closed", () => {
    expect(driven().who.view).toStrictEqual(CLOSED);
    expect(CLOSED.chosen).toBeNull();
  });

  it("opens the list on what is typed, marking a lone match, and places it", () => {
    const { who, said } = driven();
    who.type("whit");
    expect(who.view).toEqual(
      expect.objectContaining({ open: true, marked: 0, none: null, count: "1 person matches." }),
    );
    expect(who.view.options.map(({ id }) => id)).toStrictEqual([LONG.id]);
    expect(said).toStrictEqual(["place", "reveal 0"]);
  });

  it("says when no address holds what was typed, its list empty", () => {
    const { who } = driven();
    who.type("zebra");
    expect(who.view).toEqual(
      expect.objectContaining({ open: true, options: [], none: "No address has “zebra” in it." }),
    );
  });

  it("only fills the field when an option is chosen, and gives the field the focus", () => {
    const { who, acted, said } = driven();
    who.type("old");
    who.choose(1);
    expect(who.view).toEqual(
      expect.objectContaining({ text: HAROLD.email, chosen: HAROLD, open: false, marked: -1 }),
    );
    expect(acted).toStrictEqual([]);
    expect(said.at(-1)).toBe("focus");
    who.choose(9);
    expect(who.view.chosen).toBe(HAROLD);
  });

  it("opens on everyone when the field is clicked holding a whole address, marking that one", () => {
    const { who } = driven();
    who.type(HAROLD.email.toUpperCase());
    who.close();
    who.click();
    expect(who.view.options).toHaveLength(3);
    expect(who.view.marked).toBe(1);
    expect(who.view.count).toBe("3 people to choose from.");
    // A click on an open list changes nothing.
    const before = who.view;
    who.click();
    expect(who.view).toBe(before);
  });

  it("opens with Down on the first and with Up on the last, and Alt with Down on none", () => {
    const down = driven();
    const key = press("ArrowDown");
    down.who.key(key);
    expect(key.stopped()).toBe(true);
    expect(down.who.view.marked).toBe(0);
    const up = driven();
    up.who.key(press("ArrowUp"));
    expect(up.who.view.marked).toBe(2);
    const alt = driven();
    alt.who.key(press("ArrowDown", true));
    expect(alt.who.view).toEqual(expect.objectContaining({ open: true, marked: -1 }));
  });

  it("moves through the open list with Down and Up, round from one end to the other", () => {
    const { who } = driven();
    who.key(press("ArrowDown", true));
    who.key(press("ArrowUp"));
    expect(who.view.marked).toBe(2);
    who.key(press("ArrowDown"));
    expect(who.view.marked).toBe(0);
    who.key(press("ArrowUp"));
    expect(who.view.marked).toBe(2);
  });

  it("does nothing with the arrows on an open list with no options", () => {
    const { who } = driven();
    who.type("zebra");
    who.key(press("ArrowDown"));
    expect(who.view.marked).toBe(-1);
  });

  it("chooses the marked person with Enter, and never switches or sends the form", () => {
    const { who, acted } = driven();
    who.type("old");
    const idle = press("Enter");
    who.key(press("ArrowDown"));
    who.key(idle);
    expect(idle.stopped()).toBe(true);
    expect(who.view.chosen).toBe(ARNOLD);
    expect(acted).toStrictEqual([]);
    // Enter with the list closed still sends nothing.
    const closed = press("Enter");
    who.key(closed);
    expect(closed.stopped()).toBe(true);
    expect(acted).toStrictEqual([]);
  });

  it("closes the list with Escape, Tab, the focus leaving or a press outside it", () => {
    const { who } = driven();
    who.type("o");
    const escapeKey = press("Escape");
    who.key(escapeKey);
    expect(escapeKey.stopped()).toBe(true);
    expect(who.view.open).toBe(false);
    const again = press("Escape");
    who.key(again);
    expect(again.stopped()).toBe(false);
    who.type("o");
    const tab = press("Tab");
    who.key(tab);
    expect(tab.stopped()).toBe(false);
    expect(who.view.open).toBe(false);
    who.type("o");
    who.press(false);
    expect(who.view.open).toBe(true);
    who.press(true);
    expect(who.view.open).toBe(false);
    who.type("o");
    who.close();
    expect(who.view.open).toBe(false);
  });

  it("leaves other keys, and keys while composing, to the browser", () => {
    const { who } = driven();
    const letter = press("a");
    who.key(letter);
    expect(letter.stopped()).toBe(false);
    const composing = { ...press("ArrowDown"), isComposing: true };
    who.key(composing);
    expect(who.view.open).toBe(false);
  });

  it("acts as the person chosen alone, from Act as this person", () => {
    const { who, acted } = driven();
    who.type(` ${HAROLD.email} `);
    const event = submission();
    who.submit(event);
    expect(event.prevented()).toBe(true);
    expect(acted).toStrictEqual([HAROLD]);
    expect(who.view.open).toBe(false);
  });

  it("says why, beside the field, when nobody is chosen, and clears it once someone is", () => {
    const { who, acted, said } = driven();
    who.submit(submission());
    expect(who.view.wrong).toBe("Choose a person from the list first.");
    who.type("harold");
    who.submit(submission());
    expect(who.view.wrong).toBe("“harold” is not a whole address. Choose a person from the list.");
    expect(said.at(-1)).toBe("focus");
    // Still not whole: the words stay.
    who.type("harold@");
    expect(who.view.wrong).not.toBeNull();
    who.type(HAROLD.email);
    expect(who.view.wrong).toBeNull();
    expect(acted).toStrictEqual([]);
  });

  it("names each option for aria-activedescendant", () => {
    expect(optionId(2)).toBe("who-option-2");
  });
});

describe("placement", () => {
  const rem = 16;
  const at = (over: Partial<Geometry>): Geometry => ({
    labelTop: 200,
    fieldTop: 280,
    fieldBottom: 336,
    viewTop: 0,
    viewHeight: 844,
    wanted: 3 * 52 + 4,
    rem,
    ...over,
  });

  it("moves nothing when the list fits below the field, and lets it take the room left", () => {
    expect(placement(at({}))).toStrictEqual({ scroll: 0, most: 18.125 * rem });
  });

  it("moves the page up by what is missing, keeping the label in view", () => {
    const { scroll, most } = placement(at({ labelTop: 600, fieldTop: 680, fieldBottom: 736 }));
    // Room was 844 - 736 - 20 = 88, and 160 is wanted: 72 more.
    expect(scroll).toBe(72);
    expect(most).toBe(160);
  });

  it("moves the label back into view when it is above the window", () => {
    expect(placement(at({ labelTop: -40, fieldTop: 40, fieldBottom: 96 })).scroll).toBe(-56);
  });

  it("puts the field at the top when there is no room for its label too", () => {
    // A phone's keyboard leaves 200px: the field goes 16px from the top.
    const { scroll, most } = placement(
      at({ labelTop: 60, fieldTop: 140, fieldBottom: 252, viewHeight: 200 }),
    );
    expect(scroll).toBe(140 - 16);
    expect(most).toBe(Math.max(3.5 * rem, 200 - (252 - 124) - 20));
  });

  it("keeps the list between 3.5rem and 18.125rem", () => {
    expect(mostOf(at({ viewHeight: 340 }))).toBe(3.5 * rem);
    expect(mostOf(at({ viewHeight: 4000 }))).toBe(18.125 * rem);
  });
});
