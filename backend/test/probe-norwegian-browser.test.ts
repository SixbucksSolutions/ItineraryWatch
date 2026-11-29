/**
 * Norwegian's Browser Rendering probe (E0.1-T03-S01), with no network: every page load is a
 * constructed `PageLoad`, and every captured response body is the recorded or a constructed
 * Norwegian search response in test/fixtures/norwegian/ (its README says which is which). The
 * 12-of-13 page body is constructed here from the recorded search.
 *
 * RFC 2119 keywords; the capitals are load-bearing. A page MUST be a read only when the probe
 * recognised the search's results, and a 200 alone MUST NOT count as one (D9).
 */

import { describe, expect, it } from "vitest";
import type { CapturedResponse, PageLoad } from "../src/probe/browser";
import { NORWEGIAN_SEARCH_URL } from "../src/probe/norwegian";
import {
  NORWEGIAN_PAGE_PLAN,
  probeNorwegianBrowser,
  readNorwegianPage,
} from "../src/probe/norwegian-browser";
import type { FailureReason, ProbeReport } from "../src/probe/report";
import { NO_RESPONSE } from "../src/probe/report";
import {
  browserDeps,
  capturedResponse,
  documentHttp,
  expectBrowserReport,
  FETCHED_AT,
  failedLoad,
  pageLoad,
} from "./browser-page";
import echoMismatch from "./fixtures/norwegian/constructed-search-echo-mismatch.json";
import emptySearch from "./fixtures/norwegian/constructed-search-empty.json";
import incompleteSearch from "./fixtures/norwegian/constructed-search-incomplete.json";
import noTotalSearch from "./fixtures/norwegian/constructed-search-no-total.json";
import recordedSearch from "./fixtures/norwegian/recorded-search.json";
import recordedSearchMeta from "./fixtures/norwegian/recorded-search.meta.json";

const SEARCH_API = "https://www.ncl.com/api/v2/vacations/search";

/** What the page itself asks for: the search's filters, 12 at a time, durations in the site's order. */
const FILTERED_URL = `${SEARCH_API}?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14,15&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0`;

/** What the page asks for behind "Featured Itineraries": no filters at all. */
const UNFILTERED_URL = `${SEARCH_API}?filterConfig=search-filters-configuration&limit=12&offset=0`;

const RECORDED_HTTP = {
  status: recordedSearchMeta.status,
  server: recordedSearchMeta.headers.server,
  contentType: recordedSearchMeta.headers["content-type"],
  cacheStatus: null,
  age: null,
};

/** What the recorded search has per ship, counted from the capture. */
const PER_SHIP: readonly (readonly [string, number])[] = [
  ["Norwegian Bliss", 3],
  ["Norwegian Dawn", 3],
  ["Norwegian Gem", 1],
  ["Norwegian Jewel", 1],
  ["Norwegian Joy", 2],
  ["Norwegian Pearl", 3],
];

const ALL_CODES = recordedSearch.itineraries.map((itinerary) => itinerary.code);
const LAST_CODE = ALL_CODES[12] ?? "";

/** A constructed page body: the recorded search cut to its first 12 itineraries, `total` still 13. */
function twelveOfThirteen(): typeof recordedSearch {
  const body = structuredClone(recordedSearch);
  body.itineraries = body.itineraries.slice(0, 12);
  body.limit = 12;
  return body;
}

/** The recorded search as the site's "Featured Itineraries" call would answer: nothing selected. */
function unfilteredBody(): typeof recordedSearch {
  const body = structuredClone(recordedSearch);
  body.itineraries = body.itineraries.slice(0, 12);
  body.total = 2635;
  for (const filter of Object.values(body.filters)) {
    for (const option of filter.options) {
      option.isSelected = false;
    }
  }
  return body;
}

/** A captured search API response, as the page's own request got it. */
function searchCapture(
  body: unknown = recordedSearch,
  overrides: Partial<CapturedResponse> = {},
): CapturedResponse {
  return capturedResponse(FILTERED_URL, typeof body === "string" ? body : JSON.stringify(body), {
    http: RECORDED_HTTP,
    headers: { "x-nclh-country": "us" },
    ...overrides,
  });
}

function unfilteredCapture(): CapturedResponse {
  return searchCapture(unfilteredBody(), { url: UNFILTERED_URL });
}

