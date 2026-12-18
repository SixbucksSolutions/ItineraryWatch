// The look check's rule of whole dates (E0.12-T03-S01, D257), ported from the mock's `check.mjs`,
// "A date, a date with its time, or a labelled time is whole wherever the line could hold it".
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **A date (`time`), a weekday with its date (`.wd`), a labelled time (`.chunk`) and any other
//   piece that MUST NOT part (`.nb`) MUST stand on one line wherever its block could hold it
//   whole.** One drawn on lines more than 12px apart, whose width on one line is within its
//   block's, is a finding.
// - **At 200% text, a weekday MAY stand on the line above its date** (`.wd` but not `.dt`), but
//   not under a sailing's "Departs" (`.leaves`).
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** A piece that MUST NOT part, drawn on more than one line. */
export interface Parted {
  readonly text: string;
  /** Its width on one line, and its block's room inside its padding, in px. */
  readonly needs: number;
  readonly room: number;
  /** Whether it is a weekday with its date that MAY part at 200% text. */
  readonly weekday: boolean;
}

/** Each date, time or chunk drawn on more than one line. Runs in the page: self-contained. */
function measure(): readonly Parted[] {
  const parted: Parted[] = [];
  const range = document.createRange();
  for (const element of document.querySelectorAll<HTMLElement>(
    ".app .wd, .app .chunk, .app .nb, .app time",
  )) {
    range.selectNodeContents(element);
    const tops: number[] = [];
    for (const box of range.getClientRects()) {
      if (box.width > 1) {
        tops.push(box.top);
      }
    }
    const parent = element.parentElement;
    if (tops.length > 0 && Math.max(...tops) - Math.min(...tops) >= 12 && parent !== null) {
      let block: HTMLElement = parent;
      while (getComputedStyle(block).display.startsWith("inline") && block.parentElement !== null) {
        block = block.parentElement;
      }
      const style = getComputedStyle(block);
      const room =
        block.clientWidth -
        Number(style.paddingLeft.slice(0, -2)) -
        Number(style.paddingRight.slice(0, -2));
      const copy = element.cloneNode(true);
      if (copy instanceof HTMLElement) {
        copy.style.cssText = "position:absolute;white-space:nowrap;width:max-content";
        parent.append(copy);
        const needs = copy.getBoundingClientRect().width;
        copy.remove();
        parted.push({
          text: (element.textContent ?? "").trim().slice(0, 40),
          needs,
          room,
          weekday: element.matches(".wd:not(.dt)") && element.closest(".leaves") === null,
        });
      }
    }
  }
  return parted;
}

/** Each piece parted where its block could hold it; a weekday at 200% text MAY part. */
export function judge(parted: readonly Parted[], _page: PageSpec, size: Size): readonly string[] {
  return parted
    .filter((piece) => !(size.zoom === 2 && piece.weekday) && piece.needs <= piece.room)
    .map(
      (piece) =>
        `"${piece.text}" is on two lines, needing ${String(Math.round(piece.needs))}px of ${String(Math.round(piece.room))}px`,
    );
}

/** A date in the page, let part in a narrow box. Runs in the page: self-contained. */
function plantDateBroken(): void {
  const main = document.querySelector("main");
  main?.insertAdjacentHTML("afterbegin", "<p>Planted on <time>2028-01-16</time></p>");
  const time = main?.querySelector<HTMLElement>("time");
  time?.style.setProperty("display", "inline-block");
  time?.style.setProperty("width", "3em");
  time?.style.setProperty("white-space", "normal");
  time?.style.setProperty("word-break", "break-all");
}

export const rule = ruleOf<readonly Parted[]>({
  name: "date-whole",
  measure,
  judge,
  plants: { "date-broken": plantDateBroken },
});
