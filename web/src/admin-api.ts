// The API's admin routes, for `/admin` (E0.9-T03-S01; D147, D150, D152, D155): `GET /admin/searches`,
// `GET /admin/lines`, `GET /admin/settings` and `PATCH /admin/settings`; and `GET /admin/users`
// (E0.12-T03-S05; D212, D214, D252). RFC 2119 keywords; the capitals are load-bearing.
//
// - **Each answer's shape MUST be checked whole before the page reads it**, as `watch-api.ts`'
//   readers do: an answer of another shape is the client's "unexpected" failure, in words. A line
//   this app does not name (`LINES`) is refused whole, so that a pause switch can never be offered
//   for a line the page cannot send back.
// - **Only what the page shows is kept from an answer**: a search's id only as the key of its list
//   item, never shown. The admin routes answer no watch's title, owner, user id or address, and
//   nothing here would keep one if they did, **but `GET /admin/users`**, whose users' ids and
//   addresses are what an admin chooses whom to act as from (D252): each id MUST be a UUIDv4 in
//   lowercase with hyphens, since it is sent back as `X-Act-As`, and each address a string.
// - **A search's URL MUST be `https://`** (`watch-api.ts`' `searchOf`), since the page puts it in a
//   link.
// - **`PATCH /admin/settings` is sent the whole settings item** (D147, 4 and 5), and the last write
//   wins: no version is sent or checked.
import type { Result } from "./api.ts";
import {
  type Call,
  type CruiseLine,
  checkOf,
  type LatestCheck,
  lineOf,
  searchOf,
} from "./watch-api.ts";
import { isUuidV4 } from "./uuid.ts";

/** The fewest days between reminders: 1 is every day (`store`'s `MIN_REMINDER_DAYS`). */
export const MIN_REMINDER_DAYS = 1;

/** The most days between reminders (`store`'s `MAX_REMINDER_DAYS`). */
export const MAX_REMINDER_DAYS = 30;

/**
 * The instance's settings, `GET` and `PATCH /admin/settings`' JSON: how often the admins are
 * reminded while a search keeps failing, 1 to 30 days or `null` for never, and the paused lines.
 */
export interface AdminSettings {
  readonly reminderDays: number | null;
  readonly pausedLines: readonly CruiseLine[];
}

/** One search the watches hold, as `GET /admin/searches` answers it. */
export interface AdminSearch {
  /** The search's id, kept as the key of its list item only, and never shown. */
  readonly id: string;
  readonly cruiseLine: CruiseLine;
  readonly url: string;
  /** Whether its line was paused when it was read. */
  readonly paused: boolean;
  /** Whether its latest check failed, its line not paused. */
  readonly failing: boolean;
  /** The day it started failing, while it is failing. */
  readonly failingSince: string | null;
  /** The day of its latest successful read. */
  readonly lastReadDay: string | null;
  /** Its latest check, or `null` before its first. */
  readonly latestCheck: LatestCheck | null;
}

/** One of a line's fixed caps on one read (D57, D89): its name in the API and its whole number. */
export interface Cap {
  readonly name: string;
  readonly value: number;
}

/** A line's fixed caps on one read, in the API's order. */
export type Caps = readonly Cap[];

/** One cruise line's use today, as `GET /admin/lines` answers it. */
export interface AdminLine {
  readonly cruiseLine: CruiseLine;
  readonly paused: boolean;
  /** How many of its searches were checked today. */
  readonly checks: number;
  /** The requests those checks made. */
  readonly requests: number;
  /** The time those checks took, in milliseconds, or `null` when one of them did not record it. */
  readonly elapsedMs: number | null;
  readonly caps: Caps;
}

/** `GET /admin/lines`' answer: the UTC day it counts as today (D152), and each line's use. */
export interface AdminLines {
  readonly day: string;
  readonly lines: readonly AdminLine[];
}

/** A user who is not an admin, as `GET /admin/users` answers them: whom an admin can act as. */
export interface AdminUser {
  readonly id: string;
  readonly email: string;
}

/** The admin routes the client calls. */
export interface AdminApi {
  /** `GET /admin/searches`: every search the watches hold, failing first. */
  readonly adminSearches: () => Promise<Result<readonly AdminSearch[]>>;
  /** `GET /admin/lines`: each line's use today. */
  readonly adminLines: () => Promise<Result<AdminLines>>;
  /** `GET /admin/settings`: the settings, the defaults when none are stored. */
  readonly adminSettings: () => Promise<Result<AdminSettings>>;
  /** `PATCH /admin/settings`: replaces the settings whole, and answers what was stored. */
  readonly changeAdminSettings: (settings: AdminSettings) => Promise<Result<AdminSettings>>;
  /** `GET /admin/users`: the users who are not admins, by address (E0.12-T02-S05, D252). */
  readonly adminUsers: () => Promise<Result<readonly AdminUser[]>>;
}

const DATE = /^\d{4}-\d{2}-\d{2}$/u;

/** Whether `value` is a JSON object, whose fields are each still to be checked. */
function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `value`'s fields, or none when it is not a JSON object. */
function fieldsOf(value: unknown): Readonly<Record<string, unknown>> {
  return isRecord(value) ? value : {};
}

