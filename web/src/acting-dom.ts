// What acting's pieces measure in the page (E0.12-T03-S05, the mock): the bar's height, which the
// page's `scroll-padding-top` and the skip link follow, and where the list of people goes. RFC 2119
// keywords; the capitals are load-bearing.
//
// - **The bar's height is the root's `--bar`**, kept up to date as the bar's size changes (a long
//   address, 200% text, a turned phone), so that `app.css` keeps the bar from covering the focus or
//   the skip link's target. **It is set through the CSSOM** (`style.setProperty`), which the
//   Content Security Policy's `style-src 'self'` allows: no `style` attribute is written in markup,
//   and nothing inline is loaded. It is removed when the bar is.
// - **The note that takes the bar's place holds the bar's last height** as its own `--held`
//   (`holdHeight`), so that the page does not move as the bar goes, and is a bar itself: sticky,
//   with the root's `--bar` following its height (D264).
// - **The list's most height is its own `--most`**, set the same way, after the page has moved to
//   make room for it (`act-as-place.ts`' `placement`), once Svelte has drawn it.
// - **The parts a test fakes take the few members they use** (`Sized`, `Styled`, `Boxed`), so that
//   a test needs no browser.
import { tick } from "svelte";

import { type Geometry, mostOf, placement } from "./act-as-place.ts";

/** An element's style, as far as a custom property is set on it. */
export interface StyleLike {
  readonly setProperty: (name: string, value: string) => void;
  readonly removeProperty: (name: string) => unknown;
  readonly getPropertyValue: (name: string) => string;
}

/** An element whose custom properties are set. */
export interface Styled {
  readonly style: StyleLike;
}

/** An element whose height is read. */
export interface Sized {
  readonly offsetHeight: number;
}

/** An element whose box is read. */
export interface Boxed {
  readonly getBoundingClientRect: () => Readonly<{ top: number; bottom: number }>;
}

/** A box that scrolls inside itself. */
export interface Scrolled extends Boxed {
  readonly scrollBy: (left: number, top: number) => void;
}

/** Starts calling `changed` each time the watched element's size changes; gives back what stops it. */
export type SizeWatch = (changed: () => void) => () => void;

/**
 * Keeps `root`'s `--bar` at `bar`'s height while it is drawn, through `watch`, telling `heard` each
 * height; gives back what stops it, which removes `--bar` unless another bar has set it since, as
 * the note that takes the bar's place does (D264), whichever of the two Svelte draws first.
 */
export function followHeight(
  bar: Sized,
  root: Styled,
  watch: SizeWatch,
  heard: (height: number) => void,
): () => void {
  let mine = "";
  const set = (): void => {
    mine = `${bar.offsetHeight}px`;
    root.style.setProperty("--bar", mine);
    heard(bar.offsetHeight);
  };
  const stop = watch(set);
  set();
  return () => {
    stop();
    if (root.style.getPropertyValue("--bar") === mine) {
      root.style.removeProperty("--bar");
    }
  };
}

/**
 * Keeps the page's root's `--bar` at `bar`'s height, through a `ResizeObserver`, telling `heard`
 * each height: the attachment.
 */
export function followBar(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  bar: HTMLElement,
  heard: (height: number) => void,
): () => void {
  return followHeight(
    bar,
    document.documentElement,
    (changed) => {
      const observer = new ResizeObserver(changed);
      observer.observe(bar);
      return () => {
        observer.disconnect();
      };
    },
    heard,
  );
}

/** Keeps the root's `--bar` at the height of `note`, in the bar's place: the attachment. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
export function followNote(note: HTMLElement): () => void {
  return followBar(note, () => {
    // Nothing: the note's own height is not held for anything after it.
  });
}

/** Holds `note` at least `height` tall, the bar's last, as its `--held`; none when it is 0. */
export function holdHeight(note: Styled, height: number): void {
  if (height > 0) {
    note.style.setProperty("--held", `${height}px`);
  }
}

/** Where `field` and the list's `contents` stand in the window now. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
function geometryOf(field: HTMLElement, contents: HTMLElement): Geometry {
  const view = globalThis.visualViewport;
  const label = field.closest(".field") ?? field;
  const box = field.getBoundingClientRect();
  return {
    labelTop: label.getBoundingClientRect().top,
    fieldTop: box.top,
    fieldBottom: box.bottom,
    viewTop: view?.offsetTop ?? 0,
    viewHeight: view?.height ?? globalThis.innerHeight,
    wanted: contents.scrollHeight + 4,
    rem: Number(getComputedStyle(document.documentElement).fontSize.replace("px", "")),
  };
}

/**
 * Places the open list `pop`, below `field`, whose contents are `contents`, once Svelte has drawn
 * it: the page moves up by what is missing, and the list takes at most the room that is left.
 */
export async function placeList(
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  field: HTMLElement | undefined,
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  pop: HTMLElement | undefined,
  // oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
  contents: HTMLElement | undefined,
): Promise<void> {
  await tick();
  if (field === undefined || pop === undefined || contents === undefined) {
    return;
  }
  const { scroll } = placement(geometryOf(field, contents));
  if (scroll !== 0) {
    globalThis.scrollBy(0, scroll);
  }
  // Measured again: the page MAY not have moved as far as was asked, at its foot.
  pop.style.setProperty("--most", `${mostOf(geometryOf(field, contents))}px`);
}

/** Scrolls `list` by the least, never the page, so that `option` is whole in it. */
export function reveal(list: Scrolled, option: Boxed | null): void {
  if (option === null) {
    return;
  }
  const at = option.getBoundingClientRect();
  const box = list.getBoundingClientRect();
  if (at.top < box.top) {
    list.scrollBy(0, at.top - box.top);
  } else if (at.bottom > box.bottom) {
    list.scrollBy(0, at.bottom - box.bottom);
  }
}

/** Scrolls `list` to its option `id` once Svelte has drawn it: the pattern's marked option. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
export async function revealDrawn(list: HTMLElement | undefined, id: string): Promise<void> {
  await tick();
  if (list !== undefined) {
    reveal(list, list.querySelector(`#${id}`));
  }
}

/** Whether `target`, where a press landed, is outside `element`: the field and its list. */
// oxlint-disable-next-line typescript/prefer-readonly-parameter-types -- The DOM's own type.
export function isOutside(target: EventTarget | null, element: Element | undefined): boolean {
  return element !== undefined && !(target instanceof Node && element.contains(target));
}
