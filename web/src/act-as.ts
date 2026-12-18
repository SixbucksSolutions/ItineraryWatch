// Whom to act as, on `/admin` (E0.12-T03-S05; D212, D214, the mock): one field with a list, the
// ARIA Authoring Practices' "Editable Combobox With List Autocomplete", and "Act as this person".
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **Typing narrows the list to the addresses that hold what was typed anywhere in them, in any
//   case** (D214), and the match is heavier and underlined (yellow is for news).
// - **The field's text is all there is to know: a person is chosen while it holds their whole
//   address**, in any case and with spaces around it, however it got there; a line under the field
//   says who, whole. **Choosing from the list only fills the field.**
// - **"Act as this person" alone switches** (D214), and Enter in the field never does: with nobody
//   chosen it says why, beside the field.
// - **The keys are the pattern's**: Down and Up open the list and move through it, Alt with Down
//   opens it with nothing marked, Enter chooses the marked person, Escape closes the list, and Tab
//   closes it and moves on. The list opens on everyone when the field holds a whole address.
// - **The list always opens downward, and scrolls inside itself**; the page moves up if it must,
//   keeping the field's label in view where it can (`act-as-place.ts`).
// - **Its words are the mock's**, in `act-as-words.ts`.
import type { AdminUser } from "./admin-api.ts";
import { countWords, noneWords, typedOf, wrongWords } from "./act-as-words.ts";

/** One option of the list: the person, and their address in three parts, the match in the middle. */
export interface OptionView {
  readonly id: string;
  readonly email: string;
  readonly before: string;
  readonly hit: string;
  readonly after: string;
}

/** The field and its list, as drawn. */
export interface ActAsView {
  /** The field's text, as typed or filled. */
  readonly text: string;
  /** Whether the list is open: its options, or the words for no match. */
  readonly open: boolean;
  readonly options: readonly OptionView[];
  /** The words for no match, while the list is open on none; else `null`. */
  readonly none: string | null;
  /** The option the arrow keys are on, or -1. */
  readonly marked: number;
  /** The person the field names whole, or `null`. */
  readonly chosen: AdminUser | null;
  /** Why "Act as this person" did nothing, or `null`. */
  readonly wrong: string | null;
  /** What a screen reader is told of the list: how many it holds, or the words for none. */
  readonly count: string;
}

/** The person whose whole address `text` holds, in any case, or `null`. */
export function chosenOf(people: readonly AdminUser[], text: string): AdminUser | null {
  const typed = typedOf(text);
  return people.find(({ email }) => email.toLowerCase() === typed) ?? null;
}

/**
 * The options for `text`: each person whose address holds it anywhere, in any case, with the match
 * apart; or everyone, with no match, when `all` or nothing is typed.
 */
export function optionsOf(
  people: readonly AdminUser[],
  text: string,
  all: boolean,
): readonly OptionView[] {
  const typed = all ? "" : typedOf(text);
  return people.flatMap(({ id, email }) => {
    const at = email.toLowerCase().indexOf(typed);
    if (at < 0) {
      return [];
    }
    const end = at + typed.length;
    return typed === ""
      ? [{ id, email, before: email, hit: "", after: "" }]
      : [
          {
            id,
            email,
            before: email.slice(0, at),
            hit: email.slice(at, end),
            after: email.slice(end),
          },
        ];
  });
}

/** The field with nothing typed, its list closed. */
export const CLOSED: ActAsView = {
  text: "",
  open: false,
  options: [],
  none: null,
  marked: -1,
  chosen: null,
  wrong: null,
  count: "",
};

/** The id of the option at `index`, for `aria-activedescendant`. */
export function optionId(index: number): string {
  return `who-option-${index}`;
}

/** What a key in the field asks for, and how to stop the browser's own action for it. */
export interface KeyPress {
  readonly key: string;
  readonly altKey: boolean;
  readonly isComposing: boolean;
  readonly preventDefault: () => void;
}

/** What the field and its list do in the page, given by its component. */
export interface ActAsHooks {
  /** Draws `view`. */
  readonly show: (view: ActAsView) => void;
  /** Places the list just opened or narrowed, once it is drawn (`acting-dom.ts`' `placeList`). */
  readonly place: () => void;
  /** Scrolls the list, never the page, to the marked option, once it is drawn. */
  readonly reveal: (index: number) => void;
  /** Gives the field the focus again. */
  readonly focus: () => void;
  /** Acts as `person`: "Act as this person" with someone chosen (`context.ts`' `actAs`). */
  readonly act: (person: AdminUser) => void;
}

/** The field and its list over `people`. */
export class ActAs {
  readonly #people: readonly AdminUser[];
  readonly #hooks: ActAsHooks;
  #view: ActAsView = CLOSED;