function norwegianLoad(overrides: Partial<PageLoad> = {}): PageLoad {
  return pageLoad(NORWEGIAN_SEARCH_URL, {
    title: "Cruise Vacations | Norwegian Cruise Line",
    ...overrides,
  });
}

/** Reads a load and checks what every browser report holds. */
function read(load: PageLoad): ProbeReport {
  const report = readNorwegianPage(load, FETCHED_AT);
  expectBrowserReport(report, load, "norwegian", NORWEGIAN_SEARCH_URL);
  return report;
}

function expectFailed(report: ProbeReport, reason: FailureReason): void {
  expect(report.outcome).toBe("failed");
  expect(report.reason).toBe(reason);
}

function shipCounts(report: ProbeReport): (readonly [string, number])[] {
  return (report.perShip ?? [])
    .map((entry) => [entry.ship, entry.count] as const)
    .toSorted(([a], [b]) => a.localeCompare(b));
}

describe("The page plan", () => {
  it("Loads Terry's Norwegian search", () => {
    expect(NORWEGIAN_PAGE_PLAN.url).toBe(NORWEGIAN_SEARCH_URL);
  });

  it("Watches the page's own filtered search call", () => {
    expect(NORWEGIAN_PAGE_PLAN.watch(FILTERED_URL, "GET", null)).toBe(true);
  });

  it("Watches the search call under the /us/en/ market prefix too", () => {
    const prefixed = FILTERED_URL.replace("/api/v2/", "/us/en/api/v2/");
    expect(prefixed).not.toBe(FILTERED_URL);
    expect(NORWEGIAN_PAGE_PLAN.watch(prefixed, "GET", null)).toBe(true);
  });

  it("Does not watch the search call under another market's prefix", () => {
    const uk = FILTERED_URL.replace("/api/v2/", "/uk/en/api/v2/");
    expect(NORWEGIAN_PAGE_PLAN.watch(uk, "GET", null)).toBe(false);
  });

  it.each([
    ["a script", "https://www.ncl.com/etc.clientlibs/ncl/app.js", "GET", null],
    ["an image", "https://www.ncl.com/images/ship.jpg", "GET", null],
    [
      "an itinerary's sailings call",
      "https://www.ncl.com/api/vacations/sailings/GEM9MIANPICBRORJWILFMHMIA?dates=Jan-2028",
      "GET",
      null,
    ],
    ["a POST to the search API", FILTERED_URL, "POST", "{}"],
    ["a beacon to another host", "https://analytics.example/collect", "POST", "{}"],
  ] as const)("Does not watch %s", (_label, url, method, body) => {
    expect(NORWEGIAN_PAGE_PLAN.watch(url, method, body)).toBe(false);
  });
});

