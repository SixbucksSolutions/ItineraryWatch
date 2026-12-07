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
import type { AdminLine, AdminSearch, AdminSettings, Caps } from "./admin-api.ts";
import { MAX_REMINDER_DAYS, MIN_REMINDER_DAYS } from "./admin-api.ts";
import type { Zones } from "./time.ts";
import { checkSentence } from "./watch-page.ts";
import { type CruiseLine, LINES, lineName } from "./watch-api.ts";

/** A search as `/admin` shows it. */
export interface AdminSearchView {
  /** Its list item's key, the search's id, which is never shown. */
  readonly key: string;
  /** Its line's name, such as "Celebrity Cruises". */
  readonly line: string;
  readonly url: string;
  /** Its latest check in words, or that it has had none. */
  readonly check: string;
  /** Its last successful day, in words. */
  readonly lastRead: string;
  /** The day it started failing, in words, while it is failing and its line is not paused. */
  readonly failing: string | null;
  /** That its line is paused, or `null`. */
  readonly paused: string | null;
}

/** A cruise line's use today, as `/admin` shows it, with its pause switch. */
export interface AdminLineView {
  readonly cruiseLine: CruiseLine;
  readonly name: string;
  /** Whether the line is paused in the page's settings. */
  readonly paused: boolean;
  /** Whether it is paused, in words. */
  readonly state: string;
  /** Its checks and their requests today, in words. */
  readonly use: string;
  /** The time its checks took today, in words, or `null` with no check today. */
  readonly time: string | null;
  /** Its fixed caps on one read (D57, D89), each in words. */
  readonly caps: readonly string[];
  /** The pause switch's label: "Pause" or "Resume". */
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

/** `count` of `one`, `1 search` or `2 searches`, with `many` the plural. */
function counted(count: number, one: string, many: string): string {
  return `${String(count)} ${count === 1 ? one : many}`;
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

/** The sentence that says what the API stored: the reminder setting and the paused lines. */
export function storedNotice(settings: AdminSettings): string {
  const reminders =
    settings.reminderDays === null
      ? "admins are never reminded of a search that keeps failing"
      : `admins are reminded of a search that keeps failing ${reminderText(settings.reminderDays).toLowerCase()}`;
  const paused =
    settings.pausedLines.length === 0
      ? "no cruise line is paused"
      : `paused: ${settings.pausedLines.map(lineName).join(", ")}`;
  return `Stored: ${reminders}; ${paused}.`;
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
    check: checkSentence(search.latestCheck, zones),
    lastRead:
      search.lastReadDay === null
        ? "Never read successfully."
        : `Last read successfully for ${search.lastReadDay}.`,
    failing:
      !paused && search.failing && search.failingSince !== null
        ? `Failing since ${search.failingSince}.`
        : null,
    paused: paused ? "Paused: its cruise line's checks are paused." : null,
  };
}

/** Each of `caps` in words, the ones this page knows by name, and any other by its name. */
export function capsTexts(caps: Caps): readonly string[] {
  const texts: string[] = [];
  for (const { name, value } of caps) {
    if (name === "maxPages") {
      texts.push(`At most ${counted(value, "page", "pages")} a read.`);
    } else if (name === "pageSize") {
      texts.push(`${counted(value, "cruise", "cruises")} a page.`);
    } else if (name === "maxRequests") {
      texts.push(`At most ${counted(value, "request", "requests")} a read.`);
    } else if (name === "deadlineSeconds") {
      texts.push(`A read stops after ${durationText(value * 1000)}.`);
    } else {
      texts.push(`${name}: ${String(value)}.`);
    }
  }
  return texts;
}

/** The time a line's checks took today, in words; `null` with no check today. */
export function timeText(line: AdminLine): string | null {
  if (line.checks === 0) {
    return null;
  }
  return line.elapsedMs === null
    ? "Time taken: not known, since a check today did not record it."
    : `Time taken: ${durationText(line.elapsedMs)}.`;
}

/** `line`'s use today as the page shows it, paused as `settings` say. */
export function lineView(line: AdminLine, settings: AdminSettings): AdminLineView {
  const paused = settings.pausedLines.includes(line.cruiseLine);
  return {
    cruiseLine: line.cruiseLine,
    name: lineName(line.cruiseLine),
    paused,
    state: paused
      ? "Paused: its searches are not queued from the next day's dispatch."
      : "Not paused.",
    use:
      line.checks === 0
        ? "No search checked today."
        : `${counted(line.checks, "search", "searches")} checked today, with ${counted(line.requests, "request", "requests")}.`,
    time: timeText(line),
    caps: capsTexts(line.caps),
    toggle: paused ? "Resume" : "Pause",
  };
}
