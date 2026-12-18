// The words and views of `/admin` (E0.9-T03-S01; D67, D120 6, D147, D152, D155): a search's
// standing, a line's use today and its caps, a time taken, and the reminder setting's choices.
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **A date is `YYYY-MM-DD` and a time `time.ts`' `instant`** (D67), in the user's stored zone or
//   the browser's, labelled (D120 6), as on a watch's page, whose `checkSentence` words a check.
// - **A time taken MUST be in a unit a person reads**, never a bare count of milliseconds, and **a
//   time that is not known MUST say so, never show 0** (D152: a check before v0.9 records none).
// - **Whether a line is paused is the page's settings'**, last read or stored, so that a stored
//   pause shows on its line and its searches at once. A search's failing and its order stay as the
//   API answered them; a search is shown failing only while its line is not paused (D155).
// - **No watch's title, owner, user id or address is shown**; a search's id is its item's key only.
// - **The words are the mock's** (E0.12-T03-S04): a day and the time of a read are pieces of their
//   own, so that the page draws each whole on one line.
import type { AdminLine, AdminSearch, AdminSettings, Caps } from "./admin-api.ts";
import { MAX_REMINDER_DAYS, MIN_REMINDER_DAYS } from "./admin-api.ts";
import { instant, type Zones } from "./time.ts";
import { type CruiseLine, LINES, lineName } from "./watch-api.ts";
import { REASONS } from "./watch-lines.ts";

/** A piece of a sentence: words, a day (drawn whole) or a time of day (drawn whole). */
export interface Piece {
  readonly kind: "text" | "day" | "clock";
  readonly text: string;
}

export const words = (text: string): Piece => ({ kind: "text", text });
export const dayPiece = (text: string): Piece => ({ kind: "day", text });

/** A search as `/admin` shows it. */
export interface AdminSearchView {
  /** Its list item's key, the search's id, which is never shown. */
  readonly key: string;
  /** Its line's name, such as "Celebrity Cruises". */
  readonly line: string;
  readonly url: string;
  /** The words of the link to the search on its cruise line's site. */
  readonly outside: string;
  /** "Failing since" and its day, while it is failing and its line is not paused; else `null`. */
  readonly failing: readonly Piece[] | null;
  /** That its line is paused, or `null`. */
  readonly paused: string | null;
  /** Its latest check and its last successful day, in words. */
  readonly status: readonly Piece[];
}

/** A cruise line's use on the day, as `/admin` shows it, with its pause switch. */
export interface AdminLineView {
  readonly cruiseLine: CruiseLine;
  readonly name: string;
  /** Whether the line is paused in the page's settings. */
  readonly paused: boolean;
  /** Whether it is being read, paused, or has not been read since a day, in words. */
  readonly state: readonly Piece[];
  /** Its checks and requests, the time they took, and its caps on a read, each one sentence. */
  readonly facts: readonly string[];
  /** The pause switch's label: "Pause" or "Resume", and the line's name. */
  readonly toggle: string;
}

/** One of the reminder setting's choices: its select's value and its label. */
export interface ReminderChoice {
  readonly value: string;
  readonly label: string;
}

/** The select's value for "never". */
export const NEVER = "never";

/** The sentence for an instance whose watches hold no search. */
export const NO_SEARCHES = "No watch holds a search yet.";

/**
 * `count` of `one`, `1 search` or `2 searches`, with `many` the plural, **held to one line** by a
 * no-break space, as the mock has it.
 */
export function counted(count: number, one: string, many: string): string {
  return `${String(count)}\u00A0${count === 1 ? one : many}`;
}

/**
 * `ms`, a time taken in milliseconds, in a unit a person reads: `850 ms` under a second, `12.3 s`
 * under a minute, `2 min 5 s` under an hour, and `1 h 5 min` from an hour, each rounded.
 */
export function durationText(ms: number): string {
  if (ms < 1000) {
    return `${String(Math.round(ms))} ms`;
  }
  // 59,950 ms and more round to a minute, which the next unit shows.
  if (ms < 59_950) {
    return `${(ms / 1000).toFixed(1)} s`;
  }
  const seconds = Math.round(ms / 1000);
  if (seconds < 3600) {
    const rest = seconds % 60;
    const minutes = `${String(Math.floor(seconds / 60))} min`;
    return rest === 0 ? minutes : `${minutes} ${String(rest)} s`;
  }
  const minutes = Math.round(seconds / 60);
  const rest = minutes % 60;
  const hours = `${String(Math.floor(minutes / 60))} h`;
  return rest === 0 ? hours : `${hours} ${String(rest)} min`;
}

/** The words for a reminder setting: "Every day", "Every 3 days" or "Never". */
export function reminderText(days: number | null): string {
  if (days === null) {
    return "Never";
  }
  return days === 1 ? "Every day" : `Every ${String(days)} days`;
}

/** The reminder setting's choices, in order: every day, every 2 to 30 days, and never (D147, 4). */
export const REMINDER_CHOICES: readonly ReminderChoice[] = [
  ...Array.from({ length: MAX_REMINDER_DAYS - MIN_REMINDER_DAYS + 1 }, (_, index) => {
    const days = MIN_REMINDER_DAYS + index;
    return { value: String(days), label: reminderText(days) };
  }),
  { value: NEVER, label: reminderText(null) },
];

/** The select's value for `days`. */
export function choiceOf(days: number | null): string {
  return days === null ? NEVER : String(days);
}

/** The reminder setting a select's `value` names, or `undefined` when it names none. */
export function reminderOf(value: string): number | null | undefined {
  return REMINDER_CHOICES.some((choice) => choice.value === value)
    ? value === NEVER
      ? null
      : Number(value)
    : undefined;
}

