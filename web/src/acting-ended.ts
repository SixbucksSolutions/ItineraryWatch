// The note that acting ended because the API could not find the acted user (E0.12-T03-S05; D256,
// D264). RFC 2119 keywords; the capitals are load-bearing.
//
// - **A 404 to a call that acted as someone ends acting** (D256, `api.ts`), and it MUST say so: a
//   one-shot flag in the tab's `sessionStorage` holds the address acting ended for, and **the next
//   page drawn shows it once, as a calm note at its top, and clears it** (D264). A page drawn as
//   the flag is set, as when the session's own read of the acted user is the 404, shows it once the
//   session is known (`followEnded`); a caller who is no admin never sees it.
// - **A stored value that does not parse is ignored and cleared**, never an error, and a storage
//   the browser refuses holds no note.
// - **The words are the architect's, exactly** (D264): `endedWords`.
import type { ActingStore, StorageLike } from "./acting.ts";
import type { Session } from "./session.ts";

/** The key the flag is kept under in the tab's `sessionStorage`. */
export const ENDED_KEY = "itinerarywatch.acting-ended";

/** The note's words before the address, and after it (D264). */
export const ENDED_BEFORE = "You are no longer acting as ";
export const ENDED_AFTER = ". ItineraryWatch could not find them as someone you can act as.";

/** The note's words, for the address acting ended for (D264). */
export function endedWords(email: string): string {
  return `${ENDED_BEFORE}${email}${ENDED_AFTER}`;
}

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The address a stored flag holds, or `null` when it is not the flag's JSON. */
export function endedOf(text: string | null | undefined): string | null {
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
  const { email } = value;
  return typeof email === "string" && email.trim() !== "" ? email : null;
}

/** Sets the flag in `storage`: acting ended for `email`. Never throws. */
export function markEnded(storage: StorageLike | undefined, email: string): void {
  try {
    storage?.setItem(ENDED_KEY, JSON.stringify({ email }));
  } catch {
    // A storage the browser refuses holds no note.
  }
}

/** The address the flag in `storage` holds, if any, clearing it: the note is shown once. */
export function takeEnded(storage?: StorageLike): string | null {
  let text: string | null;
  try {
    text = storage?.getItem(ENDED_KEY) ?? null;
    if (text !== null) {
      storage?.removeItem(ENDED_KEY);
    }
  } catch {
    return null;
  }
  return endedOf(text);
}

/**
 * Calls `show` with the address of a note that waits, once the page's session is known, so that a
 * note the session discards (a caller who is no admin) is never shown; then with each note left
 * later on this page, as by a 404 to one of its calls. Gives back what stops it.
 */
export async function followEnded(
  page: { readonly session: () => Promise<Session>; readonly acting: ActingStore },
  show: (email: string) => void,
): Promise<() => void> {
  await page.session();
  const take = (): void => {
    const email = page.acting.takeEnded();
    if (email !== null) {
      show(email);
    }
  };
  take();
  return page.acting.listen(take);
}