describe("A read of the page's own filtered search response", () => {
  it("Reads the recorded 13 itineraries, with ship counts and no departure dates", () => {
    const report = read(norwegianLoad({ captured: [searchCapture()] }));

    expect(report).toMatchObject({
      line: "norwegian",
      method: "browser_rendering",
      outcome: "read",
      reason: null,
      requestUrl: FILTERED_URL,
      http: RECORDED_HTTP,
      count: { value: 13, unit: "itineraries" },
    });
    expect(shipCounts(report)).toEqual(PER_SHIP);
    expect(report.results?.length).toBeGreaterThan(0);
    for (const result of report.results ?? []) {
      expect(result.departureDate).toBeNull();
      expect(result.ship).toMatch(/^Norwegian /u);
      expect(ALL_CODES).toContain(result.itineraryCode);
    }
  });

  it("Reads a filtered call that held 12 of 13 as a read with count 13, not as incomplete", () => {
    const report = read(norwegianLoad({ captured: [searchCapture(twelveOfThirteen())] }));

    expect(report).toMatchObject({
      outcome: "read",
      reason: null,
      count: { value: 13, unit: "itineraries" },
    });
    // The per-ship counts are of the 12 held, and the 13th itinerary is not in the results.
    expect(report.perShip?.reduce((sum, entry) => sum + entry.count, 0)).toBe(12);
    expect(shipCounts(report)).toEqual(
      PER_SHIP.map(
        ([ship, count]) => [ship, ship === "Norwegian Joy" ? count - 1 : count] as const,
      ),
    );
    expect(report.results?.map((result) => result.itineraryCode)).not.toContain(LAST_CODE);
    for (const result of report.results ?? []) {
      expect(result.departureDate).toBeNull();
    }
  });

  it("Says in a note that the page loads 12 at a time and the probe pressed nothing", () => {
    const report = read(norwegianLoad({ captured: [searchCapture(twelveOfThirteen())] }));
    expect(report.notes.some((note) => /12\b.*at a time/u.test(note))).toBe(true);
    expect(report.notes.some((note) => /press/iu.test(note))).toBe(true);
  });

  it("Reads a total above the itineraries held, such as 30 over 13, as a read of 30", () => {
    const report = read(norwegianLoad({ captured: [searchCapture(incompleteSearch)] }));
    expect(report.outcome).toBe("read");
    expect(report.count).toEqual({ value: 30, unit: "itineraries" });
    expect(report.perShip?.reduce((sum, entry) => sum + entry.count, 0)).toBe(13);
  });

  it("Takes the market's country from the captured x-nclh-country header", () => {
    const report = read(norwegianLoad({ captured: [searchCapture()] }));
    expect(report.market).toMatchObject({ country: "us", currency: "USD" });
  });

  it("Takes the request URL and HTTP facts from the captured response, not the document", () => {
    const load = norwegianLoad({
      document: documentHttp({
        status: 200,
        server: "AkamaiGHost",
        contentType: "text/html",
        cacheStatus: null,
        age: null,
      }),
      captured: [searchCapture()],
    });
    const report = read(load);
    expect(report.requestUrl).toBe(FILTERED_URL);
    expect(report.http).toEqual(RECORDED_HTTP);
  });

  it("Fills the browser's facts from the load, and counts every watched response", () => {
    const load = norwegianLoad({
      finalUrl: `${NORWEGIAN_SEARCH_URL}&page=1`,
      title: "Norwegian vacations",
      webdriver: false,
      userAgent: "Mozilla/5.0 (Constructed) Chrome/999",
      captured: [unfilteredCapture(), searchCapture()],
    });
    expect(read(load).browser).toEqual({
      finalUrl: `${NORWEGIAN_SEARCH_URL}&page=1`,
      title: "Norwegian vacations",
      webdriver: false,
      userAgent: "Mozilla/5.0 (Constructed) Chrome/999",
      watchedResponses: 2,
    });
  });

  it("Says in a note that the browser was not disguised", () => {
    const report = read(norwegianLoad({ captured: [searchCapture()] }));
    const note = report.notes.find((n) => /disguis/iu.test(n));
    expect(note).toMatch(/User-Agent/iu);
    expect(note).toMatch(/webdriver|automation/iu);
  });

  it("Judges the first filtered response, not a later one", () => {
    const load = norwegianLoad({
      captured: [searchCapture("Not JSON at all"), searchCapture(recordedSearch)],
    });
    expectFailed(read(load), "not_json");
  });

  it("Skips an unfiltered response that arrives before the filtered one", () => {
    const report = read(norwegianLoad({ captured: [unfilteredCapture(), searchCapture()] }));
    expect(report.outcome).toBe("read");
    expect(report.requestUrl).toBe(FILTERED_URL);
    expect(report.count).toEqual({ value: 13, unit: "itineraries" });
  });
});

