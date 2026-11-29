/**
 * Norwegian's plain-fetch probe (E0.1-T02-S03, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * Norwegian's `/vacations` page is a shell whose results come from a JSON search API, so the probe
 * fetches that API with the page's own query (docs/research/norwegian-search.md). The search's
 * itineraries carry ships and no departure dates; the dates come from each itinerary's sailings
 * API.
 *
 * From the deployed Worker, Norwegian answered the search request with a 301 in proof runs 1 and 2
 * (12:46pm and 1:24pm EST on 2026-11-29): run 2 recorded its `Location`, the same path under
 * `/uk/en/`. Asking for the US market by path did not help: in proof run 3 (1:33pm EST, GitHub run
 * 46295943070) the `/us/en/api/...` request was redirected to `/uk/en/us/en/api/...`, the whole
 * requested path under `/uk/en/`. So the APIs are asked for at their un-prefixed paths again.
 *
 * Every request carries the header `Cookie: ak_country=USA`, and no other cookie. Observed: a plain
 * request from this project's AWS host (us-east-2) at 1:34pm EST got 200 with `x-nclh-country: us`,
 * and Norwegian's Akamai edge set `ak_country=USA` and `Ncl_region=OH` on it. Inferred: the cookie
 * is the edge's geolocation, so sending it asks for the US market, which the search is for.
 * `Ncl_region` is not sent, since it is a state-level location. Not proven: the edge sets the
 * cookie itself, so it may well ignore the one it is sent. Proof run 4 (1:41pm EST) tested it, and
 * Norwegian still answered 301 to `/uk/en/`.
 *
 * The search asks for `limit=12` and `offset=0`, as the page's own call does and as the facts Terry
 * gave under D24 say. It is one variable at a time against the 301, with the page's own call as the
 * model: until now the probe asked for 24. The search has 13 itineraries, so a read of 12 is
 * `incomplete`; that is expected, since proof run 5 tests whether the 301 goes away.
 *
 * Every request passes `cache: "no-store"` and sends `Cache-Control: no-cache`, because Terry's
 * hypothesis, unproven, is that Cloudflare's cache served a stored 301 (a 301 is cacheable, and
 * every Worker-side response showed `server: cloudflare`). Each report's HTTP facts carry the
 * response's `cf-cache-status` and `age`, which show whether a cache answered.
 *
 * - The probe MUST fetch the search API once, with no loops or retries. A request MUST NOT follow
 *   a redirect, since following one is another request; a redirect is reported by its status and by
 *   the scheme, host and path its `Location` header names, never its query string.
 * - After a read with at least one itinerary, it MAY fetch the sailings of the first 3 itineraries
 *   in response order, one at a time, with no retries, and MUST NOT fetch more (D23).
 * - A response MUST be reported as a read only when it is positively recognised as the search's
 *   results: a 200 JSON body with the expected shape that echoes the search's own filters and
 *   holds all of its itineraries (D9).
 * - A report MUST NOT carry a response's body, headers or cookies, beyond the HTTP facts and the
 *   values read from the body.
 */

import type {
  FailureReason,
  HttpFacts,
  Market,
  ProbeDeps,
  ProbeReport,
  Redirect,
  ResultSummary,
  ShipCount,
  Subrequest,
} from "./report";
import { httpFacts, NO_RESPONSE, redirectSentence } from "./report";

/** The Norwegian search for the same trip as Terry's Celebrity example (docs/research/norwegian-search.md). */
export const NORWEGIAN_SEARCH_URL =
  "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/**
 * The headers every request to Norwegian carries: a desktop Chrome 142, the app's own `Accept`, and
 * the one cookie that asks for the US market. A request MUST NOT carry any other cookie.
 */
export const NORWEGIAN_REQUEST_HEADERS: Readonly<Record<string, string>> = Object.freeze({
  "User-Agent":
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
  Accept: "application/json, text/plain, */*",
  Cookie: "ak_country=USA",
  "Cache-Control": "no-cache",
});

const SEARCH_API = "https://www.ncl.com/api/v2/vacations/search";
const SAILINGS_API = "https://www.ncl.com/api/vacations/sailings/";

