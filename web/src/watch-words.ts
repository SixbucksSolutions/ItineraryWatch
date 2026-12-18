// The pieces a watch's page and its form write their sentences in (E0.12-T03-S02): plain words,
// and the dates and times among them, which `Pieces.svelte` draws so that a date, or a date with
// its time, never breaks inside where its line could hold it (the mock's rulings, "Also"). RFC 2119
// keywords; the capitals are load-bearing.
//
// - **A date stays `YYYY-MM-DD`** (D67), and **a time a person reads is `time.ts`' `instant`**,
//   in the stored zone or the browser's, labelled.
// - **A weekday is the date's own, in UTC**, since a date here is a UTC day or a sailing's date,
//   never a moment.
import { instant, type Zones } from "./time.ts";

/** A piece of a sentence: words, a date, a date with its weekday, or a moment's date and time. */
export type Piece =
  | { readonly kind: "text"; readonly text: string }
  | { readonly kind: "date"; readonly date: string }
  | { readonly kind: "weekday"; readonly weekday: string; readonly date: string }
  | {
      readonly kind: "instant";
      readonly iso: string;
      readonly date: string;
      readonly time: string;
    };

/** A sentence, in its pieces. */
export type Words = readonly Piece[];

const WEEKDAYS = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

/** Words: `text` as one piece. */
export function text(said: string): Piece {
  return { kind: "text", text: said };
}

/** The date `date`, `YYYY-MM-DD`. */
export function date(day: string): Piece {
  return { kind: "date", date: day };
}

/** The weekday of `day`, a `YYYY-MM-DD` date, in English, or `""` when it is not a date. */
export function weekdayOf(day: string): string {
  const epoch = Date.parse(`${day}T00:00:00Z`);
  return Number.isNaN(epoch) ? "" : (WEEKDAYS[new Date(epoch).getUTCDay()] ?? "");
}

/** The date `day` with its weekday before it, such as "Sunday 2028-01-09". */
export function weekday(day: string): Piece {
  return { kind: "weekday", weekday: weekdayOf(day), date: day };
}

/**
 * The moment `iso` as `time.ts`' `instant` writes it in `zones`, its date and its time apart, or
 * the words `iso` itself when it is not a time.
 */
export function moment(iso: string, zones: Zones): Piece {
  const written = instant(iso, zones);
  if (written === undefined) {
    return text(iso);
  }
  const space = written.indexOf(" ");
  return { kind: "instant", iso, date: written.slice(0, space), time: written.slice(space + 1) };
}

/** A sentence of `parts`, each a piece or plain words. */
export function words(...parts: readonly (Piece | string)[]): Words {
  return parts.map((part) => (typeof part === "string" ? text(part) : part));
}

/** A sentence's text, as a person reads it, for a test or an accessible name; none is `""`. */
export function plain(sentence: Words | null | undefined): string {
  return (sentence ?? [])
    .map((piece) => {
      switch (piece.kind) {
        case "text":
          return piece.text;
        case "date":
          return piece.date;
        case "weekday":
          return `${piece.weekday} ${piece.date}`;
        case "instant":
          return `${piece.date} ${piece.time}`;
        default:
          return "";
      }
    })
    .join("");
}

/** `n` of a thing, such as "1 sailing" or "13 sailings", the two kept on one line. */
export function count(n: number, one: string, many = `${one}s`): string {
  return `${String(n)}\u00A0${n === 1 ? one : many}`;
}
