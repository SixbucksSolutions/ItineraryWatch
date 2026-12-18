// The folds a person leaves open on a watch's page, kept for when they come back to it in the same
// tab (E0.12-T03-S02, the mock's notes: "the folds left open on it, need `sessionStorage`"). RFC
// 2119 keywords; the capitals are load-bearing.
//
// - **They are kept in the tab's `sessionStorage`, keyed by the watch**, as a JSON list of the open
//   folds' names, so that another watch, another tab and a new visit start with every fold closed.
// - **A stored value that does not parse, or is not a list of names, MUST be ignored, never an
//   error**, and so MUST a storage that cannot be read or written, such as one a browser refuses:
//   the folds then start closed and are not kept.
// - **Only a fold's name is kept**, never anything the page read.

/** The part of the Web Storage API the folds use: `sessionStorage`, or a test's fake. */
export interface FoldStorage {
  readonly getItem: (key: string) => string | null;
  readonly setItem: (key: string, value: string) => void;
}

/** The storage's key for the watch `watchId`'s open folds. */
export function foldsKey(watchId: string): string {
  return `itinerarywatch.folds.${watchId}`;
}

/** The fold names in `stored`, a stored value, or none when it is not a JSON list of names. */
export function foldsOf(stored: string | null): ReadonlySet<string> {
  if (stored === null) {
    return new Set();
  }
  let value: unknown;
  try {
    value = JSON.parse(stored) as unknown;
  } catch {
    return new Set();
  }
  if (!Array.isArray(value) || !value.every((item) => typeof item === "string")) {
    return new Set();
  }
  return new Set(value as readonly string[]);
}

/** The open folds of one watch's page, read once and written on each change. */
export class Folds {
  readonly #storage: () => FoldStorage | undefined;
  readonly #key: string;
  readonly #open: Set<string>;

  /** `storage` gives `sessionStorage`; it MAY throw, or give `undefined`, when there is none. */
  public constructor(storage: () => FoldStorage | undefined, watchId: string) {
    this.#storage = storage;
    this.#key = foldsKey(watchId);
    let stored: string | null = null;
    try {
      stored = storage()?.getItem(this.#key) ?? null;
    } catch {
      stored = null;
    }
    this.#open = new Set(foldsOf(stored));
  }

  /** Whether the fold `name` was left open. */
  public readonly isOpen = (name: string): boolean => this.#open.has(name);

  /** Keeps the fold `name` open or closed, as the person left it. */
  public readonly toggled = (name: string, open: boolean): void => {
    if (open === this.#open.has(name)) {
      return;
    }
    if (open) {
      this.#open.add(name);
    } else {
      this.#open.delete(name);
    }
    try {
      this.#storage()?.setItem(this.#key, JSON.stringify([...this.#open].toSorted()));
    } catch {
      // A storage the browser refuses keeps nothing, and the page goes on.
    }
  };
}
