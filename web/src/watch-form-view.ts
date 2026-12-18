// The state of the watch's form (E0.8-T03-S01, E0.12-T03-S02), as `watch-form.ts` shows it: its
// phases, its words, and its removal's. RFC 2119 keywords; the capitals are load-bearing.
//
// - **Nothing that depends on the session is drawn until the session is known** (the mock's
//   ruling 7): `UNKNOWN` draws nothing.
// - **The removal's filled button, its default, is "No, keep it"**, and "Yes, remove it" is
//   outlined in the bad color (the mock's agreed 4); its words become "Removing" while it is sent.
import { watchHref } from "./home.ts";
import {
  type FieldView,
  type FocusView,
  type ProblemView,
  TITLE_FIELD,
  type UrlFieldView,
  urlFields,
} from "./watch-fields.ts";

/** What the form shows: nothing yet, a sign-in, the shapes, a failure, Not found, or the form. */
export type FormPhase = "unknown" | "signedOut" | "loading" | "failed" | "notFound" | "ready";

/** The change page's removal. */
export interface RemovalView {
  /** Whether the confirmation is shown. */
  readonly asking: boolean;
  /** "Remove “…”?" */
  readonly question: string;
  /** Whether the removal is being sent, so that its button waits. */
  readonly busy: boolean;
  /** The removal's button's words: "Yes, remove it", or "Removing" while it is sent. */
  readonly yesText: string;
  /** Why the watch was not removed, or `null`. */
  readonly failed: string | null;
}

/** The form's state. */
export interface WatchFormView {
  readonly phase: FormPhase;
  /** "Make a new watch" or "Change this watch", drawn from the first and kept in every state (D260). */
  readonly heading: string;
  /** Under the heading, signed out: what signing in is for; else `""`. */
  readonly prompt: string;
  /** The loading state's words, for a screen reader alone (D260). */
  readonly loading: string;
  /** The link back: to the watch, by its name, or to the watches. `null` until it is known. */
  readonly back: { readonly href: string; readonly text: string } | null;
  /** Whether "Sign in" is offered. */
  readonly canSignIn: boolean;
  /** A failure of the page itself, in words, or `null`. */
  readonly error: string | null;
  readonly title: FieldView;
  readonly urls: readonly UrlFieldView[];
  /** The summary's heading, or `""` with nothing wrong. */
  readonly problemsHeading: string;
  readonly problems: readonly ProblemView[];
  /** Whether the watch is being sent, so that its button waits. */
  readonly saving: boolean;
  readonly submitLabel: string;
  /** The submit button's words: its label, or "Saving" while the watch is sent. */
  readonly saveText: string;
  /** Why the watch was not saved, or `null`. */
  readonly notSaved: string | null;
  /** Where "Cancel" goes: `/`, or the watch's own page. */
  readonly cancelHref: string;
  /** The removal, on the change page alone. */
  readonly removal: RemovalView | null;
  readonly focus: FocusView | null;
}

/**
 * The words under the heading for a visitor who is not signed in, for a new watch and for a change,
 * and the line after them.
 */
export const SIGN_IN = {
  make: "Sign in to make a watch.",
  change: "Sign in to change this watch.",
  lead: "You will come straight back to this page.",
} as const;

/** The words that head a failure to load the page, under the page's own heading (D260). */
export const FAILED_HEADING = "This page could not be loaded";

/** The words of the removal's own button. */
export const YES = "Yes, remove it";

/** The ids of the summary of errors, the submit button, and the removal's parts. */
export const IDS = {
  problems: "problems",
  submit: "save",
  question: "remove-question",
  ask: "remove-ask",
  remove: "remove-yes",
} as const;

/** The form's state before its heading is known. */
export const UNKNOWN: WatchFormView = {
  phase: "unknown",
  heading: "",
  prompt: "",
  loading: "",
  back: null,
  canSignIn: false,
  error: null,
  title: TITLE_FIELD,
  urls: urlFields(),
  problemsHeading: "",
  problems: [],
  saving: false,
  submitLabel: "",
  saveText: "",
  notSaved: null,
  cancelHref: "/",
  removal: null,
  focus: null,
};

/**
 * What the page draws before the session is known and keeps in every state (D260): a new watch's
 * heading and link back, or `id`'s heading. Nothing in it depends on the session.
 */
export function knownView(id: string | undefined): WatchFormView {
  return id === undefined
    ? {
        ...UNKNOWN,
        heading: "Make a new watch",
        loading: "Loading the form",
        back: { href: "/", text: "Your watches" },
        submitLabel: "Save this watch",
        saveText: "Save this watch",
      }
    : {
        ...UNKNOWN,
        heading: "Change this watch",
        loading: "Loading this watch",
        submitLabel: "Save the changes",
        saveText: "Save the changes",
        cancelHref: watchHref(id),
      };
}

/** The change page's removal, before it is asked for, of the watch named `title`. */
export function removalOf(title: string): RemovalView {
  return { asking: false, question: `Remove “${title}”?`, busy: false, yesText: YES, failed: null };
}
