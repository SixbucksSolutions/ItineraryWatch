/**
 * Norwegian's Browser Rendering probe (E0.1-T03-S01, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * It loads the Norwegian search page once through Browser Rendering and reads the results from the
 * page's own call to the search API, which the browser makes as the page loads
 * (docs/research/norwegian-search.md). The page asks 12 itineraries at a time, and on an empty
 * search makes a second, unfiltered call for its "Featured Itineraries".
 *
 * - A run MUST call `deps.loadPage` exactly once and `deps.fetch` never, so no sailings call is made
 *   (D23's calls are the plain probe's) and every result's `departureDate` is null.
 * - Only a search API call carrying the search's own destinations, dates and durations MAY be read.
 *   An unfiltered call, such as the one behind "Featured Itineraries", MUST NOT be used.
 * - The call MUST be judged by the plain probe's rules (`readNorwegianSearch`), except that a total
 *   above the itineraries held is not `incomplete`: the page asks 12 at a time and the probe presses
 *   nothing, so a read counts the total and lists the itineraries held (D9).
 * - `readNorwegianPage` MUST be pure: it never loads or fetches.
 * - A report MUST NOT carry a response's body, a cookie or any header but `x-nclh-country`, the two cache facts of its HTTP facts, and a
 *   redirect's `location` only as its scheme, host and path.
 */

import type { CapturedResponse, PageLoad, PagePlan } from "./browser";
import {
  BROWSER_NOTE,
  browserFacts,
  loadFailure,
  looksLikeChallenge,
  quote,
  waitClause,
} from "./browser-report";
import { NORWEGIAN_SEARCH_URL, norwegianPerShip, readNorwegianSearch } from "./norwegian";
import type {
  FailureReason,
  HttpFacts,
  Market,
  ProbeDeps,
  ProbeReport,
  ResultCount,
  ResultSummary,
  ShipCount,
} from "./report";

/**
 * The search API the page calls: un-prefixed, as the page called it in browser runs 1 and 2, and
 * under the `/us/en/` market prefix, which the page MAY call.
 */
const SEARCH_APIS: ReadonlySet<string> = new Set([
  "https://www.ncl.com/api/v2/vacations/search",
  "https://www.ncl.com/us/en/api/v2/vacations/search",
]);

/** The search URL's parameters a captured call MUST carry, with the same values, to be read. */
const FILTER_PARAMS = ["destinations", "dates", "durations"] as const;

/** How many itineraries the page asks for at a time (docs/research/norwegian-search.md). */
const PAGE_BATCH = 12;

const COUNT_NOTE =
  "The count counts itineraries, not sailings (D5); one itinerary can have several sailings.";

const SOURCE_NOTE =
  "The results are the page's own call to Norwegian's search API, which the browser made as the page loaded; the probe sent no request of its own.";

const DATES_NOTE =
  'The results carry no departure dates: the page requests sailings only when a user presses "View Dates", and the probe pressed nothing.';

function isSearchApi(url: string): boolean {
  try {
    const parsed = new URL(url);
    return SEARCH_APIS.has(`${parsed.origin}${parsed.pathname}`);
  } catch {
    return false;
  }
}

/** How to load Norwegian's page: the search URL, watching every GET of the search API. */
export const NORWEGIAN_PAGE_PLAN: PagePlan = {
  url: NORWEGIAN_SEARCH_URL,
  watch: (url, method) => method.toUpperCase() === "GET" && isSearchApi(url),
};

/** A parameter's comma-separated values, as a set, or null when the parameter is absent. */
function values(params: URLSearchParams, name: string): Set<string> | null {
  const value = params.get(name);
  if (value === null) {
    return null;
  }
  return new Set(
    value
      .split(",")
      .map((part) => part.trim())
      .filter((part) => part !== ""),
  );
}

function sameSet(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  return a.size === b.size && [...a].every((item) => b.has(item));
}

/** True for a search API GET whose filters are the search's own, in any order within each. */
function isFilteredSearch(captured: CapturedResponse): boolean {
  if (!NORWEGIAN_PAGE_PLAN.watch(captured.url, captured.method, captured.requestBody)) {
    return false;
  }
  const own = new URL(NORWEGIAN_SEARCH_URL).searchParams;
  const theirs = new URL(captured.url).searchParams;
  return FILTER_PARAMS.every((name) => {
    const wanted = values(own, name);
    const got = values(theirs, name);
    return wanted !== null && got !== null && sameSet(wanted, got);
  });
}

interface Judgement {
  readonly outcome: "read" | "failed";
  readonly reason: FailureReason | null;
  readonly detail: string;
  readonly count: ResultCount | null;
  readonly perShip: readonly ShipCount[] | null;
  readonly results: readonly ResultSummary[] | null;
  readonly market: Market | null;
  readonly notes: readonly string[];
}