  public constructor(people: readonly AdminUser[], hooks: ActAsHooks) {
    this.#people = people;
    this.#hooks = hooks;
  }

  /** The view now. */
  public get view(): ActAsView {
    return this.#view;
  }

  /** Draws `view`; places its list if it was just opened or narrowed, and shows the marked one. */
  #set(view: ActAsView, placed = false): void {
    this.#view = view;
    this.#hooks.show(view);
    if (placed) {
      this.#hooks.place();
    }
    if (view.marked >= 0) {
      this.#hooks.reveal(view.marked);
    }
  }

  /** `view` with the list open on `text`, everyone if `all`, and the right option marked. */
  #opened(view: ActAsView, all: boolean): ActAsView {
    const options = optionsOf(this.#people, view.text, all);
    const chosen = view.chosen;
    const marked =
      options.length === 1 ? 0 : options.findIndex(({ id }) => chosen !== null && id === chosen.id);
    return {
      ...view,
      open: true,
      options,
      none: options.length === 0 ? noneWords(view.text) : null,
      marked,
      count: countWords(options.length, view.text, all),
    };
  }

  /** `view` with the list closed. */
  static #closed(view: ActAsView): ActAsView {
    return { ...view, open: false, options: [], none: null, marked: -1, count: "" };
  }

  /** `view` holding `text`: who it chooses, and no "why" once it chooses someone. */
  #holding(view: ActAsView, text: string): ActAsView {
    const chosen = chosenOf(this.#people, text);
    return { ...view, text, chosen, wrong: chosen === null ? view.wrong : null };
  }

  /** The field's text changed: the list opens on what it holds. */
  public readonly type = (text: string): void => {
    this.#set(this.#opened(this.#holding(this.#view, text), false), true);
  };

  /** The field was clicked: the list opens, on everyone if the field names someone. */
  public readonly click = (): void => {
    if (!this.#view.open) {
      this.#set(this.#opened(this.#view, this.#view.chosen !== null), true);
    }
  };

  /** The option at `index` was chosen: it fills the field, the list closes, the field has the focus. */
  public readonly choose = (index: number): void => {
    const option = this.#view.options[index];
    if (option !== undefined) {
      this.#set(ActAs.#closed(this.#holding(this.#view, option.email)));
      this.#hooks.focus();
    }
  };

  /** The list closes, if it is open: Escape, Tab, or the focus leaving the field. */
  public readonly close = (): void => {
    if (this.#view.open) {
      this.#set(ActAs.#closed(this.#view));
    }
  };

  /** A press on the page: the list closes if it was `outside` the field and its list. */
  public readonly press = (outside: boolean): void => {
    if (outside) {
      this.close();
    }
  };

  /** A key in the field; the browser's own action for it is stopped where the pattern says. */
  public readonly key = (press: KeyPress): void => {
    if (!press.isComposing && this.#handled(press)) {
      press.preventDefault();
    }
  };

  /** Acts on `press`; whether the browser's own action for it MUST be stopped. */
  #handled(press: KeyPress): boolean {
    const view = this.#view;
    switch (press.key) {
      case "ArrowDown":
      case "ArrowUp": {
        this.#move(press.key === "ArrowDown", press.altKey);
        return true;
      }
      case "Enter":
        // Enter in the field never switches: it chooses the marked person, if the list is open.
        if (view.open && view.marked >= 0) {
          this.choose(view.marked);
        }
        return true;
      case "Escape":
        if (view.open) {
          this.close();
          return true;
        }
        return false;
      case "Tab":
        this.close();
        return false;
      default:
        return false;
    }
  }

  /** Down or Up: opens the list, or moves through it, round from one end to the other. */
  #move(down: boolean, alt: boolean): void {
    const view = this.#view;
    if (!view.open) {
      const opened = this.#opened(view, view.chosen !== null);
      const last = opened.options.length - 1;
      const marked = alt || opened.marked >= 0 ? opened.marked : down ? 0 : last;
      this.#set({ ...opened, marked }, true);
      return;
    }
    const { length } = view.options;
    if (length > 0) {
      const step = down ? 1 : -1;
      const first = down ? 0 : length - 1;
      const marked = view.marked < 0 ? first : (view.marked + step + length) % length;
      this.#set({ ...view, marked });
    }
  }

  /**
   * "Act as this person", from the form's submission `event`, which goes no further: acts as the
   * person chosen, or says why not beside the field, which gets the focus.
   */
  public readonly submit = (event: { readonly preventDefault: () => void }): void => {
    event.preventDefault();
    const view = ActAs.#closed(this.#view);
    if (view.chosen !== null) {
      this.#set(view);
      this.#hooks.act(view.chosen);
      return;
    }
    this.#set({ ...view, wrong: wrongWords(view.text) });
    this.#hooks.focus();
  };
}
