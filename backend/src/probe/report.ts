/**
 * The one report every probe returns, whatever the cruise line and however it fetched the search
 * (the v0.1 epic, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A probe MUST report `outcome: "read"` only when it positively recognised the response as the
 *   search's results. Every other response MUST be `outcome: "failed"` with a `reason` (D9). A 200
 *   alone MUST NOT count as a read.
 * - A probe MUST load each search once, with no loops or retries: one plain request, or one page
 *   load through Browser Rendering. Where the search's results carry no departure dates, a
 *   plain-fetch probe MAY also make one request for each of the first 3 results' sailings (D23),
 *   each recorded in `subrequests`.
 * - A plain-fetch report's `browser` MUST be null; a Browser Rendering report's MUST NOT be.
 */

import type { PageLoad, PagePlan } from "./browser";

/** The cruise lines that have a probe. */
export type CruiseLine = "celebrity" | "norwegian";

/** How the probe loaded the search: one plain request, or one page load through Browser Rendering. */
export type ProbeMethod = "plain_fetch" | "browser_rendering";

/**
 * Why a read failed. Each names one kind of failure, so a run's record can be compared across
 * lines and methods.
 */
export type FailureReason =
  /** The request threw before any response: DNS, TLS, a reset connection or a timeout. */
  | "unreachable"
  /** The site refused the request: a 401, 403 or 429, or a block page such as Akamai's "Access Denied". */
  | "refused"
  /** The site answered with a bot challenge or sensor page instead of the search. */
  | "challenge"
  /** The site answered with a maintenance page, such as Celebrity's 200 "Under Maintenance". */
  | "maintenance_page"
  /** Any other status than 200 that is not a refusal. */
  | "http_status"
  /** The body was meant to be JSON and did not parse as JSON. */
  | "not_json"
  /** The body parsed, but did not hold what the probe looks for where it looks for it. */
  | "unexpected_shape"
  /** The response did not echo the search's own filters, so it may be some other search's results. */
  | "filters_not_echoed"
  /** The response said there are more results than it held, so the read is partial. */
  | "incomplete"
  /** No results, and nothing in the response said the site itself found none (D9). */
  | "empty_unconfirmed"
  /** The probe for this line is not written yet. */
  | "not_implemented"
  /**
   * The Browser Rendering binding could not launch a browser, or the browser failed, before the
   * site's answer could be judged. It is not the site's doing.
   */
  | "browser_error";

/** What a count counts. */
export type CountUnit = "itineraries" | "sailings" | "unknown";

/** The HTTP facts of the response the report is about. All are null when no response came back. */
export interface HttpFacts {
  readonly status: number | null;
  readonly server: string | null;
  readonly contentType: string | null;
  /** The response's `cf-cache-status`, such as `HIT` or `DYNAMIC`. */
  readonly cacheStatus: string | null;
  /** The response's `age` in seconds, as sent: how long a cache has held it. */
  readonly age: string | null;
}

/** How many results the search has, and what kind of thing it counted (D5). */
export interface ResultCount {
  readonly value: number;
  readonly unit: CountUnit;
}

/** Results on one ship. */
export interface ShipCount {
  /** The ship's name, such as "Celebrity Eclipse", or its code when no name is known. */
  readonly ship: string;
  /** The line's own code for the ship, such as "EC", when known. */
  readonly shipCode: string | null;
  readonly count: number;
}

/** One of the first few results, by ship and departure date (D5). */
export interface ResultSummary {
  readonly ship: string;
  /** The sailing's departure date, `YYYY-MM-DD`, or null when the response does not give one. */
  readonly departureDate: string | null;
  /** The line's code for the itinerary, such as `EC12D059`, when known. */
  readonly itineraryCode: string | null;
  /** The itinerary's title as the line gives it, when known. */
  readonly title: string | null;
}

/** One request made after the search itself, such as a sailings request (D23). */
export interface Subrequest {
  readonly url: string;
  readonly outcome: "read" | "failed";
  readonly http: HttpFacts;
  readonly reason: FailureReason | null;
}

/** The market the site served, when it says (Norwegian's `x-nclh-country`, a `currencyCode`). */
export interface Market {
  readonly country: string | null;
  readonly currency: string | null;
}

