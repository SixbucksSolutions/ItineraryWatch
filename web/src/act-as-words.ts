// The words of "Act as someone else" on `/admin` (E0.12-T03-S05): the mock's, each word. RFC 2119
// keywords; the capitals are load-bearing: **they MUST NOT change but with the mock's.**

/** What was typed, as it is matched: lower case, with no spaces around it. */
export function typedOf(text: string): string {
  return text.trim().toLowerCase();
}

/** The part's heading (the mock). */
export const ACT_HEADING = "Act as someone else";

/** What acting does, above the field (the mock). */
export const ACT_ABOUT =
  "You see what they see, and what you do is done for them. Everyone who has signed in can be chosen, apart from the admins.";

/** The part's words when nobody can be chosen yet (the mock). */
export const NOBODY_YET =
  "There is nobody to act as yet. A person appears here after they have signed in once.";

/** The field's label and its help (the mock). */
export const WHO_LABEL = "Who to act as";
export const WHO_HELP = "Type any part of an address, or choose from the list.";

/** The words before the chosen address, and with nobody chosen (the mock). */
export const CHOSEN = "Chosen:";
export const NOBODY_CHOSEN = "Nobody is chosen yet.";

/** The button that switches (the mock). */
export const ACT_BUTTON = "Act as this person";

/** The list's label, for a screen reader (the mock). */
export const LIST_LABEL = "People";

/** `count` and its noun, "1 person" or "2 people". */
function counted(count: number): string {
  return `${count} ${count === 1 ? "person" : "people"}`;
}

/** The words for no address holding `text` (the mock). */
export function noneWords(text: string): string {
  return `No address has “${text.trim()}” in it.`;
}

/** What a screen reader is told of an open list for `text`: how many, or the words for none. */
export function countWords(found: number, text: string, all: boolean): string {
  if (found === 0) {
    return noneWords(text);
  }
  if (all || typedOf(text) === "") {
    return `${counted(found)} to choose from.`;
  }
  return `${counted(found)} ${found === 1 ? "matches" : "match"}.`;
}

/** Why "Act as this person" did nothing for `text` (the mock). */
export function wrongWords(text: string): string {
  const typed = text.trim();
  return typed === ""
    ? "Choose a person from the list first."
    : `“${typed}” is not a whole address. Choose a person from the list.`;
}