describe("Which captured responses are the search's own filtered ones", () => {
  it.each([
    ["Durations in the search URL's own order", "durations=15,9-14"],
    ["Durations with their comma encoded", "durations=9-14%2C15"],
    ["Durations in the other order, encoded", "durations=15%2C9-14"],
  ])("Matches %s", (_label, durations) => {
    const url = `${SEARCH_API}?destinations=CARIBBEAN&dates=Jan-2028&${durations}&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0`;
    const report = read(norwegianLoad({ captured: [searchCapture(recordedSearch, { url })] }));
    expect(report.outcome).toBe("read");
    expect(report.requestUrl).toBe(url);
  });

  it("Matches whatever the order of the parameters", () => {
    const url = `${SEARCH_API}?offset=0&limit=12&sort=duration_desc&durations=15,9-14&dates=Jan-2028&destinations=CARIBBEAN&filterConfig=search-filters-configuration`;
    const report = read(norwegianLoad({ captured: [searchCapture(recordedSearch, { url })] }));
    expect(report.outcome).toBe("read");
  });

  it.each([
    ["another destination", "destinations=ALASKA&dates=Jan-2028&durations=9-14,15"],
    ["another month", "destinations=CARIBBEAN&dates=Feb-2028&durations=9-14,15"],
    ["only one of the durations", "destinations=CARIBBEAN&dates=Jan-2028&durations=15"],
    ["an extra duration", "destinations=CARIBBEAN&dates=Jan-2028&durations=1-4,9-14,15"],
    ["no destinations", "dates=Jan-2028&durations=9-14,15"],
    ["no dates", "destinations=CARIBBEAN&durations=9-14,15"],
    ["no durations", "destinations=CARIBBEAN&dates=Jan-2028"],
    ["no filters", "featured=true"],
  ])("Does not read a response with %s, however good its body", (_label, query) => {
    const url = `${SEARCH_API}?${query}&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0`;
    const load = norwegianLoad({
      text: "Your Search returned 0 matches. Featured Itineraries",
      captured: [searchCapture(recordedSearch, { url })],
    });
    const report = read(load);
    expect(report.outcome).toBe("failed");
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
    expect(report.http).toEqual(load.document);
  });

  it.each([
    ["a POST", { method: "POST" }],
    ["a call to another host", { url: FILTERED_URL.replace("www.ncl.com", "www.example.com") }],
    [
      "a call to another path",
      { url: FILTERED_URL.replace("/api/v2/vacations/search", "/api/v2/vacations/other") },
    ],
  ])("Does not read %s with the right filters", (_label, overrides) => {
    const load = norwegianLoad({ captured: [searchCapture(recordedSearch, overrides)] });
    const report = read(load);
    expect(report.outcome).toBe("failed");
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
  });
});

describe("The same rules as the plain probe, on the filtered response", () => {
  it.each([
    [401, "refused"],
    [403, "refused"],
    [429, "refused"],
    [500, "http_status"],
    [302, "http_status"],
  ] as const)("Fails a filtered response with status %i as %s", (status, reason) => {
    const http = {
      status,
      server: "AkamaiGHost",
      contentType: "text/html",
      cacheStatus: null,
      age: null,
    };
    const report = read(norwegianLoad({ captured: [searchCapture("<html></html>", { http })] }));
    expectFailed(report, reason);
    expect(report.http).toEqual(http);
    expect(report.requestUrl).toBe(FILTERED_URL);
  });

  it("Fails a body that is not JSON as not_json", () => {
    const report = read(norwegianLoad({ captured: [searchCapture("<html>Not JSON</html>")] }));
    expectFailed(report, "not_json");
  });

  it("Fails a body with no total as unexpected_shape", () => {
    expectFailed(
      read(norwegianLoad({ captured: [searchCapture(noTotalSearch)] })),
      "unexpected_shape",
    );
  });

  it("Fails a total below the itineraries held as unexpected_shape", () => {
    const body = structuredClone(recordedSearch);
    body.total = 5;
    expectFailed(read(norwegianLoad({ captured: [searchCapture(body)] })), "unexpected_shape");
  });

  it("Fails a response that does not echo the search's filters as filters_not_echoed", () => {
    expectFailed(
      read(norwegianLoad({ captured: [searchCapture(echoMismatch)] })),
      "filters_not_echoed",
    );
  });

  it("Fails a 12-of-13 response whose filters are not echoed as filters_not_echoed, not as a read", () => {
    const body = twelveOfThirteen();
    for (const option of body.filters.destinations.options) {
      option.isSelected = option.code === "ALASKA";
    }
    expectFailed(read(norwegianLoad({ captured: [searchCapture(body)] })), "filters_not_echoed");
  });

  it("Fails a 200 captured response whose body could not be read as browser_error", () => {
    const report = read(norwegianLoad({ captured: [searchCapture(null, { body: null })] }));
    expectFailed(report, "browser_error");
    expect(report.requestUrl).toBe(FILTERED_URL);
  });

  it("Judges a captured redirect, whose body a browser cannot read, by its status and Location", () => {
    const http = {
      status: 301,
      server: "cloudflare",
      contentType: null,
      cacheStatus: null,
      age: null,
    };
    const report = read(
      norwegianLoad({
        captured: [
          searchCapture(null, {
            body: null,
            http,
            headers: { location: "/api/v2/vacations/search/?destinations=CARIBBEAN&t=SECRET" },
          }),
        ],
      }),
    );
    expectFailed(report, "http_status");
    expect(report.http).toEqual(http);
    expect(report.detail).toContain(
      "Location header points to https://www.ncl.com/api/v2/vacations/search/, its query left out.",
    );
    expect(JSON.stringify(report)).not.toContain("SECRET");
  });
});

