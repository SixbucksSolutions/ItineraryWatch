/**
 * The demo page's one escape helper, and the `html` template tag built on it.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - Every value the page shows from a report MUST reach the page through `html` or `escapeHtml`,
 *   since the values come from the cruise lines' and outside services' responses.
 * - `html` MUST escape every value interpolated into it, except a `SafeHtml`, which only `html`
 *   itself makes. Nothing else MAY make a `SafeHtml` from a string.
 * - Every attribute value in a template MUST be in double quotes, so the escaped value cannot end it.
 */

const ENTITIES: Readonly<Record<string, string>> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
};

/** The text with every character that HTML gives a meaning replaced by its entity. */
export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (char) => ENTITIES[char] ?? char);
}

/** The token only this module holds, so that only `html` can make a `SafeHtml`. */
const MADE_BY_HTML: unique symbol = Symbol("made by html");

/** HTML that is already safe: made only by `html`, from a template and escaped values. */
export class SafeHtml {
  readonly #markup: string;

  constructor(token: typeof MADE_BY_HTML, markup: string) {
    if (token !== MADE_BY_HTML) {
      throw new TypeError("Only html makes a SafeHtml");
    }
    this.#markup = markup;
  }

  toString(): string {
    return this.#markup;
  }
}

/** What `html` takes: safe HTML, a value to escape, nothing, or a list of these. */
export type Html = SafeHtml | string | number | boolean | null | undefined | readonly Html[];

function render(value: Html): string {
  if (value instanceof SafeHtml) {
    return value.toString();
  }
  if (value === null || value === undefined) {
    return "";
  }
  if (typeof value === "string" || typeof value === "number" || typeof value === "boolean") {
    return escapeHtml(String(value));
  }
  return value.map(render).join("");
}

/** A template tag: the template's own text as it is, and every interpolated value escaped. */
export function html(strings: TemplateStringsArray, ...values: readonly Html[]): SafeHtml {
  let markup = strings[0] ?? "";
  values.forEach((value, index) => {
    markup += render(value) + (strings[index + 1] ?? "");
  });
  return new SafeHtml(MADE_BY_HTML, markup);
}
