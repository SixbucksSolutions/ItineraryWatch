import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { visibleText } from "./visible-text.ts";

const PRIVACY = readFileSync(new URL("pages/Privacy.svelte", import.meta.url), "utf8");

/**
 * `pages/privacy-on-main.txt` is `visibleText` of `Privacy.svelte` as `origin/main` held it at
 * f6565a6, before E0.12-T03-S04 restructured it (D120 10, D132: the policy's words MUST NOT
 * change). It was made once, from that commit's file, with this module:
 *
 *     git show f6565a6:web/src/pages/Privacy.svelte > Privacy.main.svelte
 *     node -e 'import("./src/visible-text.ts").then(({visibleText}) =>
 *       process.stdout.write(visibleText(require("fs").readFileSync("Privacy.main.svelte", "utf8")) + "\n"))'
 *       > src/pages/privacy-on-main.txt
 *
 * It was made again once, from E0.12-T03-S05's page, the same way, for D258's approved words for
 * acting as another user and the effective date they set; its diff holds that change alone. It
 * MUST NOT be made again from a later version of the page without words Terry approved.
 */
const ON_MAIN = readFileSync(new URL("pages/privacy-on-main.txt", import.meta.url), "utf8");

describe("the privacy policy's words (D120 10, D132)", () => {
  it("are, as a browser draws them, exactly those of origin/main's page", () => {
    expect(`${visibleText(PRIVACY)}\n`).toBe(ON_MAIN);
  });

  it("is a test that sees a space drawn before a full stop", () => {
    const spaced = PRIVACY.replace("</span>. ItineraryWatch", "</span> . ItineraryWatch");
    expect(spaced).not.toBe(PRIVACY);
    expect(`${visibleText(spaced)}\n`).not.toBe(ON_MAIN);
  });

  it("is a test that sees a changed word", () => {
    const changed = PRIVACY.replace("by invitation only", "by invitation alone");
    expect(changed).not.toBe(PRIVACY);
    expect(`${visibleText(changed)}\n`).not.toBe(ON_MAIN);
  });
});

describe("visibleText", () => {
  it("does not count the source's indentation, nor the blocks that wrap a block", () => {
    expect(visibleText("<div><p>One\n      two.</p></div>")).toBe(
      visibleText("<section><div><p>One two.</p></div></section>"),
    );
  });

  it("counts a space an inline element leaves before what follows it", () => {
    expect(visibleText("<p>At <b>x</b>.</p>")).toBe("At x.");
    expect(visibleText("<p>At <b>x</b> .</p>")).toBe("At x .");
  });

  it("puts each block on a line of its own", () => {
    expect(visibleText("<h1>A</h1><p>B <i>c</i></p><ul><li>D</li><li>E</li></ul>")).toBe(
      "A\nB c\nD\nE",
    );
  });
});