describe("A search the site says has no results", () => {
  const FEATURED_TEXT = "Your Search returned 0 matches Featured Itineraries";

  it("Reads a filtered total of 0 with the filters echoed as a read with count 0", () => {
    const report = read(norwegianLoad({ captured: [searchCapture(emptySearch)] }));
    expect(report).toMatchObject({
      outcome: "read",
      reason: null,
      count: { value: 0, unit: "itineraries" },
    });
    expect(report.results ?? []).toEqual([]);
    expect(report.perShip ?? []).toEqual([]);
  });

  it("Still reads count 0 when a later unfiltered Featured Itineraries response and text follow", () => {
    const load = norwegianLoad({
      text: FEATURED_TEXT,
      captured: [searchCapture(emptySearch), unfilteredCapture()],
    });
    const report = read(load);
    expect(report).toMatchObject({ outcome: "read", count: { value: 0, unit: "itineraries" } });
    expect(report.requestUrl).toBe(FILTERED_URL);
    expect(report.browser?.watchedResponses).toBe(2);
  });

  it("Still reads count 0 when the unfiltered response arrived first", () => {
    const load = norwegianLoad({
      text: FEATURED_TEXT,
      captured: [unfilteredCapture(), searchCapture(emptySearch)],
    });
    expect(read(load)).toMatchObject({ outcome: "read", count: { value: 0, unit: "itineraries" } });
  });

  it("Does not read an empty body whose filters are not echoed", () => {
    const body = structuredClone(emptySearch);
    for (const option of body.filters.destinations.options) {
      option.isSelected = false;
    }
    expectFailed(
      read(norwegianLoad({ text: FEATURED_TEXT, captured: [searchCapture(body)] })),
      "filters_not_echoed",
    );
  });
});

describe("A page with no filtered search response", () => {
  it("Does not read an unfiltered response alone, and fails empty_unconfirmed on Featured Itineraries", () => {
    const load = norwegianLoad({
      text: "Featured Itineraries",
      captured: [unfilteredCapture()],
    });
    const report = read(load);
    expectFailed(report, "empty_unconfirmed");
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
    expect(report.http).toEqual(load.document);
    expect(report.count).toBeNull();
  });

  it.each([
    ["Featured Itineraries", "Featured Itineraries Norwegian Bliss Norwegian Joy"],
    ["0 matches", "Your Search returned 0 matches"],
  ])("Fails as empty_unconfirmed when the text holds %s", (_label, text) => {
    expectFailed(read(norwegianLoad({ text })), "empty_unconfirmed");
  });

  it("Fails as unexpected_shape, with the reason, when nothing was captured and the text says nothing", () => {
    const report = read(norwegianLoad());
    expectFailed(report, "unexpected_shape");
    expect(report.detail).toMatch(/search/iu);
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
    expect(report.http).toEqual(documentHttp());
  });

  it("Fails an unfiltered response alone, with plain text, as unexpected_shape and not as a read", () => {
    const report = read(norwegianLoad({ captured: [unfilteredCapture()] }));
    expectFailed(report, "unexpected_shape");
  });

  it("Adds a wait error's message to the detail", () => {
    const load = norwegianLoad({
      error: { stage: "wait", message: "Timed out after 35000 ms waiting for a response" },
    });
    const report = read(load);
    expectFailed(report, "unexpected_shape");
    expect(report.detail).toContain("Timed out after 35000 ms waiting for a response");
  });

  it.each([
    ["Pardon Our Interruption", "Pardon Our Interruption. We have detected unusual activity."],
    ["a CAPTCHA", "Please complete the CAPTCHA to continue."],
    ["Akamai's Access Denied text", "Access Denied. You don't have permission to access this."],
  ])("Fails as challenge when the page text holds %s", (_label, text) => {
    expectFailed(read(norwegianLoad({ text })), "challenge");
  });

  it("Puts a challenge before the empty-search texts", () => {
    const load = norwegianLoad({ text: "Pardon Our Interruption. Featured Itineraries" });
    expectFailed(read(load), "challenge");
  });
});