/** The query parameters the probe sets on the search API itself, whatever the search URL says. */
const API_PARAMS: readonly (readonly [string, string])[] = [
  ["filterConfig", "search-filters-configuration"],
  ["limit", "12"],
  ["offset", "0"],
];

/** The search URL's filters whose selection the response MUST echo. */
const ECHOED_FILTERS = ["destinations", "dates", "durations", "sort"] as const;

/** How many itineraries' sailings a run MAY fetch (D23). */
const SAILINGS_LIMIT = 3;

/** How long one request MAY take before it counts as unreachable. */
const REQUEST_TIMEOUT_MS = 15_000;

const DATE_PREFIX = /^(\d{4}-\d{2}-\d{2})/u;

/** One itinerary as the search API lists it, with only the fields the probe reads. */
export interface NorwegianItinerary {
  readonly code: string;
  readonly title: string | null;
  readonly ship: string;
  readonly shipCode: string | null;
  readonly currencyCode: string | null;
}

/** One sailing, from the distinct `sailId` values of an itinerary's `pricingStateRooms`. */
export interface NorwegianSailing {
  readonly sailId: string;
  readonly departureDate: string;
}

/** What the search response was recognised as. */
export type NorwegianSearchReading =
  | {
      readonly outcome: "read";
      readonly total: number;
      readonly itineraries: readonly NorwegianItinerary[];
      readonly detail: string;
    }
  | { readonly outcome: "failed"; readonly reason: FailureReason; readonly detail: string };

/** What a sailings response was recognised as. */
export type NorwegianSailingsReading =
  | { readonly outcome: "read"; readonly sailings: readonly NorwegianSailing[] }
  | { readonly outcome: "failed"; readonly reason: FailureReason; readonly detail: string };

/** The search URL's query string as written, without its `?`, so commas stay unencoded. */
function rawQuery(searchUrl: string): string {
  const url = new URL(searchUrl);
  if (url.hostname !== "www.ncl.com" || url.pathname !== "/vacations") {
    throw new Error("The Norwegian search URL is not a https://www.ncl.com/vacations URL.");
  }
  return url.search.replace(/^\?/u, "");
}

function decodedKey(pair: string): string {
  const key = pair.split("=", 1)[0] ?? "";
  try {
    return decodeURIComponent(key.replaceAll("+", " "));
  } catch {
    return key;
  }
}

/** Encodes a query value, leaving commas as the site writes them. */
function encodeValue(value: string): string {
  return encodeURIComponent(value).replaceAll(/%2C/giu, ",");
}

/**
 * The search API URL for a /vacations search URL: its query parameters, plus
 * filterConfig=search-filters-configuration, limit=12, offset=0.
 */
export function norwegianSearchApiUrl(searchUrl: string): string {
  const own = new Set(API_PARAMS.map(([key]) => key));
  const kept = rawQuery(searchUrl)
    .split("&")
    .filter((pair) => pair !== "" && !own.has(decodedKey(pair)));
  const added = API_PARAMS.map(([key, value]) => `${key}=${encodeValue(value)}`);
  return `${SEARCH_API}?${[...kept, ...added].join("&")}`;
}

/** The sailings API URL for one itinerary code, with the search's dates parameter when it has one. */
export function norwegianSailingsUrl(itineraryCode: string, dates: string | null): string {
  const base = `${SAILINGS_API}${encodeURIComponent(itineraryCode)}`;
  return dates === null ? base : `${base}?dates=${encodeValue(dates)}`;
}

