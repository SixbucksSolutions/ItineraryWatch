/**
 * What the Browser Rendering probes' readers share (E0.1-T03-S01): the rules both lines judge a page
 * load by first, the bot-challenge check, and the note every browser report carries.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - Everything here MUST be pure: it reads a `PageLoad` and never loads or fetches.
 * - Every browser report MUST carry `BROWSER_NOTE`, since the probe does not disguise the browser
 *   (Terry's open decision), and a reader of the report needs to know that.
 */

import type { PageLoad } from "./browser";
import type { BrowserFacts, FailureReason, HttpFacts } from "./report";

/** The note every browser report carries on how the browser presented itself. */
export const BROWSER_NOTE =
  "The browser was not disguised: it ran with Browser Rendering's own User-Agent and its automation flag (navigator.webdriver) left as it is, because disguising it is Terry's open decision.";

/** How long a quoted message MAY be in a `detail`. */
const MAX_QUOTED = 200;

/** Shortens a message to quote in a `detail`, on one line. */
export function quote(message: string): string {
  const oneLine = message.replaceAll(/\s+/gu, " ").trim();
  return oneLine.length > MAX_QUOTED ? `${oneLine.slice(0, MAX_QUOTED)}…` : oneLine;
}

/** The `browser` facts of a report, from the load. */
export function browserFacts(load: PageLoad): BrowserFacts {
  return {
    finalUrl: load.finalUrl,
    title: load.title,
    webdriver: load.webdriver,
    userAgent: load.userAgent,
    watchedResponses: load.captured.length,
  };
}

/** What `navigator.webdriver` was, in words, for a `detail`. */
export function webdriverWords(load: PageLoad): string {
  return load.webdriver === null ? "not read" : String(load.webdriver);
}

/** A failure the readers report before looking at what the page fetched. */
export interface LoadFailure {
  readonly reason: FailureReason;
  readonly detail: string;
}

function describeHttp(http: HttpFacts): string {
  const server = http.server === null ? "with no server header" : `from server ${http.server}`;
  return `HTTP ${String(http.status)} ${server}`;
}

/**
 * The rules both lines apply first, in order: a browser that did not launch, a page that never
 * answered, and a page that refused the browser. Null when none applies.
 */
export function loadFailure(load: PageLoad, lineName: string): LoadFailure | null {
  const { error, document } = load;
  // Rule 1: the browser did not launch.
  if (error?.stage === "launch") {
    return {
      reason: "browser_error",
      detail: `Browser Rendering could not launch a browser: ${quote(error.message)}.`,
    };
  }
  // Rule 2: the page never answered.
  if (error?.stage === "navigate" && document.status === null) {
    return {
      reason: "unreachable",
      detail: `The browser's load of ${lineName}'s search page failed before any response: ${quote(error.message)}.`,
    };
  }
  // Rule 3: the page refused the browser.
  const deniedTitle = load.title !== null && /access denied/iu.test(load.title) ? load.title : null;
  if (
    document.status === 401 ||
    document.status === 403 ||
    document.status === 429 ||
    deniedTitle !== null
  ) {
    return {
      reason: "refused",
      detail: `${lineName} refused the browser's load of its search page with ${describeHttp(document)}${deniedTitle === null ? "" : `, titled "${quote(deniedTitle)}"`}; navigator.webdriver was ${webdriverWords(load)}.`,
    };
  }
  return null;
}

/** Words that mark a bot challenge or block page rather than the search. */
const CHALLENGE =
  /access denied|pardon our interruption|captcha|are you a (?:human|robot)|verify (?:that )?you are (?:a )?human|press (?:&|and) hold/iu;

/** True when the page's title or text looks like a bot challenge. */
export function looksLikeChallenge(load: PageLoad): boolean {
  return CHALLENGE.test(load.title ?? "") || CHALLENGE.test(load.text);
}

/** The wait's error message, as a clause to end a `detail` with, or an empty string. */
export function waitClause(load: PageLoad): string {
  return load.error === null
    ? ""
    : ` The load's ${load.error.stage} step said: ${quote(load.error.message)}.`;
}
