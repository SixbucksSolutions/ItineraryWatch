/**
 * Celebrity's Browser Rendering probe (E0.1-T03-S01, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * It loads Terry's Celebrity search page once through Browser Rendering and reads the results from
 * the page's own `cruiseSearch` request to Celebrity's GraphQL API, which the browser makes as the
 * page loads (D24 names the API). In the research a headless browser was served a 200 "Under
 * Maintenance" page instead (docs/research/celebrity-search.md), so that page is named for what it
 * is.
 *
 * - A run MUST call `deps.loadPage` exactly once and `deps.fetch` never.
 * - The page's response MUST be judged by the plain-fetch probe's rules
 *   (`judgeCelebrityResponse`), so that a read here and a read by plain fetch mean the same (D9). A
 *   200 alone MUST NOT be a read.
 * - `readCelebrityPage` MUST be pure: it never loads or fetches.
 * - A report MUST NOT carry a response's body, a cookie or a header, beyond the HTTP facts and the
 *   values the reader extracts.
 */

import type { CapturedResponse, PageLoad, PagePlan } from "./browser";
import {
  BROWSER_NOTE,
  browserFacts,
  loadFailure,
  looksLikeChallenge,
  quote,
  waitClause,
  webdriverWords,
} from "./browser-report";
import type { CelebrityJudgement } from "./celebrity";
import { CELEBRITY_SEARCH_URL, celebrityFilterString, judgeCelebrityResponse } from "./celebrity";
import type { FailureReason, HttpFacts, ProbeDeps, ProbeReport } from "./report";

/** The fields of `cruiseSearch` the plain reader needs, named in a detail when the page's query lacks one. */
const NEEDED_FIELDS = [
  "results",
  "cruises",
  "masterSailing",
  "itinerary",
  "code",
  "sailingNights",
  "ship",
  "sailings",
  "startDate",
  "total",
] as const;

/** The note a read carries on where its results came from. */
const SOURCE_NOTE =
  "The results are the page's own cruiseSearch response to Celebrity's GraphQL API, which the browser fetched as the page loaded; the probe sent no request of its own.";

function isCelebrityGraph(url: string): boolean {
  try {
    const { hostname, pathname } = new URL(url);
    const celebrity =
      hostname === "celebritycruises.com" || hostname.endsWith(".celebritycruises.com");
    return celebrity && pathname.endsWith("/graph");
  } catch {
    return false;
  }
}

/** How to load Celebrity's page: the search URL, watching its POSTs of `cruiseSearch` to `/graph`. */
export const CELEBRITY_PAGE_PLAN: PagePlan = {
  url: CELEBRITY_SEARCH_URL,
  watch: (url, method, requestBody) =>
    method.toUpperCase() === "POST" &&
    isCelebrityGraph(url) &&
    requestBody?.includes("cruiseSearch") === true,
};

/** True for the page's `cruiseSearch` POST of this search's own filters. */
function isSearchResponse(captured: CapturedResponse, filters: string): boolean {
  return (
    CELEBRITY_PAGE_PLAN.watch(captured.url, captured.method, captured.requestBody) &&
    captured.requestBody?.includes(filters) === true
  );
}

/** The fields the page's query leaves out, or an empty list when its query text is not readable. */
function missingFields(requestBody: string): string[] {
  let query: unknown;
  try {
    const parsed: unknown = JSON.parse(requestBody);
    query =
      typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
        ? (Reflect.get(parsed, "query") as unknown)
        : undefined;
  } catch {
    return [];
  }
  if (typeof query !== "string") {
    // A persisted query carries no text to check; its response is judged as it stands.
    return [];
  }
  return NEEDED_FIELDS.filter((field) => !new RegExp(`\\b${field}\\b`, "u").test(query));
}

function failure(reason: FailureReason, detail: string): CelebrityJudgement {
  return {
    outcome: "failed",
    reason,
    detail,
    count: null,
    perShip: null,
    results: null,
    notes: [],
  };
}