/** The values a search URL sets for one filter, from its comma-separated parameter. */
function requestedValues(params: URLSearchParams, name: string): readonly string[] | null {
  const value = params.get(name);
  if (value === null) {
    return null;
  }
  return value
    .split(",")
    .map((part) => part.trim())
    .filter((part) => part !== "");
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function nonEmptyString(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

function isJsonContentType(contentType: string | null): boolean {
  return contentType !== null && /\bjson\b/iu.test(contentType);
}

/** The failure for a response that is not a 200, or null when it is one. */
function statusFailure(
  http: HttpFacts,
  what: string,
  redirect: Redirect | undefined,
): { readonly reason: FailureReason; readonly detail: string } | null {
  const server = http.server ?? "an unnamed server";
  if (http.status === 401 || http.status === 403 || http.status === 429) {
    return {
      reason: "refused",
      detail: `The ${what} refused the request with ${String(http.status)} from ${server}.`,
    };
  }
  if (http.status !== 200) {
    return {
      reason: "http_status",
      detail: `The ${what} answered ${String(http.status)} from ${server} instead of 200.${redirectSentence(http.status, redirect)}`,
    };
  }
  return null;
}

/** The body parsed as JSON, or the failure when it does not parse. */
function parseJson(
  http: HttpFacts,
  body: string,
  what: string,
):
  | { readonly ok: true; readonly json: unknown }
  | { readonly ok: false; readonly reason: FailureReason; readonly detail: string } {
  try {
    return { ok: true, json: JSON.parse(body) as unknown };
  } catch {
    const type = http.contentType ?? "no content-type";
    const server = http.server ?? "an unnamed server";
    return {
      ok: false,
      reason: "not_json",
      detail: `The ${what} answered 200 with a body that is not JSON (${type}, from ${server}).`,
    };
  }
}

function readItinerary(value: unknown): NorwegianItinerary | null {
  if (!isRecord(value) || !isRecord(value.ship)) {
    return null;
  }
  const code = nonEmptyString(value.code);
  const ship = nonEmptyString(value.ship.title);
  if (code === null || ship === null) {
    return null;
  }
  return {
    code,
    title: nonEmptyString(value.title),
    ship,
    shipCode: nonEmptyString(value.ship.code),
    currencyCode: nonEmptyString(value.currencyCode),
  };
}

/** The codes a response's filter marks selected, or null when the filter is not there as expected. */
function selectedCodes(filters: Record<string, unknown>, name: string): Set<string> | null {
  const filter = filters[name];
  if (!isRecord(filter) || !Array.isArray(filter.options)) {
    return null;
  }
  const selected = new Set<string>();
  for (const option of filter.options as unknown[]) {
    if (isRecord(option) && option.isSelected === true && typeof option.code === "string") {
      selected.add(option.code);
    }
  }
  return selected;
}

function sameSet(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  return a.size === b.size && [...a].every((item) => b.has(item));
}

/** The first of the search URL's filters that the response does not echo, or null when all are. */
function unechoedFilter(searchUrl: string, filters: Record<string, unknown>): string | null {
  const params = new URLSearchParams(rawQuery(searchUrl));
  for (const name of ECHOED_FILTERS) {
    const requested = requestedValues(params, name);
    if (requested === null) {
      continue;
    }
    const selected = selectedCodes(filters, name);
    if (selected === null || !sameSet(selected, new Set(requested))) {
      return name;
    }
  }
  return null;
}

/** How a search response is read. */
export interface NorwegianSearchOptions {
  /**
   * True when a total above the itineraries held is not `incomplete`, as for the page's own call,
   * which asks 12 at a time. The read then holds the itineraries it was given.
   */
  readonly allowPartial?: boolean;
  /** The response's `Location` header and request URL, so a 3xx failure can say where it pointed. */
  readonly redirect?: Redirect;
}

/**
 * Recognises the search API's response for `searchUrl`, or says exactly why it is not the search's
 * results (D9). A 200 alone MUST NOT be a read.
 */
export function readNorwegianSearch(
  searchUrl: string,
  http: HttpFacts,
  body: string,
  options: NorwegianSearchOptions = {},
): NorwegianSearchReading {
  const status = statusFailure(http, "search API", options.redirect);
  if (status !== null) {
    return { outcome: "failed", ...status };
  }
  const parsed = parseJson(http, body, "search API");
  if (!parsed.ok) {
    return { outcome: "failed", reason: parsed.reason, detail: parsed.detail };
  }
  const json = parsed.json;

  if (
    !isRecord(json) ||
    !Array.isArray(json.itineraries) ||
    typeof json.total !== "number" ||
    !isRecord(json.filters)
  ) {
    return {
      outcome: "failed",
      reason: "unexpected_shape",
      detail:
        "The search API answered 200 with JSON that lacks an itineraries array, a numeric total or a filters object.",
    };
  }
  const total = json.total;
  const items = json.itineraries as unknown[];
  const itineraries: NorwegianItinerary[] = [];
  for (const [index, item] of items.entries()) {
    const itinerary = readItinerary(item);
    if (itinerary === null) {
      return {
        outcome: "failed",
        reason: "unexpected_shape",
        detail: `The search API's itinerary ${String(index + 1)} of ${String(items.length)} lacks a code or a ship title.`,
      };
    }
    itineraries.push(itinerary);
  }
  if (!Number.isInteger(total) || total < 0 || total < itineraries.length) {
    return {
      outcome: "failed",
      reason: "unexpected_shape",
      detail: `The search API's total, ${String(total)}, is not a count of the ${String(itineraries.length)} itineraries it held.`,
    };
  }

  const unechoed = unechoedFilter(searchUrl, json.filters);
  if (unechoed !== null) {
    return {
      outcome: "failed",
      reason: "filters_not_echoed",
      detail: `The search API's ${unechoed} filter did not mark exactly the search's own ${unechoed} as selected, so the results may be another search's.`,
    };
  }

  const ships = new Set(itineraries.map((itinerary) => itinerary.ship)).size;
  const onShips = `on ${String(ships)} ${ships === 1 ? "ship" : "ships"}`;

  if (total > itineraries.length && options.allowPartial === true) {
    return {
      outcome: "read",
      total,
      itineraries,
      detail: `The search API answered 200 with a total of ${String(total)} itineraries, held the first ${String(itineraries.length)} ${onShips}, and echoed the search's own filters.`,
    };
  }

  if (total > itineraries.length) {
    return {
      outcome: "failed",
      reason: "incomplete",
      detail: `The search API said there are ${String(total)} itineraries and held ${itineraries.length === 0 ? "none" : `only ${String(itineraries.length)}`}, so the read is partial.`,
    };
  }

  if (total === 0) {
    return {
      outcome: "read",
      total,
      itineraries,
      detail:
        "The search API answered 200 with a total of 0, no itineraries and the search's own filters selected, so the site itself said the search has no results.",
    };
  }

  return {
    outcome: "read",
    total,
    itineraries,
    detail: `The search API answered 200 with all ${String(total)} itineraries ${onShips}, and echoed the search's own filters.`,
  };
}

/**
 * Recognises one itinerary's sailings response: a 200 JSON body whose `itineraryCode` is the
 * itinerary asked for and whose `pricingStateRooms` is a non-empty array of rows that each have a
 * `sailId` and a `sailStartDate` starting `YYYY-MM-DD`. Its sailings are the distinct `sailId`
 * values, sorted by departure date. An empty list MUST NOT be a read, since the search listed the
 * itinerary for these dates (D9).
 */
export function readNorwegianSailings(
  itineraryCode: string,
  http: HttpFacts,
  body: string,
  redirect?: Redirect,
): NorwegianSailingsReading {
  const status = statusFailure(http, "sailings API", redirect);
  if (status !== null) {
    return { outcome: "failed", ...status };
  }
  const parsed = parseJson(http, body, "sailings API");
  if (!parsed.ok) {
    return { outcome: "failed", reason: parsed.reason, detail: parsed.detail };
  }
  const json = parsed.json;
  if (!isRecord(json) || !Array.isArray(json.pricingStateRooms)) {
    return {
      outcome: "failed",
      reason: "unexpected_shape",
      detail: "The sailings API answered 200 with JSON that lacks a pricingStateRooms array.",
    };
  }
  if (json.itineraryCode !== itineraryCode) {
    return {
      outcome: "failed",
      reason: "filters_not_echoed",
      detail: `The sailings API did not name ${itineraryCode} as its itineraryCode, so its sailings may be another itinerary's.`,
    };
  }
  if (json.pricingStateRooms.length === 0) {
    return {
      outcome: "failed",
      reason: "empty_unconfirmed",
      detail:
        "The sailings API answered 200 with no sailings for an itinerary the search listed, and nothing in it said there are none.",
    };
  }

  const bySailId = new Map<string, string>();
  for (const row of json.pricingStateRooms as unknown[]) {
    const sailId = isRecord(row) ? row.sailId : undefined;
    const id =
      typeof sailId === "string" && sailId !== ""
        ? sailId
        : typeof sailId === "number" && Number.isFinite(sailId)
          ? String(sailId)
          : null;
    const start = isRecord(row) && typeof row.sailStartDate === "string" ? row.sailStartDate : "";
    const date = DATE_PREFIX.exec(start)?.[1] ?? null;
    if (id === null || date === null) {
      return {
        outcome: "failed",
        reason: "unexpected_shape",
        detail: "The sailings API held a row without a sailId or a sailStartDate.",
      };
    }
    if (!bySailId.has(id)) {
      bySailId.set(id, date);
    }
  }

  const sailings = [...bySailId]
    .map(([sailId, departureDate]) => ({ sailId, departureDate }))
    .toSorted((a, b) => a.departureDate.localeCompare(b.departureDate));
  return { outcome: "read", sailings };
}

/** The body as text, or null when it could not be read. */
async function bodyText(response: Response): Promise<string | null> {
  try {
    return await response.text();
  } catch {
    return null;
  }
}

/** One GET to Norwegian with the probe's headers. It MUST NOT be retried. */
function get(deps: ProbeDeps, url: string): Promise<Response> {
  return deps.fetch(url, {
    method: "GET",
    headers: { ...NORWEGIAN_REQUEST_HEADERS },
    redirect: "manual",
    cache: "no-store",
    signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
  });
}

function errorName(error: unknown): string {
  return error instanceof Error ? error.name : "an error";
}

interface SailingsOutcome {
  readonly subrequest: Subrequest;
  readonly results: readonly ResultSummary[];
  readonly note: string | null;
}

/** Fetches and reads one itinerary's sailings, once. */
async function probeSailings(
  deps: ProbeDeps,
  itinerary: NorwegianItinerary,
  dates: string | null,
): Promise<SailingsOutcome> {
  const url = norwegianSailingsUrl(itinerary.code, dates);
  const undated: readonly ResultSummary[] = [
    {
      ship: itinerary.ship,
      departureDate: null,
      itineraryCode: itinerary.code,
      title: itinerary.title,
    },
  ];

  let response: Response;
  try {
    response = await get(deps, url);
  } catch (error) {
    return {
      subrequest: { url, outcome: "failed", http: NO_RESPONSE, reason: "unreachable" },
      results: undated,
      note: `The sailings request for ${itinerary.code} threw ${errorName(error)} before any response, so its entry has no departure date.`,
    };
  }

  const http = httpFacts(response);
  const body = await bodyText(response);
  const reading: NorwegianSailingsReading =
    body === null
      ? {
          outcome: "failed",
          reason: "unreachable",
          detail: "The sailings API's body could not be read.",
        }
      : readNorwegianSailings(itinerary.code, http, body, {
          location: response.headers.get("location"),
          requestUrl: url,
        });

  if (reading.outcome === "failed") {
    return {
      subrequest: { url, outcome: "failed", http, reason: reading.reason },
      results: undated,
      note: `The sailings request for ${itinerary.code} failed (${reading.reason}), so its entry has no departure date. ${reading.detail}`,
    };
  }

  return {
    subrequest: { url, outcome: "read", http, reason: null },
    results: reading.sailings.map((sailing) => ({
      ship: itinerary.ship,
      departureDate: sailing.departureDate,
      itineraryCode: itinerary.code,
      title: itinerary.title,
    })),
    note: null,
  };
}

/** The itineraries' count on each ship, in the order the ships first appear. */
export function norwegianPerShip(itineraries: readonly NorwegianItinerary[]): ShipCount[] {
  const counts = new Map<string, { shipCode: string | null; count: number }>();
  for (const itinerary of itineraries) {
    const entry = counts.get(itinerary.ship);
    if (entry === undefined) {
      counts.set(itinerary.ship, { shipCode: itinerary.shipCode, count: 1 });
    } else {
      entry.count += 1;
    }
  }
  return [...counts].map(([ship, { shipCode, count }]) => ({ ship, shipCode, count }));
}

/**
 * A note when the response names a market other than the US one the search is for: an
 * `x-nclh-country` that is not `us`, or a currency that is not USD. It is a note, not a failure.
 */
export function otherMarketNote(market: Market): string | null {
  const country = market.country;
  const currency = market.currency;
  const otherCountry = country !== null && country.trim().toLowerCase() !== "us";
  const otherCurrency = currency !== null && currency.trim().toUpperCase() !== "USD";
  if (!otherCountry && !otherCurrency) {
    return null;
  }
  const named = [
    otherCountry ? `x-nclh-country ${country}` : null,
    otherCurrency ? `currency ${currency}` : null,
  ]
    .filter((part) => part !== null)
    .join(" and ");
  return `The response names ${named}, not the US market (us, USD) the search is for, so the results may be another market's.`;
}

/** Runs the probe: deps.fetch once for the search API, then at most 3 sailings calls (D23), one at a time, no retries. */
export async function probeNorwegian(deps: ProbeDeps): Promise<ProbeReport> {
  const requestUrl = norwegianSearchApiUrl(NORWEGIAN_SEARCH_URL);
  const dates = new URLSearchParams(rawQuery(NORWEGIAN_SEARCH_URL)).get("dates");
  const fetchedAt = deps.now().toISOString();

  const failed = (http: HttpFacts, reason: FailureReason, detail: string): ProbeReport => ({
    line: "norwegian",
    method: "plain_fetch",
    searchUrl: NORWEGIAN_SEARCH_URL,
    requestUrl,
    fetchedAt,
    outcome: "failed",
    http,
    reason,
    detail,
    count: null,
    perShip: null,
    results: null,
    market: null,
    subrequests: [],
    notes: [],
    browser: null,
  });

  let response: Response;
  try {
    response = await get(deps, requestUrl);
  } catch (error) {
    return failed(
      NO_RESPONSE,
      "unreachable",
      `The search API request threw ${errorName(error)} before any response.`,
    );
  }

  const http = httpFacts(response);
  const body = await bodyText(response);
  if (body === null) {
    return failed(http, "unreachable", "The search API's body could not be read.");
  }
  const reading = readNorwegianSearch(NORWEGIAN_SEARCH_URL, http, body, {
    redirect: { location: response.headers.get("location"), requestUrl },
  });
  if (reading.outcome === "failed") {
    return failed(http, reading.reason, reading.detail);
  }

  const notes: string[] = [
    "The count counts itineraries, not sailings (D5); one itinerary can have several sailings.",
  ];
  if (!isJsonContentType(http.contentType)) {
    notes.push(
      `The search API's body parsed as JSON although its content-type was ${http.contentType ?? "missing"}.`,
    );
  }
  const market: Market = {
    country: response.headers.get("x-nclh-country"),
    currency: reading.itineraries[0]?.currencyCode ?? null,
  };

  const marketNote = otherMarketNote(market);
  if (marketNote !== null) {
    notes.push(marketNote);
  }

  const subrequests: Subrequest[] = [];
  const results: ResultSummary[] = [];
  const first = reading.itineraries.slice(0, SAILINGS_LIMIT);
  if (first.length === 0) {
    notes.push("No sailings requests were made, because the search has no results.");
  } else {
    const rest = reading.itineraries.length - first.length;
    notes.push(
      `The results are the sailings of the first ${String(first.length)} ${first.length === 1 ? "itinerary" : "itineraries"} only (D23)${rest > 0 ? `; the other ${String(rest)} itineraries' sailings were not requested` : ""}.`,
    );
    // The sailings requests MUST run one at a time, so the loop awaits each before the next.
    for (const itinerary of first) {
      // oxlint-disable-next-line eslint/no-await-in-loop -- The sailings requests MUST run one at a time.
      const outcome = await probeSailings(deps, itinerary, dates);
      subrequests.push(outcome.subrequest);
      results.push(...outcome.results);
      if (outcome.note !== null) {
        notes.push(outcome.note);
      }
    }
  }

  return {
    line: "norwegian",
    method: "plain_fetch",
    searchUrl: NORWEGIAN_SEARCH_URL,
    requestUrl,
    fetchedAt,
    outcome: "read",
    http,
    reason: null,
    detail: reading.detail,
    count: { value: reading.total, unit: "itineraries" },
    perShip: norwegianPerShip(reading.itineraries),
    results,
    market,
    subrequests,
    notes,
    browser: null,
  };
}
