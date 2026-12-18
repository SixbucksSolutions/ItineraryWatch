// The watch's form's fields and what the form can tell of them before sending (E0.8-T03-S01,
// E0.12-T03-S02, D2, D99, the mock's agreed 9). RFC 2119 keywords; the capitals are load-bearing.
//
// - **Each fault is said beside its field and in the summary before the form**, each summary line
//   a link to its field, its words the mock's. "At least one search" is tied to the first line's
//   field (agreed 9).
// - **A name is 1 to 100 characters, counted as the API counts them, with no control character**
//   (D99). **A search's address MUST be a whole `https` address on its line's own site.**
// - **Only the lines filled in are sent, trimmed** (D2).
import { type CruiseLine, LINES, type Search, type Watch, type WatchInput } from "./watch-api.ts";

/** The form's fields: the name, and one search a line. */
export type FieldKey = "title" | CruiseLine;

/** One field, with its words beside it. */
export interface FieldView {
  readonly key: FieldKey;
  /** The field's element id, which its error's link names. */
  readonly id: string;
  readonly label: string;
  /** The words under its label, and their element id. */
  readonly help: string;
  readonly helpId: string;
  readonly value: string;
  /** What is wrong with it, or `null`; its element id is `errorId`. */
  readonly error: string | null;
  readonly errorId: string;
  /** Whether it is wrong: `aria-invalid`. */
  readonly invalid: boolean;
  /** The ids of the words that describe it: its help, then its error. */
  readonly describedBy: string;
}

/** One line's search field. */
export interface UrlFieldView extends FieldView {
  readonly key: CruiseLine;
}

/** The form's fields: its name's, and its searches'. */
export interface Fields {
  readonly title: FieldView;
  readonly urls: readonly UrlFieldView[];
}

/** One error in the summary: a link to its field. */
export interface ProblemView {
  /** Its field's element id. */
  readonly field: string;
  readonly href: string;
  readonly text: string;
}

/** What the component moves the focus to after a step, and a count that changes each time. */
export interface FocusView {
  readonly id: string;
  readonly n: number;
}

/** The longest name the API takes, in characters (D99). */
export const MAX_TITLE = 100;

/** Each line's short name and site, as the form's words name them. */
const SITES: Readonly<Record<CruiseLine, { readonly short: string; readonly host: string }>> = {
  celebrity: { short: "Celebrity", host: "www.celebritycruises.com" },
  norwegian: { short: "Norwegian", host: "www.ncl.com" },
};

/** The field `key`, holding `value`, with no error. */
function field<K extends FieldKey>(
  key: K,
  label: string,
  help: string,
  value = "",
): FieldView & { readonly key: K } {
  return {
    key,
    id: `field-${key}`,
    label,
    help,
    helpId: `help-${key}`,
    value,
    error: null,
    errorId: `wrong-${key}`,
    invalid: false,
    describedBy: `help-${key}`,
  };
}

/** `field` with `error`, or with none. */
export function withError<T extends FieldView>(view: T, error: string | null): T {
  return {
    ...view,
    error,
    invalid: error !== null,
    describedBy: error === null ? view.helpId : `${view.helpId} ${view.errorId}`,
  };
}

/** The name's field. */
export const TITLE_FIELD = field(
  "title",
  "Name",
  "Anything you like, such as Caribbean in January 2028.",
);

/** The search fields, one a line, each filled in from `watch`'s search of its line, if any. */
export function urlFields(watch?: Watch): readonly UrlFieldView[] {
  return LINES.map(({ cruiseLine, name }) =>
    field(
      cruiseLine,
      name,
      `An address from ${SITES[cruiseLine].short}'s site`,
      watch?.searches.find((search) => search.cruiseLine === cruiseLine)?.url ?? "",
    ),
  );
}

/** What is wrong with the name `value`, or `null`. */
export function titleError(value: string): string | null {
  const title = value.trim();
  const length = Array.from(title).length;
  if (title === "") {
    return "Give this watch a name.";
  }
  if (length > MAX_TITLE) {
    return `Use a shorter name. This one has ${String(length)} characters, and ${String(MAX_TITLE)} is the most.`;
  }
  return /\p{Cc}/u.test(title) ? "Use a name with no tab or other control character in it." : null;
}

/** What is wrong with `value`, a search's address on `line`'s site, or `null`. */
export function urlError(line: CruiseLine, value: string): string | null {
  const text = value.trim();
  if (text === "") {
    return null;
  }
  let host = "";
  try {
    const url = new URL(text);
    host = url.protocol === "https:" ? url.hostname : "";
  } catch {
    host = "";
  }
  if (host === SITES[line].host) {
    return null;
  }
  return host === ""
    ? "This is not a whole address. It should start with https."
    : `This address is not from ${SITES[line].short}'s site. Search there, then copy the whole address.`;
}

/** The words for a watch with no search, tied to the first line's field. */
export const NO_SEARCH = "Paste the address of at least one search, in this box or the one below.";

/** `view`'s fields, each with what is wrong with it. */
export function checked(view: Fields): Fields {
  const none = view.urls.every((url) => url.value.trim() === "");
  return {
    title: withError(view.title, titleError(view.title.value)),
    urls: view.urls.map((url, index) =>
      withError(url, none && index === 0 ? NO_SEARCH : urlError(url.key, url.value)),
    ),
  };
}

/** The summary of errors: one link a field that is wrong, in the form's order. */
export function problemsOf(fields: readonly FieldView[]): readonly ProblemView[] {
  return fields.flatMap(({ id, label, error }) =>
    error === null
      ? []
      : [
          {
            field: id,
            href: `#${id}`,
            text: `${label}: ${error.charAt(0).toLowerCase()}${error.slice(1)}`,
          },
        ],
  );
}

/** The summary's heading for `n` errors. */
export function problemsHeading(n: number): string {
  if (n === 0) {
    return "";
  }
  return n === 1 ? "1 thing needs putting right" : `${String(n)} things need putting right`;
}

/** What the form sends for `view`, its fields already checked. */
export function inputOf(view: Fields): WatchInput {
  const searches: Search[] = [];
  for (const url of view.urls) {
    const text = url.value.trim();
    if (text !== "") {
      searches.push({ cruiseLine: url.key, url: text });
    }
  }
  return { title: view.title.value.trim(), searches };
}

/**
 * Moves the focus to the element `focus` names, found by `find`, if it is there and `focus` is newer
 * than `applied`, the number of the last focus moved. Returns the number of the last focus moved:
 * the page draws again on every keystroke, and a focus already moved MUST NOT be moved again.
 */
export function focusOn(
  focus: FocusView | null,
  find: (id: string) => { readonly focus: () => void } | null | undefined,
  applied: number,
): number {
  if (focus === null || focus.n <= applied) {
    return applied;
  }
  find(focus.id)?.focus();
  return focus.n;
}

/** An input on the page, as `toField` uses it. */
export interface FieldElement {
  readonly focus: (options: { readonly preventScroll: boolean }) => void;
  readonly closest: (selector: string) => { readonly scrollIntoView: () => void } | null;
}

/**
 * Brings the field of the input `id`, found by `find`, into view, its label and error with it, then
 * moves the focus to the input, as a link in the summary of errors does (the mock's).
 */
export function toField(id: string, find: (id: string) => FieldElement | null | undefined): void {
  const input = find(id);
  input?.focus({ preventScroll: true });
  input?.closest(".field")?.scrollIntoView();
}