function report(
  load: PageLoad,
  fetchedAt: Date,
  source: { readonly url: string; readonly http: HttpFacts } | null,
  judgement: CelebrityJudgement,
): ProbeReport {
  return {
    line: "celebrity",
    method: "browser_rendering",
    searchUrl: CELEBRITY_SEARCH_URL,
    requestUrl: source?.url ?? CELEBRITY_SEARCH_URL,
    fetchedAt: fetchedAt.toISOString(),
    ...judgement,
    http: source?.http ?? load.document,
    market: null,
    subrequests: [],
    notes: [...judgement.notes, BROWSER_NOTE],
    browser: browserFacts(load),
  };
}

/** Judges one page load of Celebrity's search. Pure: it never loads or fetches. */
export function readCelebrityPage(load: PageLoad, fetchedAt: Date): ProbeReport {
  // Rules 1 to 3, which both lines share.
  const early = loadFailure(load, "Celebrity");
  if (early !== null) {
    return report(load, fetchedAt, null, failure(early.reason, early.detail));
  }

  // Rule 4: the maintenance page, whatever its status.
  if (load.title !== null && /under maintenance/iu.test(load.title)) {
    return report(
      load,
      fetchedAt,
      null,
      failure(
        "maintenance_page",
        `Celebrity served the browser its "Under Maintenance" page (HTTP ${String(load.document.status)}, titled "${quote(load.title)}"), the page Akamai served the headless browser in the research (docs/research/celebrity-search.md), instead of the search; navigator.webdriver was ${webdriverWords(load)}.`,
      ),
    );
  }

  // Rule 5: the page's own cruiseSearch for this search, judged by the plain probe's rules.
  const filters = celebrityFilterString(CELEBRITY_SEARCH_URL);
  const search = load.captured.find((captured) => isSearchResponse(captured, filters));
  if (search !== undefined) {
    // A redirect's body can never be read, so a capture with no body that did not answer 200 is
    // judged by its status alone, as the plain probe judges it.
    if (search.body === null && search.http.status === 200) {
      return report(
        load,
        fetchedAt,
        search,
        failure(
          "browser_error",
          `The browser saw the page's cruiseSearch response (HTTP ${String(search.http.status)}) but could not read its body.`,
        ),
      );
    }
    const judgement = judgeCelebrityResponse(search.http, search.body ?? "", [SOURCE_NOTE], {
      location: search.headers.location ?? null,
      requestUrl: search.url,
    });
    // A response the plain rules fail as unexpected_shape names, after their own detail, any field
    // the page's own query text does not ask for, since that is the likeliest cause. The check is
    // only a word match on the query's text, so it MUST NOT turn a read, or any other failure, into
    // unexpected_shape: the plain rules have already checked every field in the response itself.
    const missing =
      judgement.reason === "unexpected_shape" ? missingFields(search.requestBody ?? "") : [];
    if (missing.length > 0) {
      return report(load, fetchedAt, search, {
        ...judgement,
        detail: `${judgement.detail} The page's own cruiseSearch query does not ask for ${missing.join(", ")}, which the reader needs.`,
      });
    }
    return report(load, fetchedAt, search, judgement);
  }

  // Rule 6: no response to judge.
  if (looksLikeChallenge(load)) {
    return report(
      load,
      fetchedAt,
      null,
      failure(
        "challenge",
        `Celebrity's page looks like a bot challenge${load.title === null ? "" : `, titled "${quote(load.title)}"`}, and made no cruiseSearch request for the search; navigator.webdriver was ${webdriverWords(load)}.`,
      ),
    );
  }
  const others = load.captured.length;
  return report(
    load,
    fetchedAt,
    null,
    failure(
      "unexpected_shape",
      `The page made no cruiseSearch request with the search's own filters${others > 0 ? ` (it made ${String(others)} cruiseSearch ${others === 1 ? "request" : "requests"} with other filters)` : ""}; the document was HTTP ${String(load.document.status)}${load.title === null ? "" : `, titled "${quote(load.title)}"`}.${waitClause(load)}`,
    ),
  );
}

/** Runs the probe once: one page load through Browser Rendering, with no retries and no fetch. */
export async function probeCelebrityBrowser(deps: ProbeDeps): Promise<ProbeReport> {
  const fetchedAt = deps.now();
  const load = await deps.loadPage(CELEBRITY_PAGE_PLAN);
  return readCelebrityPage(load, fetchedAt);
}
