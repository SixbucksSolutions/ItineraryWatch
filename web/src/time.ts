// Dates and times as a person reads them on the web (E0.8-T03, D67, D120 6).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **A date is `YYYY-MM-DD`, a time `h:mm` then `am` or `pm`, with no leading zero and no space,
//   and a date and time the date, one space, then the time** (D67), such as `2029-04-27 1:34am`.
//   ISO 8601's `T` MUST NOT be shown.
// - **A time with a zone, such as when a search was read, is shown in the user's stored time zone;
//   with none stored, in the browser's, labelled with its abbreviation** (D120 6), such as
//   `2029-04-27 1:34am EST`. A zone `Intl` does not know is treated as none.
// - **A port's or a scenic cruising's time is the line's local time, with no zone** (D57, D67): it
//   is reformatted and never converted.

/** The zones a page shows times in: the user's stored zone, if any, and the browser's. */
export interface Zones {
  readonly stored: string | null;
  readonly browser: string | undefined;
}

/** Whether `Intl` knows the IANA zone `zone`. */
function known(zone: string): boolean {
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: zone }).format(0);
    return true;
  } catch {
    return false;
  }
}

/** `hours` (0 to 23) and `minutes` as `h:mmam` or `h:mmpm`. */
function clock(hours: number, minutes: string): string {
  const half = hours < 12 ? "am" : "pm";
  const twelve = hours % 12 === 0 ? 12 : hours % 12;
  return `${String(twelve)}:${minutes}${half}`;
}

/** A line's local time of day, `HH:MM` (D57), as `h:mmam`; `undefined` when it is not one. */
export function localTime(value: string): string | undefined {
  const match = /^(?<hours>[01]\d|2[0-3]):(?<minutes>[0-5]\d)$/u.exec(value);
  const { hours, minutes } = match?.groups ?? {};
  return hours === undefined || minutes === undefined ? undefined : clock(Number(hours), minutes);
}

/** The parts of the time `epoch` (milliseconds) in `zone`, by their type. */
function partsIn(epoch: number, zone: string, named: boolean): ReadonlyMap<string, string> {
  const format = new Intl.DateTimeFormat("en-US", {
    timeZone: zone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
    ...(named ? { timeZoneName: "short" } : {}),
  });
  const parts = new Map<string, string>();
  for (const part of format.formatToParts(epoch)) {
    parts.set(part.type, part.value);
  }
  return parts;
}

/**
 * The instant `iso`, an RFC 3339 time such as the API's `2028-01-17T10:00:05Z`, as
 * `YYYY-MM-DD h:mmam` in the stored zone, or in the browser's with its abbreviation, or in UTC,
 * labelled, when neither is known; `undefined` when `iso` is not a time.
 */
export function instant(iso: string, zones: Zones): string | undefined {
  const epoch = Date.parse(iso);
  if (!/^\d{4}-\d{2}-\d{2}T/u.test(iso) || Number.isNaN(epoch)) {
    return undefined;
  }
  const stored = zones.stored !== null && known(zones.stored) ? zones.stored : undefined;
  const browser = zones.browser !== undefined && known(zones.browser) ? zones.browser : undefined;
  const zone = stored ?? browser ?? "UTC";
  const named = stored === undefined;
  const parts = partsIn(epoch, zone, named);
  const part = (type: string): string => parts.get(type) ?? "";
  const text = `${part("year")}-${part("month")}-${part("day")} ${clock(Number(part("hour")), part("minute"))}`;
  return named ? `${text} ${part("timeZoneName") || zone}` : text;
}
