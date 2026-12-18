// The note a watch's page shows once after its form saves it (E0.12-T03-S02, D263, the mock's
// "Your new watch is saved." and "Your changes are saved."). RFC 2119 keywords; the capitals are
// load-bearing.
//
// - **The form leaves a one-shot flag in the tab's `sessionStorage`, keyed by the watch**, once the
//   API has saved it, and then goes to the watch's page, a new page load.
// - **The watch's page takes the flag as it starts: it reads it and clears it**, so that the note is
//   shown once, and a reload or a later visit shows none.
// - **A flag that is not one of the two kinds MUST be ignored, never an error**, and so MUST a
//   storage that cannot be read or written, such as one a browser refuses: no note is then shown.

/** The part of the Web Storage API the note uses: `sessionStorage`, or a test's fake. */
export interface SavedStorage {
  readonly getItem: (key: string) => string | null;
  readonly setItem: (key: string, value: string) => void;
  readonly removeItem: (key: string) => void;
}

/** What was saved: a new watch, or a change to one. */
export type SavedKind = "new" | "changed";

/** The note's words for each kind, the mock's. */
export const SAVED_WORDS: Readonly<Record<SavedKind, string>> = {
  new: "Your new watch is saved.",
  changed: "Your changes are saved.",
};

/** The storage's key for the watch `watchId`'s flag. */
export function savedKey(watchId: string): string {
  return `itinerarywatch.saved.${watchId}`;
}

/** Leaves the flag that the watch `watchId` was saved, as `kind`, for its page to take. */
export function markSaved(
  storage: () => SavedStorage | undefined,
  watchId: string,
  kind: SavedKind,
): void {
  try {
    storage()?.setItem(savedKey(watchId), kind);
  } catch {
    // A storage the browser refuses keeps nothing, and the page shows no note.
  }
}

/** Takes the watch `watchId`'s flag, clearing it, and gives its note's words, or `null` for none. */
export function takeSaved(storage: () => SavedStorage | undefined, watchId: string): string | null {
  const key = savedKey(watchId);
  let stored: string | null = null;
  try {
    const store = storage();
    stored = store?.getItem(key) ?? null;
    store?.removeItem(key);
  } catch {
    return null;
  }
  return stored === "new" || stored === "changed" ? SAVED_WORDS[stored] : null;
}