/** Each of `value`'s items read by `read`, or `undefined` when it is not a list or one is not. */
function listOf<T>(value: unknown, read: (item: unknown) => T | undefined): T[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  const found: T[] = [];
  for (const item of value as readonly unknown[]) {
    const one = read(item);
    if (one === undefined) {
      return undefined;
    }
    found.push(one);
  }
  return found;
}

/** Whether `value` is a whole number of zero or more. */
function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}

/** A day, `YYYY-MM-DD`, or `null`, from `value`; `undefined` when it is neither. */
function dayOrNull(value: unknown): string | null | undefined {
  if (value === null) {
    return null;
  }
  return typeof value === "string" && DATE.test(value) ? value : undefined;
}

/** The settings from `value`, or `undefined` when it is not them. */
export function adminSettingsOf(value: unknown): AdminSettings | undefined {
  const { reminderDays, pausedLines: lines } = fieldsOf(value);
  const pausedLines = listOf(lines, lineOf);
  const days =
    reminderDays === null ||
    (isCount(reminderDays) &&
      reminderDays >= MIN_REMINDER_DAYS &&
      reminderDays <= MAX_REMINDER_DAYS);
  if (!days || pausedLines === undefined || new Set(pausedLines).size !== pausedLines.length) {
    return undefined;
  }
  return { reminderDays, pausedLines };
}

/** One search from `value`, or `undefined` when it is not one. */
export function adminSearchOf(value: unknown): AdminSearch | undefined {
  const fields = fieldsOf(value);
  const search = searchOf(fields);
  const {
    id,
    paused,
    failing,
    failingSince: since,
    lastReadDay: lastRead,
    latestCheck: check,
  } = fields;
  const failingSince = dayOrNull(since);
  const lastReadDay = dayOrNull(lastRead);
  const latestCheck = checkOf(check);
  if (
    search === undefined ||
    typeof id !== "string" ||
    id === "" ||
    typeof paused !== "boolean" ||
    typeof failing !== "boolean" ||
    failingSince === undefined ||
    lastReadDay === undefined ||
    latestCheck === undefined
  ) {
    return undefined;
  }
  return { id, ...search, paused, failing, failingSince, lastReadDay, latestCheck };
}

/** The searches from `value`, `GET /admin/searches`' JSON, or `undefined` when it is not that. */
export function adminSearchesOf(value: unknown): readonly AdminSearch[] | undefined {
  const { searches } = fieldsOf(value);
  return listOf(searches, adminSearchOf);
}

/** A line's caps from `value`, an object of whole numbers, or `undefined` when it is not that. */
function capsOf(value: unknown): Caps | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const caps: Cap[] = [];
  for (const [name, cap] of Object.entries(value)) {
    if (!isCount(cap)) {
      return undefined;
    }
    caps.push({ name, value: cap });
  }
  return caps;
}

/** One line's use from `value`, or `undefined` when it is not that. */
export function adminLineOf(value: unknown): AdminLine | undefined {
  const { cruiseLine: line, paused, checks, requests, elapsedMs, caps: capped } = fieldsOf(value);
  const cruiseLine = lineOf(line);
  const caps = capsOf(capped);
  if (
    cruiseLine === undefined ||
    typeof paused !== "boolean" ||
    !isCount(checks) ||
    !isCount(requests) ||
    (elapsedMs !== null && !isCount(elapsedMs)) ||
    caps === undefined
  ) {
    return undefined;
  }
  return { cruiseLine, paused, checks, requests, elapsedMs, caps };
}

/** Each line's use from `value`, `GET /admin/lines`' JSON, or `undefined` when it is not that. */
export function adminLinesOf(value: unknown): AdminLines | undefined {
  const { day, lines: used } = fieldsOf(value);
  const lines = listOf(used, adminLineOf);
  if (typeof day !== "string" || !DATE.test(day) || lines === undefined) {
    return undefined;
  }
  return { day, lines };
}

/** One user from `value`, or `undefined` when it is not one. */
export function adminUserOf(value: unknown): AdminUser | undefined {
  const { id, email } = fieldsOf(value);
  return isUuidV4(id) && typeof email === "string" && email.trim() !== ""
    ? { id, email }
    : undefined;
}

/** The users from `value`, `GET /admin/users`' JSON, or `undefined` when it is not that. */
export function adminUsersOf(value: unknown): readonly AdminUser[] | undefined {
  const { users } = fieldsOf(value);
  return listOf(users, adminUserOf);
}

/** The admin routes, each sent and read through `call`. */
export function adminCalls(call: Call): AdminApi {
  return {
    adminSearches: () => call("GET", "/admin/searches", undefined, adminSearchesOf),
    adminLines: () => call("GET", "/admin/lines", undefined, adminLinesOf),
    adminSettings: () => call("GET", "/admin/settings", undefined, adminSettingsOf),
    changeAdminSettings: (settings) =>
      call(
        "PATCH",
        "/admin/settings",
        { reminderDays: settings.reminderDays, pausedLines: [...settings.pausedLines] },
        adminSettingsOf,
      ),
    adminUsers: () => call("GET", "/admin/users", undefined, adminUsersOf),
  };
}
