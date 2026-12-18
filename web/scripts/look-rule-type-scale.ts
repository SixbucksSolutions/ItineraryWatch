// The look check's rule of the type scale (E0.12-T03-S01, D257), ported from the mock's
// `check.mjs`, "The type scale: each text is the size meant at this width", against
// `web/README.md`'s design system. RFC 2119 keywords; the capitals are load-bearing.
//
// - **The page, the header, the footer, a soft line and a row's facts MUST be the body's size**:
//   20px, or 22px from 60rem of room, in the unit of the width (`look.ts`' `bodyOf`: 24.75px at
//   2560, twice 20 at 200% text on a phone).
// - **From 60rem of room, each class MUST be its own size, in the same unit**: a tag and an
//   address 19px, a lead 26px, an `h2` (but a row's name) 30px, a button 22px, and an `h3`, a
//   day's place, a sailing row's name and a field's label 24px. An address inside a sentence,
//   `.address.inline` (the privacy policy's, E0.12-T03-S04), keeps the sentence's size and is not
//   held to an address's.
import { bodyOf, type PageSpec, type Size } from "./look.ts";
import { ruleOf } from "./look-rule.ts";

/** The groups of texts, each with the size it is meant to be at 22px, from 60rem of room. */
export const GROUPS: readonly { readonly selector: string; readonly wide: number }[] = [
  {
    selector:
      "main, footer, .site, main p.soft:not(.lead, .day .date), .facts > span:not(.tag, .leaves)",
    wide: 22,
  },
  { selector: ".app .tag, .app .address:not(.inline)", wide: 19 },
  { selector: ".app .lead", wide: 26 },
  { selector: ".app h2:not(.name)", wide: 30 },
  { selector: ".app .button", wide: 22 },
  { selector: ".app h3, .day .place, .rows.sailings .name, .app label[for]", wide: 24 },
];

/** A drawn text of one of `GROUPS`, by the group's index, with its size in px. */
export interface Sized {
  readonly group: number;
  readonly what: string;
  readonly size: number;
}

/** Each drawn element of each group, and its size. Runs in the page: self-contained. */
function measure(): readonly Sized[] {
  // `GROUPS`' selectors, in its order: the page cannot read the module.
  const selectors = [
    "main, footer, .site, main p.soft:not(.lead, .day .date), .facts > span:not(.tag, .leaves)",
    ".app .tag, .app .address:not(.inline)",
    ".app .lead",
    ".app h2:not(.name)",
    ".app .button",
    ".app h3, .day .place, .rows.sailings .name, .app label[for]",
  ];
  const sized: Sized[] = [];
  for (const [group, selector] of selectors.entries()) {
    for (const element of document.querySelectorAll(selector)) {
      if (element.getClientRects().length > 0) {
        const words = (element.textContent ?? "").trim().slice(0, 30);
        sized.push({
          group,
          what: `${[element.tagName.toLowerCase(), ...element.classList].join(".")} "${words}"`,
          size: Number(getComputedStyle(element).fontSize.slice(0, -2)),
        });
      }
    }
  }
  return sized;
}

/** Each text not the size meant at `size`, to 0.1px; the classes' own sizes only when wide. */
export function judge(sized: readonly Sized[], _page: PageSpec, size: Size): readonly string[] {
  const body = bodyOf(size);
  const wide = body > 20 * size.zoom + 0.1;
  const unit = body / (wide ? 22 : 20);
  return sized.flatMap(({ group, what, size: px }) => {
    const meant = group === 0 ? (wide ? 22 : 20) : wide ? GROUPS[group]?.wide : undefined;
    return meant === undefined || Math.abs(px - meant * unit) <= 0.1
      ? []
      : [`${what} is ${String(px)}px, not ${(meant * unit).toFixed(2)}px`];
  });
}

/** The footer, a size off the scale. Runs in the page: self-contained. */
function plantTypeScale(): void {
  document
    .querySelector<HTMLElement>("footer")
    ?.style.setProperty("font-size", "1.3rem", "important");
}

export const rule = ruleOf<readonly Sized[]>({
  name: "type-scale",
  measure,
  judge,
  plants: { "type-scale": plantTypeScale },
});
