// The words of the page's state, on `/admin` (E0.12-T03-S04, the mock's tie 7): the one sentence it
// opens with, where checks have stopped, and what a change said. RFC 2119 keywords; the capitals are load-bearing.
//
// - **The lead sentence says how many searches are failing and which cruise lines are paused**,
//   failing first. Once checks have stopped and none is failing it says "No search was failing
//   then.", since what it counts is what was so on the last day they ran; with searches failing it
//   counts them as it always does.
// - **A day is a piece of its own**, so that the page draws it whole on one line.
import { counted, dayPiece, type Piece, words } from "./admin-view.ts";
import { type CruiseLine, lineName } from "./watch-api.ts";

/** `count` and its noun, then the verb of the failing searches, as the lead sentence says it. */
function failingWords(failing: number, stopped: boolean): string {
  if (failing === 0) {
    return stopped ? "No search was failing then." : "No search is failing.";
  }
  return `${counted(failing, "search is", "searches are")} failing.`;
}

/** `names` as a list in words: "A", "A and B", "A, B and C". */
function listing(names: readonly string[]): string {
  const last = names.at(-1);
  return names.length < 2 || last === undefined
    ? names.join("")
    : `${names.slice(0, -1).join(", ")} and ${last}`;
}

/**
 * The one sentence Admin opens with (tie 7): how many searches are failing, and which cruise lines
 * are paused, such as "1 search is failing. No cruise line is paused."
 */
export function leadSentence(
  failing: number,
  paused: readonly CruiseLine[],
  stopped: boolean,
): string {
  const lines =
    paused.length === 0
      ? "No cruise line is paused."
      : `${listing(paused.map((line) => lineName(line)))} ${paused.length === 1 ? "is" : "are"} paused.`;
  return `${failingWords(failing, stopped)} ${lines}`;
}

/** The words of the failing searches' part when none is failing. */
export function noFailing(stoppedDay: string | null): readonly Piece[] {
  return stoppedDay === null
    ? [words("No search is failing.")]
    : [words("No search was failing on "), dayPiece(stoppedDay), words(".")];
}

/** The tag that says checks have stopped, and when the last one was. */
export function stoppedTag(day: string | null): readonly Piece[] {
  return day === null
    ? [words("Checks have stopped.")]
    : [words("Checks have stopped. The last was on "), dayPiece(day), words(".")];
}

/** The words above the lines' use: the day it is counted for, in UTC. */
export function useWords(day: string): readonly Piece[] {
  return [words("Use on "), dayPiece(day), words(", a day in UTC.")];
}

/** What the page said beside the button or the form that made a change. */
export interface Said {
  /** What the change was made to: a cruise line, or `reminder`. */
  readonly key: string;
  readonly ok: boolean;
  /** The words of a change that was stored, or why it was not. */
  readonly words: string;
}

/** The title of a note that a change was not stored. */
export const NOT_SAVED = "That was not saved";

/** The words of a line that was paused or resumed, as the page's settings now have it. */
export function pausedWords(line: CruiseLine, paused: boolean): string {
  return paused ? `${lineName(line)} is paused.` : `${lineName(line)} is being read again.`;
}

/** The words of a reminder setting that was stored. */
export function reminderSaved(days: number | null): string {
  if (days === null) {
    return "Saved. The admins are never reminded.";
  }
  return days === 1
    ? "Saved. The admins are reminded every day."
    : `Saved. The admins are reminded every ${String(days)} days.`;
}
