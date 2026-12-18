// Inter, served from `public/fonts/` (E0.12-T02-S02, D207): one variable font, named by its own
// hash, with its licence beside it, preloaded by index.html and drawn with `font-display: optional`.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { fontNameHolds } from "./headers.ts";

const FONTS = new URL("../public/fonts/", import.meta.url);
const NAMES = readdirSync(FONTS);
const WOFF2 = NAMES.filter((name) => name.endsWith(".woff2"));
const FONT = String(WOFF2[0]);
const CSS = readFileSync(new URL("app.css", import.meta.url), "utf8");
const HTML = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const FACES = CSS.match(/@font-face\s*\{[^}]*\}/gu) ?? [];

// Inter 4.1's `web/InterVariable.woff2`, as web/README.md records it.
const INTER_SHA256 = "693b77d4f32ee9b8bfc995589b5fad5e99adf2832738661f5402f9978429a8e3";

describe("the font", () => {
  it("is Inter 4.1's variable font alone, with its licence beside it", () => {
    expect(NAMES.toSorted()).toEqual(["Inter-LICENSE.txt", "InterVariable-693b77d4f32ee9b8.woff2"]);
    const licence = readFileSync(new URL("Inter-LICENSE.txt", FONTS), "utf8");
    expect(licence).toContain("SIL Open Font License, Version 1.1");
  });

  it("is named by its own hash, and is the file web/README.md records", () => {
    for (const name of WOFF2) {
      const sha256 = createHash("sha256")
        .update(readFileSync(new URL(name, FONTS)))
        .digest("hex");
      expect(sha256).toBe(INTER_SHA256);
      expect(fontNameHolds(name, sha256)).toBe(true);
    }
  });

  it("is the one the stylesheet draws, with font-display: optional", () => {
    expect(FACES).toHaveLength(1);
    expect(FACES[0]).toContain(`url("/fonts/${FONT}")`);
    expect(FACES[0]).toContain("font-display: optional;");
    expect(CSS.match(/url\(/gu)).toHaveLength(1);
  });

  it("is preloaded by index.html, as a font, in CORS mode", () => {
    const preload = String(/<link\s+rel="preload"[^>]*>/u.exec(HTML)?.[0]);
    expect(preload).toContain(`href="/fonts/${FONT}"`);
    expect(preload).toContain('as="font"');
    expect(preload).toContain('type="font/woff2"');
    expect(preload).toContain("crossorigin");
  });
});
