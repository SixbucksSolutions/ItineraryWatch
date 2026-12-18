// The look check's rule of "Nothing changed" (E0.12-T03-S01, D257), ported from the mock's
// `check.mjs`, "'Nothing changed' carries its date, and never stands where a check failed or has
// stopped". RFC 2119 keywords; the capitals are load-bearing.
//
// - **"Nothing changed" MUST carry the day it is true of**, `YYYY-MM-DD` (the rulings, 6).
// - **It MUST NOT stand on a page that says checks have stopped**, which the page says with its
//   checks-stopped panel, `.note.stopped`, **nor beside a check that failed**: in the same row's
//   facts (`.facts`), or anywhere on a page whose answer is not in rows, a line marked
//   `.failed-check` (the rulings, 4 and 5). The mock read its own state; the app's is read from
//   the page.
import type { PageSpec, Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** A "Nothing changed" on the page: its words, whether it has its day, and whether it is doubted. */
export interface Said {
  readonly text: string;
  readonly dated: boolean;
  /** Whether checks have stopped, or a check failed beside it. */
  readonly doubt: boolean;
}

/** Each "Nothing changed" the page says. Runs in the page: self-contained. */
function measure(): readonly Said[] {
  const main = document.querySelector("main");
  const stopped = main?.querySelector(".note.stopped") !== null;
  const said: Said[] = [];
  for (const element of main?.querySelectorAll("p, .facts > span") ?? []) {
    const text = (element.textContent ?? "").trim();
    if (/nothing changed/iu.test(text)) {
      const scope = element.closest(".facts") ?? main;
      said.push({
        text: text.slice(0, 60),
        dated: /\d{4}-\d{2}-\d{2}/u.test(text),
        doubt: stopped || scope?.querySelector(".failed-check") !== null,
      });
    }
  }
  return said;
}

/** Each "Nothing changed" with no day, or said where checks stopped or a check failed. */
export function judge(said: readonly Said[], _page: PageSpec, _size: Size): readonly string[] {
  return said.flatMap(({ text, dated, doubt }) => [
    ...(dated ? [] : [`"Nothing changed" with no day: "${text}"`]),
    ...(doubt ? [`"Nothing changed" where a check failed or checks have stopped: "${text}"`] : []),
  ]);
}

/** "Nothing changed" with no day. Runs in the page: self-contained. */
function plantNothingChanged(): void {
  document.querySelector("main")?.insertAdjacentHTML("beforeend", "<p>Nothing changed.</p>");
}

/** "Nothing changed", with its day, beside a check that failed. Runs in the page: self-contained. */
function plantNothingDoubted(): void {
  document
    .querySelector("main")
    ?.insertAdjacentHTML(
      "beforeend",
      '<p class="facts"><span class="failed-check">A check failed.</span><span>Nothing changed on 2028-12-01.</span></p>',
    );
}

export const rule = ruleOf<readonly Said[]>({
  name: "nothing-changed",
  measure,
  judge,
  plants: { "nothing-changed": plantNothingChanged, "nothing-doubted": plantNothingDoubted },
});