describe("The checks before the response is read, in order", () => {
  it("Fails a launch error as browser_error, with the browser's facts as far as they are known", () => {
    const report = read(failedLoad(NORWEGIAN_SEARCH_URL, "launch", "No browser could be started"));
    expectFailed(report, "browser_error");
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
    expect(report.http).toEqual(NO_RESPONSE);
    expect(report.browser).toEqual({
      finalUrl: null,
      title: null,
      webdriver: null,
      userAgent: null,
      watchedResponses: 0,
    });
  });

  it("Puts a launch error before everything else, a captured read included", () => {
    const load = norwegianLoad({
      error: { stage: "launch", message: "No browser could be started" },
      captured: [searchCapture()],
    });
    expectFailed(read(load), "browser_error");
  });

  it("Fails a navigate error with no document as unreachable", () => {
    const report = read(failedLoad(NORWEGIAN_SEARCH_URL, "navigate", "net::ERR_NAME_NOT_RESOLVED"));
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_RESPONSE);
  });

  it("Does not call a navigate error unreachable when a document did come back", () => {
    const load = norwegianLoad({
      error: { stage: "navigate", message: "Timeout 30000ms exceeded" },
      captured: [searchCapture()],
    });
    const report = read(load);
    expect(report.reason).not.toBe("unreachable");
    expect(report.reason).not.toBe("browser_error");
  });

  it.each([401, 403, 429])("Fails a document with status %i as refused", (status) => {
    const load = norwegianLoad({
      document: documentHttp({ status, server: "AkamaiGHost" }),
      captured: [searchCapture()],
    });
    const report = read(load);
    expectFailed(report, "refused");
    expect(report.http.status).toBe(status);
    expect(report.requestUrl).toBe(NORWEGIAN_SEARCH_URL);
  });

  it('Fails a 200 document titled "Access Denied" as refused', () => {
    const load = norwegianLoad({ title: "Access Denied", captured: [searchCapture()] });
    expectFailed(read(load), "refused");
  });

  it("Puts a navigate error with no document before a refusal title", () => {
    const load = failedLoad(NORWEGIAN_SEARCH_URL, "navigate", "net::ERR_CONNECTION_RESET", {
      title: "Access Denied",
    });
    expectFailed(read(load), "unreachable");
  });

  it("Puts a refusal before an empty-search text", () => {
    const load = norwegianLoad({
      document: documentHttp({ status: 403 }),
      text: "Your Search returned 0 matches",
    });
    expectFailed(read(load), "refused");
  });
});

describe("Running the probe", () => {
  it("Loads the page once with the page plan, never calls fetch, and reads the load", async () => {
    const load = norwegianLoad({ captured: [searchCapture(twelveOfThirteen())] });
    const deps = browserDeps(load);
    const report = await probeNorwegianBrowser(deps);

    expect(deps.plans).toHaveLength(1);
    expect(deps.plans[0]).toBe(NORWEGIAN_PAGE_PLAN);
    expect(deps.fetched).toEqual([]);
    expectBrowserReport(report, load, "norwegian", NORWEGIAN_SEARCH_URL);
    expect(report.outcome).toBe("read");
    expect(report.count).toEqual({ value: 13, unit: "itineraries" });
  });

  it("Makes none of D23's sailings calls, even for a read with itineraries", async () => {
    const deps = browserDeps(norwegianLoad({ captured: [searchCapture()] }));
    const report = await probeNorwegianBrowser(deps);
    expect(report.outcome).toBe("read");
    expect(deps.fetched).toEqual([]);
    expect(report.subrequests).toEqual([]);
  });

  it("Takes the fetch time from deps.now", async () => {
    const at = new Date("2027-03-04T05:06:07.000Z");
    const report = await probeNorwegianBrowser(
      browserDeps(norwegianLoad({ captured: [searchCapture()] }), () => at),
    );
    expect(report.fetchedAt).toBe("2027-03-04T05:06:07.000Z");
  });

  it.each([
    ["a launch error", failedLoad(NORWEGIAN_SEARCH_URL, "launch", "No browser"), "browser_error"],
    ["a page with nothing captured", norwegianLoad(), "unexpected_shape"],
    [
      "a page with only the unfiltered call",
      norwegianLoad({ text: "Featured Itineraries", captured: [unfilteredCapture()] }),
      "empty_unconfirmed",
    ],
  ] as const)("Loads once and fetches nothing for %s", async (_label, load, reason) => {
    const deps = browserDeps(load);
    const report = await probeNorwegianBrowser(deps);
    expect(deps.plans).toHaveLength(1);
    expect(deps.fetched).toEqual([]);
    expectFailed(report, reason);
    expect(report.method).toBe("browser_rendering");
  });
});
