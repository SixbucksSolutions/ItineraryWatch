/**
 * Celebrity's plain-fetch probe (E0.1-T02-S02).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * It reads Celebrity's search through the line's public GraphQL API, `cruiseSearch` at
 * `/cruises/graph`, whose endpoint, method, `Brand` header and parameters are facts Terry supplied
 * under D24. The code is this repository's own, written from those facts and from Celebrity's
 * responses as recorded on 2026-11-29.
 *
 * - A run MUST make exactly one request: one POST of the search, with no loops and no retries. It
 *   MUST NOT follow a redirect, since following one is another request; a redirect is reported by
 *   its status and by the scheme, host and path its `Location` header names, never its query
 *   string.
 * - The request MUST carry `Brand: C`, or the shared endpoint answers with Royal Caribbean's
 *   results, and a browser-like `User-Agent`, or Akamai refuses it with a 403 (D24).
 * - A response MUST be reported as a read only when it is positively recognised as Celebrity's
 *   results for this search (D9). A 200 alone MUST NOT be a read.
 * - The request MUST pass `cache: "no-store"` and send `Cache-Control: no-cache`, because Terry's
 *   hypothesis, unproven, is that Cloudflare's cache served Norwegian's plain probe a stored 301.
 * - The probe MUST NOT log the response's body, its headers or any cookie, and MUST NOT report
 *   them beyond the status, `server`, `content-type`, `cf-cache-status` and `age`, and a shortened
 *   GraphQL error message.
 */

import type {
  FailureReason,
  HttpFacts,
  ProbeDeps,
  ProbeReport,
  Redirect,
  ResultCount,
  ResultSummary,
  ShipCount,
} from "./report";
import { httpFacts, NO_RESPONSE, redirectSentence } from "./report";

/** Terry's example Celebrity search (README.md, D2). */
export const CELEBRITY_SEARCH_URL =
  "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/** Celebrity's GraphQL endpoint, which the probe fetches for the search (D24). */
export const CELEBRITY_GRAPH_URL = "https://www.celebritycruises.com/cruises/graph";

/** The headers the probe sends: a desktop Chrome 142 `User-Agent`, JSON, and Celebrity's brand. */
export const CELEBRITY_REQUEST_HEADERS: Readonly<Record<string, string>> = {
  "User-Agent":
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
  Accept: "application/json",
  "Content-Type": "application/json",
  Brand: "C",
  "Cache-Control": "no-cache",
};

/**
 * The query the probe sends. It MUST NOT ask for more fields than the report needs. It is the query
 * recorded against Celebrity's API on 2026-11-29 with three unused fields (`id`, `sailDate`,
 * `endDate`) taken out.
 */
const SEARCH_QUERY =
  "query ProbeSearch($filters: String, $pagination: CruiseSearchPagination) { cruiseSearch(filters: $filters, pagination: $pagination) { results { cruises { masterSailing { itinerary { name code sailingNights ship { code } } } sailings { startDate } } total } } }";

/** How many cruises the probe asks for in its one request. */
const PAGE_SIZE = 24;

/** How many sailings a read report lists. */
const MAX_RESULTS = 10;

/** How long a quoted message, such as a GraphQL error's, MAY be in a `detail`. */
const MAX_QUOTED = 200;

/**
 * How long the one request MAY take, headers and body, before the probe gives up and reports
 * `unreachable`. The recorded page request took under a second, so 15 seconds is generous, and it
 * keeps a stalled request from holding the route open until the client gives up with no report.
 */
const FETCH_TIMEOUT_MS = 15_000;

/**
 * Celebrity's ship codes and names. They come from the `cruises/filterOptions` entry of the search
 * page's own SWR fallback, as served to the dev lead's plain request at 10:54am EST on 2026-11-29:
 * every ship option whose label starts "Celebrity", ocean and river. A code missing from this table
 * makes a response look like another brand's, so a new ship MUST be added here from Celebrity's own
 * responses.
 */
