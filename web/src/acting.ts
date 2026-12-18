// Acting as another user (E0.12-T03-S05; D212, D214, D238, D252, D256): whom an admin acts as, kept
// in the tab's `sessionStorage`, and the bar every page shows while they do. RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **Acting is kept in the tab's `sessionStorage`**, and nowhere else (D238): the acted user's id,
//   which the API is sent as `X-Act-As` (`api.ts`), and their address, which the bar names. So it
//   survives every page load in that tab, and a new tab, an emailed link or a closed tab starts as
//   the admin. **It ends with Stop, with signing out, or with the API's one 404** (D256), and with
//   nothing else: no idle timer.
// - **A stored value that does not parse is ignored and cleared, never an error**: the id MUST be a
//   UUIDv4 in lowercase with hyphens, as the API's one parser takes a user's id (D108), and the
//   address a string that is not empty. A storage the browser refuses is no acting.
// - **Only `main.ts` touches the browser's storage**: it gives this module the tab's
//   `sessionStorage`, or `undefined` when the browser refuses it; tests give a fake.
import { markEnded, takeEnded } from "./acting-ended.ts";
import { isUuidV4 } from "./uuid.ts";

/** The user an admin acts as: their id, and the address the bar names. */
export interface Acting {
  readonly id: string;
  readonly email: string;
}

/** The part of the browser's `Storage` this module uses. */
export interface StorageLike {
  readonly getItem: (key: string) => string | null;
  readonly setItem: (key: string, value: string) => void;
  readonly removeItem: (key: string) => void;
}

/** The key acting is kept under in the tab's `sessionStorage`. */
export const ACTING_KEY = "itinerarywatch.acting";

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Acting from `text`, a stored value if any, or `null` when it is not acting's JSON. */
export function actingOf(text: string | null | undefined): Acting | null {
  if (text === null || text === undefined) {
    return null;
  }
  let value: unknown;
  try {
    value = JSON.parse(text) as unknown;
  } catch {
    return null;
  }
  if (!isRecord(value)) {
    return null;
  }
  const { id, email } = value;
  return isUuidV4(id) && typeof email === "string" && email.trim() !== "" ? { id, email } : null;
}

/**
 * Whom the tab's admin acts as, kept in the tab's storage. Each change is told to every listener,
 * so that the bar leaves the page as soon as acting ends, whatever ended it.
 */
export interface ActingStore {
  /** Whom the admin acts as, or `null`; a stored value that does not parse is cleared. */
  readonly current: () => Acting | null;
  /** Starts acting as `acting`, for this tab. */
  readonly start: (acting: Acting) => void;
  /** Ends acting, if the tab acts as anyone: Stop, or signing out. */
  readonly end: () => void;
  /**
   * Ends acting because the API could not find the acted user (its one 404, D256), leaving the
   * note that says so for the next page drawn (`acting-ended.ts`, D264).
   */
  readonly lose: () => void;
  /**
   * Takes the tab's acting, as it is now, as what this page is drawn for: the session's, once its
   * own read of the acted user was the 404 and the page is drawn as the admin's own (D264).
   */
  readonly adopt: () => void;
  /** The address acting was lost for, once, if the note waits to be shown; it is then cleared. */
  readonly takeEnded: () => string | null;
  /**
   * Whether the tab's acting is no longer what this page was drawn for (D264): it changed in
   * another page of the tab, as after Stop and the Back button. Such a page is loaded again, and
   * this is `true`: the caller MUST send nothing.
   */
  readonly reloadIfStale: () => boolean;
  /** Calls `listener` with acting each time it changes; gives back what stops it. */
  readonly listen: (listener: (acting: Acting | null) => void) => () => void;
}

/** Removes acting from `storage`, never throwing. */
function removeFrom(storage: StorageLike | undefined): void {
  try {
    storage?.removeItem(ACTING_KEY);
  } catch {
    // Nothing more can be done: a storage the browser refuses holds nothing to remove.
  }
}

