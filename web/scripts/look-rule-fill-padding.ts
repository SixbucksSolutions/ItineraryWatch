// The look check's rule of words inside their fill (E0.12-T03-S01, D257), ported from the mock's
// `check.mjs`, "Words keep inside the padding of their fill". RFC 2119 keywords; the capitals are
// load-bearing.
//
// - **No line of words in a fill, a panel (`.panel`), a changed day (`.day.changed`) or a message
//   (`.note`), MAY reach into the fill's right padding** (by more than 0.6px).
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** A line of words that reaches into its fill's padding, and by how much, in px. */
export interface IntoPadding {
  readonly text: string;
  readonly by: number;
}

/** Each line that reaches into its fill's right padding. Runs in the page: self-contained. */
function measure(): readonly IntoPadding[] {
  const into: IntoPadding[] = [];
  const range = document.createRange();
  for (const fill of document.querySelectorAll("main .panel, main .day.changed, main .note")) {
    const box = fill.getBoundingClientRect();
    const edge = box.right - Number(getComputedStyle(fill).paddingRight.slice(0, -2));
    const words = document.createTreeWalker(fill, NodeFilter.SHOW_TEXT);
    for (let node = words.nextNode(); node !== null; node = words.nextNode()) {
      const text = (node.textContent ?? "").trim();
      if (text === "" || node.parentElement?.closest(".hidden-text") !== null) {
        continue;
      }
      range.selectNodeContents(node);
      for (const line of range.getClientRects()) {
        if (line.width > 1 && line.right > edge + 0.6) {
          into.push({ text: text.slice(0, 40), by: line.right - edge });
        }
      }
    }
  }
  return into;
}

/** Each line of words in a fill's padding. */
export function judge(
  into: readonly IntoPadding[],
  _page: PageSpec,
  _size: Size,
): readonly string[] {
  return into.map(
    ({ text, by }) => `Words run ${by.toFixed(1)}px into their fill's padding: "${text}"`,
  );
}

/** A message whose words run into its padding. Runs in the page: self-contained. */
function plantFillPadding(): void {
  const main = document.querySelector("main");
  main?.insertAdjacentHTML(
    "beforeend",
    '<div class="note"><p>Planted words that run on long enough to fill each line of the message whole, and on into its padding on the right.</p></div>',
  );
  const words = main?.lastElementChild?.querySelector("p");
  words?.style.setProperty("max-width", "none", "important");
  words?.style.setProperty("margin-right", "-1.25rem", "important");
  // Every line but the last then ends at the words' right edge, inside the padding.
  words?.style.setProperty("text-align", "justify", "important");
  words?.style.setProperty("text-wrap", "wrap", "important");
}

export const rule = ruleOf<readonly IntoPadding[]>({
  name: "fill-padding",
  measure,
  judge,
  plants: { "fill-padding": plantFillPadding },
});
