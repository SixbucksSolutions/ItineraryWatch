/**
 * The one report every probe returns, whatever the cruise line and however it fetched the search
 * (the v0.1 epic, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A probe MUST report `outcome: "read"` only when it positively recognised the response as the
 *   search's results. Every other response MUST be `outcome: "failed"` with a `reason` (D9). A 200
 *   alone MUST NOT count as a read.
 * - A probe MUST load each search once, with no loops or retries. Where the search's results carry
 *   no departure dates, it MAY also make one request for each of the first 3 results' sailings
 *   (D23), each recorded in `subrequests`.
 */

/** The cruise lines that have a probe. */
export type CruiseLine = "celebrity" | "norwegian";

/** How the probe loaded the search. E0.1-T03-S01 adds `"browser_rendering"`. */
export type ProbeMethod = "plain_fetch";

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
  | "not_implemented";

/** What a count counts. */
export type CountUnit = "itineraries" | "sailings" | "unknown";

/** The HTTP facts of the response the report is about. All are null when no response came back. */
export interface HttpFacts {
  readonly status: number | null;
  readonly server: string | null;
  readonly contentType: string | null;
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
}

/** What a probe needs from outside, so a test can give it recorded responses. */
export interface ProbeDeps {
  readonly fetch: (input: string, init?: RequestInit) => Promise<Response>;
  readonly now: () => Date;
}

/** The deps a deployed probe uses: the runtime's fetch and clock. */
export const liveDeps: ProbeDeps = {
  fetch: (input, init) => fetch(input, init),
  now: () => new Date(),
};

/** The HTTP facts of a response. */
export function httpFacts(response: Response): HttpFacts {
  return {
    status: response.status,
    server: response.headers.get("server"),
    contentType: response.headers.get("content-type"),
  };
}

/** The HTTP facts when no response came back. */
export const NO_RESPONSE: HttpFacts = { status: null, server: null, contentType: null };