/** What the browser saw on a Browser Rendering load. */
export interface BrowserFacts {
  /** The URL the page ended on, or null when the load never got that far. */
  readonly finalUrl: string | null;
  /** The page's `<title>`, or null. */
  readonly title: string | null;
  /** `navigator.webdriver` as the page saw it; null when it was not read. */
  readonly webdriver: boolean | null;
  /** `navigator.userAgent` as the page saw it; null when it was not read. */
  readonly userAgent: string | null;
  /** How many responses the page fetched that the line's reader watches. */
  readonly watchedResponses: number;
}

/** What one probe run read from one search, or exactly why it could not. */
export interface ProbeReport {
  readonly line: CruiseLine;
  readonly method: ProbeMethod;
  /** The search URL a user would use on the line's site (D2). */
  readonly searchUrl: string;
  /** The URL the probe fetched for it, which MAY differ, such as Norwegian's search API. */
  readonly requestUrl: string;
  /** When the search was fetched, ISO 8601 in UTC. */
  readonly fetchedAt: string;
  readonly outcome: "read" | "failed";
  readonly http: HttpFacts;
  /** Null exactly when `outcome` is `"read"`. */
  readonly reason: FailureReason | null;
  /** One sentence on what was seen, for a person reading the report. */
  readonly detail: string;
  /** Null when the count could not be read. */
  readonly count: ResultCount | null;
  /** Null when the response does not give counts per ship. */
  readonly perShip: readonly ShipCount[] | null;
  /** Null when the response does not give results by ship and departure date. */
  readonly results: readonly ResultSummary[] | null;
  readonly market: Market | null;
  readonly subrequests: readonly Subrequest[];
  /** What the report cannot say and why, such as a results request that is not known. */
  readonly notes: readonly string[];
  /** What the browser saw, on a Browser Rendering report; null on every plain-fetch report. */
  readonly browser: BrowserFacts | null;
}

/**
 * What a probe needs from outside, so a test can give it recorded responses and constructed page
 * loads. The Worker's own deps are built from its `env` (backend/src/index.ts).
 */
export interface ProbeDeps {
  readonly fetch: (input: string, init?: RequestInit) => Promise<Response>;
  readonly now: () => Date;
  /** Loads one page through Browser Rendering, once (backend/src/probe/browser.ts). */
  readonly loadPage: (plan: PagePlan) => Promise<PageLoad>;
}

/** The HTTP facts of a response. */
export function httpFacts(response: Response): HttpFacts {
  return {
    status: response.status,
    server: response.headers.get("server"),
    contentType: response.headers.get("content-type"),
    cacheStatus: response.headers.get("cf-cache-status"),
    age: response.headers.get("age"),
  };
}

/** The HTTP facts when no response came back. */
export const NO_RESPONSE: HttpFacts = {
  status: null,
  server: null,
  contentType: null,
  cacheStatus: null,
  age: null,
};

/** A redirect's `Location` header and the URL of the request it answered, which it resolves against. */
export interface Redirect {
  readonly location: string | null;
  readonly requestUrl: string;
}

/** The longest redirect target a `detail` names, in characters. */
const MAX_LOCATION_CHARS = 200;

/**
 * A sentence saying where a 3xx answer's `Location` header points, to end a failure's `detail`
 * with, or an empty string when the status is not 3xx or no redirect is given. It names only the
 * scheme, host and path: the query string and fragment MUST NOT be reported, since they could carry
 * a token, and neither MAY any user name or password in the URL.
 */
export function redirectSentence(status: number | null, redirect: Redirect | undefined): string {
  if (status === null || status < 300 || status > 399 || redirect === undefined) {
    return "";
  }
  const location = redirect.location?.trim() ?? "";
  if (location === "") {
    return " It carried no Location header.";
  }
  let target: URL;
  try {
    target = new URL(location, redirect.requestUrl);
  } catch {
    return " Its Location header is not a URL.";
  }
  const where = `${target.protocol}//${target.host}${target.pathname}`;
  const cut = where.length > MAX_LOCATION_CHARS ? `${where.slice(0, MAX_LOCATION_CHARS)}…` : where;
  const dropped = target.search !== "" || target.hash !== "" ? ", its query left out" : "";
  return ` Its Location header points to ${cut}${dropped}.`;
}
