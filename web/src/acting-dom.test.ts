import { describe, expect, it } from "vitest";

import {
  type Boxed,
  followHeight,
  holdHeight,
  reveal,
  type Scrolled,
  type Styled,
} from "./acting-dom.ts";
import { ignore } from "./testing.ts";

/** A box from `top` to `bottom`. */
function boxed(top: number, bottom: number): Boxed {
  return { getBoundingClientRect: () => ({ top, bottom }) };
}

/** A size watch that never fires. */
function watch(): () => void {
  return ignore;
}

/** An element whose custom properties are kept in `set`. */
function styledOf(): { readonly set: Map<string, string>; readonly styled: Styled } {
  const set = new Map<string, string>();
  const styled: Styled = {
    style: {
      setProperty: (name, value) => {
        set.set(name, value);
      },
      removeProperty: (name) => set.delete(name),
      getPropertyValue: (name) => set.get(name) ?? "",
    },
  };
  return { set, styled };
}

describe("followHeight", () => {
  it("keeps the root's --bar at the bar's height, tells each, and removes it when stopped", () => {
    const { set, styled: root } = styledOf();
    const bar = { offsetHeight: 60 };
    const changes: (() => void)[] = [];
    const heard: number[] = [];
    let stopped = false;
    const stop = followHeight(
      bar,
      root,
      (changed) => {
        changes.push(changed);
        return () => {
          stopped = true;
        };
      },
      (height) => {
        heard.push(height);
      },
    );
    expect(set.get("--bar")).toBe("60px");
    bar.offsetHeight = 253;
    for (const changed of changes) {
      changed();
    }
    expect(set.get("--bar")).toBe("253px");
    stop();
    expect(stopped).toBe(true);
    expect(set.has("--bar")).toBe(false);
    expect(heard).toStrictEqual([60, 253]);
  });

  it("leaves --bar alone when stopped after the note in the bar's place has set it", () => {
    const { set, styled: root } = styledOf();
    const stopBar = followHeight({ offsetHeight: 60 }, root, watch, ignore);
    const stopNote = followHeight({ offsetHeight: 140 }, root, watch, ignore);
    stopBar();
    expect(set.get("--bar")).toBe("140px");
    stopNote();
    expect(set.has("--bar")).toBe(false);
  });
});

describe("holdHeight", () => {
  it("holds the note that takes the bar's place at the bar's last height", () => {
    const { set, styled } = styledOf();
    holdHeight(styled, 60);
    expect(set.get("--held")).toBe("60px");
  });

  it("holds nothing when the bar was never measured", () => {
    const { set, styled } = styledOf();
    holdHeight(styled, 0);
    expect(set.size).toBe(0);
  });
});

describe("reveal", () => {
  it("scrolls the list, and only it, by the least that shows the option whole", () => {
    const scrolled: number[] = [];
    const list: Scrolled = {
      ...boxed(100, 300),
      scrollBy: (_left, top) => {
        scrolled.push(top);
      },
    };
    reveal(list, boxed(320, 372));
    reveal(list, boxed(80, 132));
    reveal(list, boxed(150, 202));
    reveal(list, null);
    expect(scrolled).toStrictEqual([72, -20]);
  });
});