/** Acting kept in `storage`, or `null`; a stored value that does not parse is cleared. */
function readFrom(storage: StorageLike | undefined): Acting | null {
  let text: string | null;
  try {
    text = storage?.getItem(ACTING_KEY) ?? null;
  } catch {
    return null;
  }
  const acting = actingOf(text);
  if (acting === null && text !== null) {
    removeFrom(storage);
  }
  return acting;
}

/** The listeners to acting's changes: who to tell, and how to listen. */
function listenersOf(): Pick<ActingStore, "listen"> & {
  readonly tell: (acting: Acting | null) => void;
} {
  const listeners = new Set<(acting: Acting | null) => void>();
  return {
    tell: (acting) => {
      for (const listener of listeners) {
        listener(acting);
      }
    },
    listen: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

/**
 * The store of acting kept in `storage`, or of none when the browser gives no storage. It keeps the
 * page's own snapshot of acting, taken as it loads, and calls `reload` when the storage no longer
 * matches it (D264). **Only `start`, `end` and `adopt` change the snapshot**: `lose` keeps it, so
 * that a page whose call got the API's 404 MUST NOT act again for anyone, the admin included, and
 * is loaded again on its next call.
 */
export function actingStoreOf(storage: StorageLike | undefined, reload: () => void): ActingStore {
  const { tell, listen } = listenersOf();
  let mine = readFrom(storage);
  /** Ends acting, if any, after `before` with whom it was, then tells the listeners. */
  const end = (before: (was: Acting) => void): void => {
    const was = readFrom(storage);
    removeFrom(storage);
    if (was !== null) {
      before(was);
      tell(null);
    }
  };
  return {
    current: () => readFrom(storage),
    start: (acting) => {
      try {
        storage?.setItem(ACTING_KEY, JSON.stringify({ id: acting.id, email: acting.email }));
      } catch {
        // A storage the browser refuses keeps nothing: the next page is the admin's own.
      }
      mine = readFrom(storage);
      tell(mine);
    },
    end: () => {
      mine = null;
      end(() => {});
    },
    lose: () => {
      end((was) => {
        markEnded(storage, was.email);
      });
    },
    adopt: () => {
      mine = readFrom(storage);
    },
    takeEnded: () => takeEnded(storage),
    reloadIfStale: () => {
      if (readFrom(storage)?.id === mine?.id) {
        return false;
      }
      reload();
      return true;
    },
    listen,
  };
}

/** What a page restored from the back-forward cache says: that it came from there. */
export interface PageShow {
  readonly persisted: boolean;
}

/**
 * Loads the page again, with `reload`, when the `pageshow` event `event` restored it from the
 * back-forward cache (D264): it was drawn for the tab's acting as it then was, which MAY have
 * changed since, as when Stop was pressed on a later page and Back brings back a form filled in for
 * the acted user. The API's client guards a page the browser did not cache (`reloadIfStale`).
 */
export function reloadIfRestored(event: PageShow, reload: () => void): void {
  if (event.persisted) {
    reload();
  }
}

/** The bar's words before the address (the mock). */
export const ACTING_AS = "You are acting as";

/** The bar's label, for a screen reader's list of landmarks (the mock). */
export const ACTING_LABEL = "Acting as someone else";

/** The words a screen reader adds to Stop (the mock). */
export const STOP_HIDDEN = " acting as this person";

/**
 * The pieces of `email` between which a long one may break across lines, as the mock parts it:
 * after each `.` and `-` before the `@`, and before the `@`, so that the domain stays whole. The
 * pieces joined are `email` again.
 */
export function addressPieces(email: string): readonly string[] {
  const characters = Array.from(email);
  const at = characters.indexOf("@");
  const pieces: string[] = [];
  let piece = "";
  for (const [index, character] of characters.entries()) {
    if (index === at && piece !== "") {
      pieces.push(piece);
      piece = "";
    }
    piece += character;
    if ((character === "." || character === "-") && (at < 0 || index < at)) {
      pieces.push(piece);
      piece = "";
    }
  }
  if (piece !== "") {
    pieces.push(piece);
  }
  return pieces;
}