function failure(reason: FailureReason, detail: string): Judgement {
  return {
    outcome: "failed",
    reason,
    detail,
    count: null,
    perShip: null,
    results: null,
    market: null,
    notes: [],
  };
}

function report(
  load: PageLoad,
  fetchedAt: Date,
  source: { readonly url: string; readonly http: HttpFacts } | null,
  judgement: Judgement,
): ProbeReport {
  return {
    line: "norwegian",
    method: "browser_rendering",
    searchUrl: NORWEGIAN_SEARCH_URL,
    requestUrl: source?.url ?? NORWEGIAN_SEARCH_URL,
    fetchedAt: fetchedAt.toISOString(),
    ...judgement,
    http: source?.http ?? load.document,
    subrequests: [],
    notes: [...judgement.notes, BROWSER_NOTE],
    browser: browserFacts(load),
  };
}

/** Judges the page's filtered search call. */
function judgeSearch(search: CapturedResponse): Judgement {
  // A redirect's body can never be read, so a capture with no body that did not answer 200 is
  // judged by its status alone, as the plain probe judges it.
  if (search.body === null && search.http.status === 200) {
    return failure(
      "browser_error",
      `The browser saw the page's search API call (HTTP ${String(search.http.status)}) but could not read its body.`,
    );
  }
  const reading = readNorwegianSearch(NORWEGIAN_SEARCH_URL, search.http, search.body ?? "", {
    allowPartial: true,
    redirect: { location: search.headers.location ?? null, requestUrl: search.url },
  });
  if (reading.outcome === "failed") {
    return failure(reading.reason, reading.detail);
  }
  const { total, itineraries } = reading;
  const notes = [COUNT_NOTE, SOURCE_NOTE, DATES_NOTE];
  if (total > itineraries.length) {
    notes.push(
      `The page loads ${String(PAGE_BATCH)} at a time and the probe pressed nothing, so the results and per-ship counts are of the first ${String(itineraries.length)} of the ${String(total)} itineraries counted.`,
    );
  }
  return {
    outcome: "read",
    reason: null,
    detail: reading.detail,
    count: { value: total, unit: "itineraries" },
    perShip: norwegianPerShip(itineraries),
    results: itineraries.map((itinerary) => ({
      ship: itinerary.ship,
      departureDate: null,
      itineraryCode: itinerary.code,
      title: itinerary.title,
    })),
    market: {
      country: search.headers["x-nclh-country"] ?? null,
      currency: itineraries[0]?.currencyCode ?? null,
    },
    notes,
  };
}

/** Judges one page load of Norwegian's search. Pure: it never loads or fetches. */
export function readNorwegianPage(load: PageLoad, fetchedAt: Date): ProbeReport {
  // Rules 1 to 3, which both lines share.
  const early = loadFailure(load, "Norwegian");
  if (early !== null) {
    return report(load, fetchedAt, null, failure(early.reason, early.detail));
  }

  // Rules 4 to 6: the first filtered search call, judged by the plain probe's rules.
  const search = load.captured.find(isFilteredSearch);
  if (search !== undefined) {
    return report(load, fetchedAt, search, judgeSearch(search));
  }

  // Rule 7: no filtered search call to judge.
  const title = load.title === null ? "" : `, titled "${quote(load.title)}"`;
  if (looksLikeChallenge(load)) {
    return report(
      load,
      fetchedAt,
      null,
      failure(
        "challenge",
        `Norwegian's page looks like a bot challenge${title}, and made no search API call with the search's own filters.`,
      ),
    );
  }
  if (/featured itineraries|\b0 matches\b/iu.test(load.text)) {
    return report(
      load,
      fetchedAt,
      null,
      failure(
        "empty_unconfirmed",
        `The page showed no results ("0 matches" or "Featured Itineraries"), but the browser saw no search API call with the search's own filters to confirm the site said so (D9).${waitClause(load)}`,
      ),
    );
  }
  const unfiltered = load.captured.length;
  return report(
    load,
    fetchedAt,
    null,
    failure(
      "unexpected_shape",
      `The page made no search API call with the search's own filters${unfiltered > 0 ? ` (it made ${String(unfiltered)} search API ${unfiltered === 1 ? "call" : "calls"} with other filters)` : ""}; the document was HTTP ${String(load.document.status)}${title}.${waitClause(load)}`,
    ),
  );
}

/** Runs the probe once: one page load through Browser Rendering, with no retries and no fetch. */
export async function probeNorwegianBrowser(deps: ProbeDeps): Promise<ProbeReport> {
  const fetchedAt = deps.now();
  const load = await deps.loadPage(NORWEGIAN_PAGE_PLAN);
  return readNorwegianPage(load, fetchedAt);
}
