// The look check's `select-text` rule (D257, E0.12-T03-S04). RFC 2119 keywords; the capitals are
// load-bearing.
//
// Ported from the mock's `check.mjs`, whose rule reads: **the text a `select` shows as chosen
// MUST NOT be cut off.** A `select` does not wrap, so a place name longer than its box is clipped
// without a sign. The rule measures the chosen option's text, set in the select's own font on one
// line, against the select's width less its padding, and reports each select whose text is wider.
//
// - **It looks in `main`**, as the mock does: the page's own selects, not the shell's.
// - **`measure` runs in the page** and is self-contained; `judge` is pure.
import { ruleOf } from "./look-rule.ts";

/** A select's chosen text, how wide it sets on one line, and the room the select gives it. */
export interface SelectSample {
  readonly text: string;
  readonly width: number;
  readonly room: number;
}

/** The finding for a select whose chosen text is wider than its room, else none. */
export function judge(samples: readonly SelectSample[]): readonly string[] {
  return samples
    .filter(({ width, room }) => width > room)
    .map(({ text }) => `A select's chosen text is cut off: "${text}"`);
}

export const rule = ruleOf<readonly SelectSample[]>({
  name: "select-text",
  measure: () => {
    const main = document.querySelector("main") ?? document.body;
    const samples: { text: string; width: number; room: number }[] = [];
    for (const select of main.querySelectorAll("select")) {
      // A computed padding is always in px.
      const style = getComputedStyle(select);
      const text = select.selectedOptions[0]?.textContent ?? "";
      const probe = document.createElement("span");
      probe.textContent = text;
      probe.style.cssText = `position:absolute;white-space:nowrap;font:${style.font}`;
      document.body.append(probe);
      samples.push({
        text,
        width: probe.getBoundingClientRect().width,
        room:
          select.clientWidth -
          Number(style.paddingLeft.replace("px", "")) -
          Number(style.paddingRight.replace("px", "")),
      });
      probe.remove();
    }
    return samples;
  },
  judge: (samples) => judge(samples),
  plants: {
    // A select too narrow for its chosen text, as a long place name in a phone's column would be.
    "select-cut": () => {
      for (const select of document.querySelectorAll<HTMLSelectElement>("main select")) {
        select.style.width = "4rem";
        select.style.maxWidth = "4rem";
      }
    },
  },
});