/** `settings` with `line` paused or not, the other lines unchanged, in `LINES`' order. */
export function withPaused(
  settings: AdminSettings,
  line: CruiseLine,
  paused: boolean,
): AdminSettings {
  const lines = new Set(settings.pausedLines);
  if (paused) {
    lines.add(line);
  } else {
    lines.delete(line);
  }
  return {
    reminderDays: settings.reminderDays,
    pausedLines: LINES.map(({ cruiseLine }) => cruiseLine).filter((one) => lines.has(one)),
  };
}

/** The short name of each line, as the link to its own site says it. */
const SHORT: ReadonlyMap<CruiseLine, string> = new Map([
  ["celebrity", "Celebrity"],
  ["norwegian", "Norwegian"],
]);

/** `time`, an instant such as `2029-03-07 10:00am EST`, as a day and a time of day, each whole. */
function instantPieces(time: string): readonly Piece[] {
  const [day = "", ...rest] = time.split(" ");
  return [dayPiece(day), words(" "), { kind: "clock", text: rest.join(" ") }];
}

/** The reason a check failed, as a sentence, or that this page does not know it. */
function reasonSentence(reason: string): string {
  const why = REASONS.get(reason);
  return why === undefined
    ? "It could not be read, for a reason this page does not know."
    : `${why.charAt(0).toUpperCase()}${why.slice(1)}.`;
}

/** The latest check of a search, and its last successful day, as the mock words them. */
export function statusPieces(search: AdminSearch, zones: Zones): readonly Piece[] {
  const check = search.latestCheck;
  if (check === null) {
    return [words("Not checked yet. Never read successfully.")];
  }
  const when = instant(check.readAt, zones);
  if (check.outcome === "failed") {
    const checked =
      when === undefined
        ? [words(" Checked for "), dayPiece(check.day), words(".")]
        : [words(" Checked "), ...instantPieces(when), words(".")];
    const last =
      search.lastReadDay === null
        ? [words(" Never read successfully.")]
        : [words(" Last read successfully for "), dayPiece(search.lastReadDay), words(".")];
    return [words(reasonSentence(check.reason)), ...checked, ...last];
  }
  const found = `${counted(check.sailings, "sailing", "sailings")} found`;
  return when === undefined
    ? [words(`${found}.`)]
    : [words(`${found}, read `), ...instantPieces(when), words(".")];
}

/** `search` as the page shows it, its times in `zones`, paused as `settings` say. */
export function searchView(
  search: AdminSearch,
  settings: AdminSettings,
  zones: Zones,
): AdminSearchView {
  const paused = settings.pausedLines.includes(search.cruiseLine);
  return {
    key: search.id,
    line: lineName(search.cruiseLine),
    url: search.url,
    outside: `See this search on ${SHORT.get(search.cruiseLine) ?? lineName(search.cruiseLine)}'s site`,
    failing:
      !paused && search.failing && search.failingSince !== null
        ? [words("Failing since "), dayPiece(search.failingSince)]
        : null,
    paused: paused ? "Paused with its cruise line." : null,
    status: statusPieces(search, zones),
  };
}

/** `caps` as one sentence or two, as the mock words them: pages and their size go together. */
export function capsText(caps: Caps): string {
  const value = (name: string): number | undefined => caps.find((cap) => cap.name === name)?.value;
  const pages = value("maxPages");
  const size = value("pageSize");
  const requests = value("maxRequests");
  const deadline = value("deadlineSeconds");
  const known = new Set(["maxPages", "pageSize", "maxRequests", "deadlineSeconds"]);
  const sentences: string[] = [];
  if (pages !== undefined) {
    const rest = size === undefined ? "" : `, ${counted(size, "cruise", "cruises")} a page`;
    sentences.push(`At most ${counted(pages, "page", "pages")} a read${rest}.`);
  } else if (size !== undefined) {
    sentences.push(`${counted(size, "cruise", "cruises")} a page.`);
  }
  if (requests !== undefined) {
    sentences.push(`At most ${counted(requests, "request", "requests")} a read.`);
  }
  if (deadline !== undefined) {
    sentences.push(`A read stops after ${durationText(deadline * 1000)}.`);
  }
  for (const { name, value: other } of caps) {
    if (!known.has(name)) {
      sentences.push(`${name}: ${String(other)}.`);
    }
  }
  return sentences.join(" ");
}

/** The time a line's checks took, in words; `null` with no check on the day. */
export function timeText(line: AdminLine): string | null {
  if (line.checks === 0) {
    return null;
  }
  return line.elapsedMs === null
    ? "Time taken: not known, since a check did not record it."
    : `Time taken: ${durationText(line.elapsedMs)}.`;
}

/**
 * `line`'s use as the page shows it, paused as `settings` say. **Where checks have stopped**,
 * `stoppedDay` is the last day any was made, and an unpaused line says it has not been read since.
 */
export function lineView(
  line: AdminLine,
  settings: AdminSettings,
  stoppedDay: string | null,
): AdminLineView {
  const paused = settings.pausedLines.includes(line.cruiseLine);
  const name = lineName(line.cruiseLine);
  const state = paused
    ? [words("Paused. Its searches are not read from the next day on.")]
    : stoppedDay === null
      ? [words("Being read every day.")]
      : [words("Not read since "), dayPiece(stoppedDay), words(".")];
  const facts = [
    line.checks === 0
      ? "No search was checked."
      : `${counted(line.checks, "search", "searches")} checked, with ${counted(line.requests, "request", "requests")}.`,
    timeText(line),
    capsText(line.caps),
  ];
  return {
    cruiseLine: line.cruiseLine,
    name,
    paused,
    state,
    facts: facts.filter((fact): fact is string => fact !== null && fact !== ""),
    toggle: `${paused ? "Resume" : "Pause"} ${name}`,
  };
}