const CELEBRITY_SHIPS: ReadonlyMap<string, string> = new Map([
  ["AT", "Celebrity Ascent"],
  ["AX", "Celebrity Apex"],
  ["BY", "Celebrity Beyond"],
  ["CS", "Celebrity Constellation"],
  ["EC", "Celebrity Eclipse"],
  ["EG", "Celebrity Edge"],
  ["EQ", "Celebrity Equinox"],
  ["FL", "Celebrity Flora"],
  ["IN", "Celebrity Infinity"],
  ["ML", "Celebrity Millennium"],
  ["RF", "Celebrity Reflection"],
  ["SI", "Celebrity Silhouette"],
  ["SL", "Celebrity Solstice"],
  ["SM", "Celebrity Summit"],
  ["XC", "Celebrity Xcel"],
  ["XT", "Celebrity Xcite"],
  ["RB", "Celebrity Boundless"],
  ["RC", "Celebrity Compass"],
  ["RR", "Celebrity Roamer"],
  ["RS", "Celebrity Seeker"],
  ["RW", "Celebrity Wanderer"],
]);

/** The note every read carries on what its count counts. */
const COUNT_NOTE =
  "The count counts itineraries: each cruise in Celebrity's results is one itinerary with its sailings (D5).";

/** The note every read carries on where the API's facts came from. */
const API_NOTE =
  "The probe reads Celebrity's cruiseSearch GraphQL API, whose endpoint, Brand header and parameters Terry supplied under D24.";

/** The note every read carries on the parts of the search URL the request leaves out. */
const MARKET_NOTE =
  "The request sends only the search's filter string, not its sort, country or currency, so the results are not known to be for the USA market the search URL names.";

/** The decoded `search=` value of a Celebrity search URL, which `cruiseSearch` takes as `filters`. */
export function celebrityFilterString(searchUrl: string): string {
  const filters = new URL(searchUrl).searchParams.get("search");
  if (filters === null || filters === "") {
    // An unfiltered search MUST NOT be sent in place of the user's.
    throw new Error("The Celebrity search URL has no search= value.");
  }
  return filters;
}

/** The GraphQL request body for one page of a search's results. */
export function celebritySearchBody(filters: string): {
  query: string;
  variables: { filters: string; pagination: { count: number; skip: number } };
} {
  return {
    query: SEARCH_QUERY,
    variables: { filters, pagination: { count: PAGE_SIZE, skip: 0 } },
  };
}

// The judgement and the report.

/**
 * What one response to the search was judged to be, before the probe adds how it loaded the search.
 * The plain-fetch probe and the Browser Rendering probe judge by the same rules, so a read by either
 * means the same.
 */
export interface CelebrityJudgement {
  readonly outcome: "read" | "failed";
  readonly reason: FailureReason | null;
  readonly detail: string;
  readonly count: ResultCount | null;
  readonly perShip: readonly ShipCount[] | null;
  readonly results: readonly ResultSummary[] | null;
  readonly notes: readonly string[];
}

interface FailureParts {
  readonly detail: string;
  readonly count?: ResultCount;
  readonly notes?: readonly string[];
}

function failure(reason: FailureReason, parts: FailureParts): CelebrityJudgement {
  return {
    outcome: "failed",
    reason,
    detail: parts.detail,
    count: parts.count ?? null,
    perShip: null,
    results: null,
    notes: parts.notes ?? [],
  };
}

/** The plain-fetch report for a judgement of the probe's own request. */
function plainReport(fetchedAt: Date, http: HttpFacts, judgement: CelebrityJudgement): ProbeReport {
  return {
    line: "celebrity",
    method: "plain_fetch",
    searchUrl: CELEBRITY_SEARCH_URL,
    requestUrl: CELEBRITY_GRAPH_URL,
    fetchedAt: fetchedAt.toISOString(),
    ...judgement,
    http,
    market: null,
    subrequests: [],
    browser: null,
  };
}

