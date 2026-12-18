// Where the list of people goes on `/admin` (E0.12-T03-S05, the mock): always below the field,
// scrolling inside itself, the page moving up if it must. RFC 2119 keywords; the capitals are
// load-bearing. The numbers are the mock's: **the list MUST be at most 18.125rem tall, and at least
// 3.5rem**, and the field's label SHOULD stay in view.

/** Where the field and its list stand, in px from the top of the window, and the room there is. */
export interface Geometry {
  /** The top of the field's label, and the top and foot of the field. */
  readonly labelTop: number;
  readonly fieldTop: number;
  readonly fieldBottom: number;
  /** The visible part of the window: its top and its height, as `visualViewport` gives them. */
  readonly viewTop: number;
  readonly viewHeight: number;
  /** The height the list's contents want, its edges included. */
  readonly wanted: number;
  /** The root's font size, in px. */
  readonly rem: number;
}

/** How far to scroll the page down, and the most height the list may take. */
export interface Placement {
  readonly scroll: number;
  readonly most: number;
}

/** The room below the field for the list, once the page has moved down by `scroll`. */
function roomOf(at: Geometry, scroll: number): number {
  return at.viewTop + at.viewHeight - (at.fieldBottom - scroll) - 2 * 0.625 * at.rem;
}

/** The most height the list may take, at least 3.5rem and at most 18.125rem: the room left. */
export function mostOf(at: Geometry, scroll = 0): number {
  return Math.max(3.5 * at.rem, Math.min(18.125 * at.rem, roomOf(at, scroll)));
}

/**
 * Where the list goes (the mock): always below the field, so that it never covers the field's own
 * label. Where there is too little room, the page moves up by what is missing, its label still in
 * view, and the list scrolls in what is left, the part of the screen a phone's keyboard leaves; with
 * no room for the label too, as with large text above a phone's keyboard, the field goes to the top.
 * The list is at most 18.125rem tall, and at least 3.5rem.
 */
export function placement(at: Geometry): Placement {
  const { rem } = at;
  const want = Math.min(18.125 * rem, at.wanted);
  let scroll = 0;
  const label = at.labelTop - at.viewTop - rem;
  if (label < 0) {
    scroll += label;
  } else if (roomOf(at, scroll) < want) {
    scroll += Math.min(want - roomOf(at, scroll), label);
  }
  if (roomOf(at, scroll) < Math.min(want, 3.5 * rem) - 1) {
    scroll += at.fieldTop - scroll - at.viewTop - rem;
  }
  return { scroll, most: mostOf(at, scroll) };
}
