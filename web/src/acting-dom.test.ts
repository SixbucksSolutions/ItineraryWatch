import { describe, expect, it } from "vitest";

import { type Boxed, followHeight, reveal, type Scrolled, type Styled } from "./acting-dom.ts";

/** A box from `top` to `bottom`. */
function boxed(top: number, bottom: number): Boxed {
  return { getBoundingClientRect: () => ({ top, bottom }) };
}

describe("followHeight", () => {
  it("keeps the root's --bar at the bar's height, and removes it when stopped", () => {
    const set = new Map<string, string>();
    const root: Styled = {
      style: {
        setProperty: (name, value) => {
          set.set(name, value);
        },
        removeProperty: (name) => set.delete(name),
      },
    };
    const bar = { offsetHeight: 60 };
    const changes: (() => void)[] = [];
    let stopped = false;
    const stop = followHeight(bar, root, (changed) => {
      changes.push(changed);
      return () => {
        stopped = true;
      };
    });
    expect(set.get("--bar")).toBe("60px");
    bar.offsetHeight = 253;
    for (const changed of changes) {
      changed();
    }
    expect(set.get("--bar")).toBe("253px");
    stop();
    expect(stopped).toBe(true);
    expect(set.has("--bar")).toBe(false);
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
