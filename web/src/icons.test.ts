import { describe, expect, it } from "vitest";

import { type Icon, ICONS } from "./icons.ts";

/** The dots of `icon` that reach outside its square box. */
function outside(icon: Icon): readonly unknown[] {
  const size = Number(icon.viewBox.split(" ")[2]);
  return icon.dots.filter(({ cx, cy, r }) => Math.min(cx, cy) < r || Math.max(cx, cy) + r > size);
}

describe("ICONS", () => {
  it.each(Object.entries(ICONS))(
    "draws %s in a square box, with at least one stroke",
    (_, icon) => {
      const [x, y, width, height] = icon.viewBox.split(" ").map(Number);
      expect([x, y]).toEqual([0, 0]);
      expect(width).toBe(height);
      expect(icon.paths.length).toBeGreaterThan(0);
      for (const d of icon.paths) {
        expect(d).toMatch(/^M[\d.\s,a-zA-Z-]+$/u);
      }
    },
  );

  it("keeps every dot inside its box", () => {
    expect(Object.values(ICONS).flatMap((icon) => outside(icon))).toEqual([]);
  });
});