/** Shortens a message to quote in a `detail`, on one line. */
function quote(message: string): string {
  const oneLine = message.replaceAll(/\s+/gu, " ").trim();
  return oneLine.length > MAX_QUOTED ? `${oneLine.slice(0, MAX_QUOTED)}…` : oneLine;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The page's `<title>`, or null when it has none. */
function htmlTitle(body: string): string | null {
  const match = /<title[^>]*>([^<]*)<\/title>/iu.exec(body);
  return match?.[1]?.trim() ?? null;
}

// The response's shape.

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isCount(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

/** One sailing of a cruise, as the report uses it. */
interface Sailing {
  readonly startDate: string;
}

/** One cruise, as the report uses it: an itinerary on a ship, with its sailings (D5). */
interface Cruise {
  readonly itineraryCode: string;
  readonly itineraryName: string | null;
  readonly shipCode: string;
  readonly nights: number;
  readonly sailings: readonly Sailing[];
}

interface SearchResults {
  readonly cruises: readonly Cruise[];
  readonly total: number;
}

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/u;

/** Reads one cruise, or answers a sentence saying why it cannot. */
function readCruise(value: unknown, index: number): Cruise | string {
  const where = `Cruise ${String(index + 1)} of Celebrity's results`;
  const itinerary =
    isRecord(value) && isRecord(value.masterSailing) ? value.masterSailing.itinerary : undefined;
  if (!isRecord(value) || !isRecord(itinerary)) {
    return `${where} has no masterSailing.itinerary.`;
  }
  const { code, name, sailingNights, ship } = itinerary;
  if (typeof code !== "string" || code === "") {
    return `${where} has no itinerary code.`;
  }
  if (!isRecord(ship) || typeof ship.code !== "string" || ship.code === "") {
    return `${where}, ${code}, has no ship code.`;
  }
  if (!isCount(sailingNights)) {
    return `${where}, ${code}, has no whole number of sailingNights.`;
  }
  if (!Array.isArray(value.sailings)) {
    return `${where}, ${code}, has no sailings list.`;
  }
  if (value.sailings.length === 0) {
    // An itinerary has one or more sailings (D5), and a cruise with none would pass the date filter.
    return `${where}, ${code}, has an empty sailings list.`;
  }
  const sailings: Sailing[] = [];
  for (const sailing of value.sailings as unknown[]) {
    if (!isRecord(sailing) || typeof sailing.startDate !== "string") {
      return `${where}, ${code}, has a sailing with no startDate.`;
    }
    if (!ISO_DATE.test(sailing.startDate)) {
      return `${where}, ${code}, has a sailing whose startDate is not a YYYY-MM-DD date.`;
    }
    sailings.push({ startDate: sailing.startDate });
  }
  return {
    itineraryCode: code,
    itineraryName: typeof name === "string" && name !== "" ? name : null,
    shipCode: ship.code,
    nights: sailingNights,
    sailings,
  };
}

/** Reads the GraphQL answer's results, or answers a sentence saying why it cannot. */
function readResults(body: unknown): SearchResults | string {
  if (!isRecord(body)) {
    return "Celebrity's API answered with JSON that is not an object.";
  }
  const { errors } = body;
  // An errors entry is a failure whatever its shape, unless it is null or an empty list.
  if (errors !== undefined && errors !== null && !(Array.isArray(errors) && errors.length === 0)) {
    const first: unknown = Array.isArray(errors) ? errors[0] : errors;
    const message = isRecord(first) && typeof first.message === "string" ? first.message : null;
    return message === null
      ? "Celebrity's API answered with a GraphQL error that has no message."
      : `Celebrity's API answered with a GraphQL error: "${quote(message)}".`;
  }
  const search = isRecord(body.data) ? body.data.cruiseSearch : undefined;
  const results = isRecord(search) ? search.results : undefined;
  if (!isRecord(results) || !Array.isArray(results.cruises)) {
    return "Celebrity's API answered without a data.cruiseSearch.results.cruises list.";
  }
  if (!isCount(results.total)) {
    return "Celebrity's API answered without a whole-number data.cruiseSearch.results.total.";
  }
  const cruises: Cruise[] = [];
  for (const [index, value] of (results.cruises as unknown[]).entries()) {
    const cruise = readCruise(value, index);
    if (typeof cruise === "string") {
      return cruise;
    }
    cruises.push(cruise);
  }
  return { cruises, total: results.total };
}

// The search's filters.

/** Answers how a cruise breaks one of the search's filters, or null when it keeps to it. */
type FilterCheck = (cruise: Cruise) => string | null;

/** The nights a `nights:` filter allows, such as `9~11,gte12`, or null when it cannot be parsed. */
function parseNights(value: string): ((nights: number) => boolean) | null {
  const terms: ((nights: number) => boolean)[] = [];
  for (const term of value.split(",")) {
    const range = /^(\d+)~(\d+)$/u.exec(term);
    const bound = /^(gte|lte)(\d+)$/u.exec(term);
    if (range !== null) {
      const low = Number(range[1]);
      const high = Number(range[2]);
      terms.push((nights) => nights >= low && nights <= high);
    } else if (bound !== null) {
      const limit = Number(bound[2]);
      terms.push(bound[1] === "gte" ? (nights) => nights >= limit : (nights) => nights <= limit);
    } else if (/^\d+$/u.test(term)) {
      const exact = Number(term);
      terms.push((nights) => nights === exact);
    } else {
      return null;
    }
  }
  return (nights) => terms.some((allows) => allows(nights));
}

/**
 * The dates a `startDate:` filter allows, such as `2028-01-01~2028-01-31`, or null when it cannot
 * be parsed. ISO dates compare correctly as strings.
 */
function parseStartDate(value: string): ((date: string) => boolean) | null {
  const ranges: (readonly [string, string])[] = [];
  for (const term of value.split(",")) {
    const match = /^(\d{4}-\d{2}-\d{2})~(\d{4}-\d{2}-\d{2})$/u.exec(term);
    if (match?.[1] === undefined || match[2] === undefined) {
      return null;
    }
    ranges.push([match[1], match[2]]);
  }
  return (date) => ranges.some(([from, to]) => date >= from && date <= to);
}

function nightsCheck(value: string, allows: (nights: number) => boolean): FilterCheck {
  return (cruise) =>
    allows(cruise.nights)
      ? null
      : `${cruise.itineraryCode} is ${String(cruise.nights)} nights, which the search's nights filter "${value}" does not allow`;
}

function startDateCheck(value: string, allows: (date: string) => boolean): FilterCheck {
  return (cruise) => {
    const outside = cruise.sailings.find((sailing) => !allows(sailing.startDate));
    return outside === undefined
      ? null
      : `${cruise.itineraryCode} has a sailing on ${outside.startDate}, outside the search's startDate filter "${value}"`;
  };
}

/**
 * The checks the search's filter string allows, and notes on the filters left unchecked. A filter
 * that cannot be parsed MUST be skipped and named in the notes, never guessed at.
 */
function filterChecks(filters: string): { checks: FilterCheck[]; notes: string[] } {
  const checks: FilterCheck[] = [];
  const notes: string[] = [];
  const unchecked: string[] = [];

  for (const part of filters.split("|")) {
    const colon = part.indexOf(":");
    const name = colon < 0 ? part : part.slice(0, colon);
    const value = colon < 0 ? "" : part.slice(colon + 1);

    if (name === "nights") {
      const allows = parseNights(value);
      if (allows === null) {
        notes.push(
          `The search's nights filter, "${quote(value)}", could not be parsed, so the results' nights were not checked against it.`,
        );
      } else {
        checks.push(nightsCheck(value, allows));
      }
    } else if (name === "startDate") {
      const allows = parseStartDate(value);
      if (allows === null) {
        notes.push(
          `The search's startDate filter, "${quote(value)}", could not be parsed, so the results' dates were not checked against it.`,
        );
      } else {
        checks.push(startDateCheck(value, allows));
      }
    } else if (name !== "") {
      unchecked.push(name);
    }
  }

  if (unchecked.length > 0) {
    notes.push(
      `The results carry nothing to check the search's ${unchecked.join(", ")} filter${unchecked.length === 1 ? "" : "s"} against, so the probe does not check ${unchecked.length === 1 ? "it" : "them"}.`,
    );
  }
  return { checks, notes };
}

// The read.

function shipName(code: string): string {
  return CELEBRITY_SHIPS.get(code) ?? code;
}

function perShip(cruises: readonly Cruise[]): ShipCount[] {
  const counts = new Map<string, number>();
  for (const cruise of cruises) {
    counts.set(cruise.shipCode, (counts.get(cruise.shipCode) ?? 0) + 1);
  }
  return [...counts].map(([shipCode, count]) => ({ ship: shipName(shipCode), shipCode, count }));
}

function firstResults(cruises: readonly Cruise[]): ResultSummary[] {
  const results: ResultSummary[] = [];
  for (const cruise of cruises) {
    for (const sailing of cruise.sailings) {
      if (results.length >= MAX_RESULTS) {
        return results;
      }
      results.push({
        ship: shipName(cruise.shipCode),
        departureDate: sailing.startDate,
        itineraryCode: cruise.itineraryCode,
        title: cruise.itineraryName,
      });
    }
  }
  return results;
}

/**
 * Judges one response to the search from its HTTP facts and its body, by the rules the plain-fetch
 * probe was written to (D9). Pure: it never fetches. `sourceNotes` say where the response came from,
 * and a read carries them after its count note.
 */
export function judgeCelebrityResponse(
  http: HttpFacts,
  text: string,
  sourceNotes: readonly string[],
  redirect?: Redirect,
): CelebrityJudgement {
  const { status } = http;
  if (status === null) {
    return failure("unreachable", { detail: "Celebrity's response carried no HTTP status." });
  }
  const server = http.server === null ? "with no server header" : `from server ${http.server}`;

  // Rules 1 and 2: the status.
  if (status === 401 || status === 403 || status === 429) {
    const title = htmlTitle(text);
    const akamai = [
      title !== null && /access denied/iu.test(title) ? `Akamai's "Access Denied" page` : null,
      /^AkamaiGHost$/iu.test(http.server ?? "") ? "server AkamaiGHost" : null,
    ].filter((part) => part !== null);
    return failure("refused", {
      detail:
        akamai.length > 0
          ? `Celebrity refused the request with HTTP ${String(status)}, ${akamai.join(" and ")}.`
          : `Celebrity refused the request with HTTP ${String(status)}, ${server}.`,
    });
  }
  if (status !== 200) {
    return failure("http_status", {
      detail: `Celebrity answered with HTTP ${String(status)}, ${server}, instead of 200.${redirectSentence(status, redirect)}`,
    });
  }

  // Rules 3 and 4: a body that is not JSON, which MAY be the maintenance page.
  let body: unknown;
  try {
    body = JSON.parse(text);
  } catch {
    const title = htmlTitle(text);
    if (title !== null && /under maintenance/iu.test(title)) {
      return failure("maintenance_page", {
        detail: `Celebrity answered with a 200 "Under Maintenance" page ${server}, not with results.`,
      });
    }
    return failure("not_json", {
      detail: `Celebrity answered with a 200 whose ${String(text.length)}-character body, of type ${http.contentType ?? "none"}, is not JSON.`,
    });
  }

  // Rule 5: the shape.
  const results = readResults(body);
  if (typeof results === "string") {
    return failure("unexpected_shape", { detail: results });
  }
  const { cruises, total } = results;

  // Rule 6: Celebrity's ships only.
  const foreign = [
    ...new Set(cruises.map((c) => c.shipCode).filter((code) => !CELEBRITY_SHIPS.has(code))),
  ];
  if (foreign.length > 0) {
    const one = foreign.length === 1;
    return failure("unexpected_shape", {
      detail: `The results look like another brand's, since ship code${one ? "" : "s"} ${foreign.join(", ")} ${one ? "is" : "are"} not one of Celebrity's.`,
    });
  }

  // Rule 7: the search's own filters.
  const { checks, notes } = filterChecks(celebrityFilterString(CELEBRITY_SEARCH_URL));
  for (const cruise of cruises) {
    for (const check of checks) {
      const violation = check(cruise);
      if (violation !== null) {
        return failure("filters_not_echoed", {
          detail: `The results are not this search's: ${violation}.`,
          notes,
        });
      }
    }
  }

  // Rules 8 and 9: the total.
  if (total > cruises.length) {
    return failure("incomplete", {
      detail: `Celebrity's results say there are ${String(total)} cruises but list ${String(cruises.length)}, so the read is partial.`,
      count: { value: total, unit: "itineraries" },
      notes,
    });
  }
  if (total < cruises.length) {
    return failure("unexpected_shape", {
      detail: `Celebrity's results list ${String(cruises.length)} cruises but give a total of ${String(total)}.`,
      notes,
    });
  }
  if (total === 0) {
    return failure("empty_unconfirmed", {
      detail:
        "Celebrity's results are empty, and nothing yet shows that Celebrity itself said the search has none (D9).",
      count: { value: 0, unit: "itineraries" },
      notes,
    });
  }

  // Rule 10: a read.
  const sailings = cruises.reduce((sum, cruise) => sum + cruise.sailings.length, 0);
  return {
    outcome: "read",
    reason: null,
    detail: `Celebrity's API listed ${String(total)} itineraries with ${String(sailings)} sailings for the search.`,
    count: { value: total, unit: "itineraries" },
    perShip: perShip(cruises),
    results: firstResults(cruises),
    notes: [COUNT_NOTE, ...sourceNotes, ...notes],
  };
}

/** Classifies one response to the probe's own request. Never fetches. */
export async function readCelebrityResponse(
  response: Response,
  fetchedAt: Date,
): Promise<ProbeReport> {
  const http = httpFacts(response);
  let text: string;
  try {
    text = await response.text();
  } catch (error) {
    return plainReport(
      fetchedAt,
      http,
      failure("unreachable", {
        detail: `Celebrity answered with HTTP ${String(response.status)}, but its body could not be read: ${quote(errorMessage(error))}.`,
      }),
    );
  }
  return plainReport(
    fetchedAt,
    http,
    judgeCelebrityResponse(http, text, [API_NOTE, MARKET_NOTE], {
      location: response.headers.get("location"),
      requestUrl: CELEBRITY_GRAPH_URL,
    }),
  );
}

/** Runs the probe once: one POST of the search to Celebrity's GraphQL API, with no retries. */
export async function probeCelebrity(deps: ProbeDeps): Promise<ProbeReport> {
  const fetchedAt = deps.now();
  let response: Response;
  try {
    response = await deps.fetch(CELEBRITY_GRAPH_URL, {
      method: "POST",
      headers: CELEBRITY_REQUEST_HEADERS,
      body: JSON.stringify(celebritySearchBody(celebrityFilterString(CELEBRITY_SEARCH_URL))),
      redirect: "manual",
      cache: "no-store",
      signal: AbortSignal.timeout(FETCH_TIMEOUT_MS),
    });
  } catch (error) {
    return plainReport(
      fetchedAt,
      NO_RESPONSE,
      failure("unreachable", {
        detail: `The request to Celebrity's API failed before any response: ${quote(errorMessage(error))}.`,
      }),
    );
  }
  return readCelebrityResponse(response, fetchedAt);
}
