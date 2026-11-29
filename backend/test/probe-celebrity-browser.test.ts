/**
 * Celebrity's Browser Rendering probe (E0.1-T03-S01), with no network: every page load is a
 * constructed `PageLoad`, and every captured response body is the recorded Celebrity response in
 * test/fixtures/celebrity/ (or that response with one change, named `constructed` here).
 *
 * RFC 2119 keywords; the capitals are load-bearing. A page MUST be a read only when the probe
 * recognised the search's results, and a 200 alone MUST NOT count as one (D9).
 */

import { describe, expect, it } from "vitest";
import type { CapturedResponse, PageLoad } from "../src/probe/browser";
import {
  CELEBRITY_GRAPH_URL,
  CELEBRITY_SEARCH_URL,
  celebrityFilterString,
  readCelebrityResponse,
} from "../src/probe/celebrity";
import {
  CELEBRITY_PAGE_PLAN,
  probeCelebrityBrowser,
  readCelebrityPage,
} from "../src/probe/celebrity-browser";
import type { FailureReason, ProbeReport } from "../src/probe/report";
import { NO_RESPONSE } from "../src/probe/report";
import {
  browserDeps,
  CELEBRITY_PAGE_QUERY,
  capturedResponse,
  documentHttp,
  expectBrowserReport,
  FETCHED_AT,
  failedLoad,
  JSON_TYPE,
  pageLoad,
} from "./browser-page";
import maintenancePage from "./fixtures/celebrity/constructed-under-maintenance.html?raw";
import recordedBody from "./fixtures/celebrity/recorded-graph-response.json?raw";

const FILTERS = celebrityFilterString(CELEBRITY_SEARCH_URL);
const RECORDED_HTTP = {
  status: 200,
  server: "istio-envoy",
  contentType: JSON_TYPE,
  cacheStatus: null,
  age: null,
};
const MAINTENANCE_TITLE = "Celebrity Cruises - Under Maintenance";

const PAGE_QUERY = CELEBRITY_PAGE_QUERY;

function graphRequestBody(filters: string = FILTERS, query: string = PAGE_QUERY): string {
  return JSON.stringify({ query, variables: { filters, pagination: { count: 24, skip: 0 } } });
}

// The recorded response as data, so a constructed variant is the recorded response with one change.
type Json = null | boolean | number | string | Json[] | JsonObject;
interface JsonObject {
  [key: string]: Json;
}

function obj(value: Json | undefined): JsonObject {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error("Not an object");
  }
  return value;
}

function arr(value: Json | undefined): Json[] {
  if (!Array.isArray(value)) {
    throw new TypeError("Not an array");
  }
  return value;
}

function resultsOf(root: JsonObject): JsonObject {
  return obj(obj(obj(root.data).cruiseSearch).results);
}

function itineraryAt(root: JsonObject, index: number): JsonObject {
  return obj(obj(obj(arr(resultsOf(root).cruises)[index]).masterSailing).itinerary);
}

/** The recorded response with `edit` applied, as the JSON text a response would carry. */
function constructed(edit: (root: JsonObject) => void): string {
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- The recorded response is JSON text.
  const root = obj(JSON.parse(recordedBody) as Json);
  edit(root);
  return JSON.stringify(root);
}

/** The page's own graph POST, as the browser captured it. */
function graphCapture(
  body: string | null = recordedBody,
  overrides: Partial<CapturedResponse> = {},
): CapturedResponse {
  return capturedResponse(CELEBRITY_GRAPH_URL, body, {
    method: "POST",
    requestBody: graphRequestBody(),
    http: RECORDED_HTTP,
    ...overrides,
  });
}

function celebrityLoad(overrides: Partial<PageLoad> = {}): PageLoad {
  return pageLoad(CELEBRITY_SEARCH_URL, overrides);
}

/** Reads a load and checks what every browser report holds. */
function read(load: PageLoad): ProbeReport {
  const report = readCelebrityPage(load, FETCHED_AT);
  expectBrowserReport(report, load, "celebrity", CELEBRITY_SEARCH_URL);
  return report;
}

function expectFailed(report: ProbeReport, reason: FailureReason): void {
  expect(report.outcome).toBe("failed");
  expect(report.reason).toBe(reason);
}

describe("The page plan", () => {
  it("Loads Terry's example search", () => {
    expect(CELEBRITY_PAGE_PLAN.url).toBe(CELEBRITY_SEARCH_URL);
  });

  it("Watches the page's own cruiseSearch POST to the graph endpoint", () => {
    expect(CELEBRITY_PAGE_PLAN.watch(CELEBRITY_GRAPH_URL, "POST", graphRequestBody())).toBe(true);
  });

  it.each([
    ["a script", "https://www.celebritycruises.com/static/app.js", "GET", null],
    ["an image", "https://www.celebritycruises.com/images/ship.jpg", "GET", null],
    ["a beacon to another host", "https://analytics.example/collect", "POST", "{}"],
    ["a GET to the graph endpoint", CELEBRITY_GRAPH_URL, "GET", null],
  ] as const)("Does not watch %s", (_label, url, method, body) => {
    expect(CELEBRITY_PAGE_PLAN.watch(url, method, body)).toBe(false);
  });
});

describe("A read of the page's own cruiseSearch response", () => {
  it("Reports 6 itineraries with the ship counts and dates of the recorded response", () => {
    const report = read(celebrityLoad({ captured: [graphCapture()] }));

    expect(report).toMatchObject({
      line: "celebrity",
      method: "browser_rendering",
      outcome: "read",
      reason: null,
      requestUrl: CELEBRITY_GRAPH_URL,
      http: RECORDED_HTTP,
      count: { value: 6, unit: "itineraries" },
    });
    expect(report.perShip).toEqual([
      { ship: "Celebrity Eclipse", shipCode: "EC", count: 3 },
      { ship: "Celebrity Ascent", shipCode: "AT", count: 3 },
    ]);
    expect(report.results).toHaveLength(6);
    // D5's example: Celebrity Eclipse EC12D059 sails on 2028-01-17.
    expect(report.results?.find((r) => r.itineraryCode === "EC12D059")).toMatchObject({
      ship: "Celebrity Eclipse",
      departureDate: "2028-01-17",
    });
  });

  it("Reads the same as the plain probe does for the same response body", async () => {
    const plain = await readCelebrityResponse(
      new Response(recordedBody, { status: 200, headers: { "content-type": JSON_TYPE } }),
      FETCHED_AT,
    );
    const report = read(celebrityLoad({ captured: [graphCapture()] }));

    expect(plain.outcome).toBe("read");
    expect(report.outcome).toBe("read");
    expect(report.count).toEqual(plain.count);
    expect(report.perShip).toEqual(plain.perShip);
    expect(report.results).toEqual(plain.results);
    expect(report.detail).toBe(plain.detail);
  });

  it("Takes the request URL and HTTP facts from the captured response, not the document", () => {
    const load = celebrityLoad({
      document: documentHttp({ status: 200, server: "AkamaiNetStorage" }),
      captured: [graphCapture(recordedBody, { url: `${CELEBRITY_GRAPH_URL}?from=page` })],
    });
    const report = read(load);
    expect(report.outcome).toBe("read");
    expect(report.requestUrl).toBe(`${CELEBRITY_GRAPH_URL}?from=page`);
    expect(report.http).toEqual(RECORDED_HTTP);
  });

  it("Fills the browser's facts from the load, and counts every watched response", () => {
    const load = celebrityLoad({
      finalUrl: `${CELEBRITY_SEARCH_URL}#results`,
      title: "Celebrity Cruises search",
      webdriver: false,
      userAgent: "Mozilla/5.0 (Constructed) Chrome/999",
      captured: [graphCapture(), graphCapture()],
    });
    expect(read(load).browser).toEqual({
      finalUrl: `${CELEBRITY_SEARCH_URL}#results`,
      title: "Celebrity Cruises search",
      webdriver: false,
      userAgent: "Mozilla/5.0 (Constructed) Chrome/999",
      watchedResponses: 2,
    });
  });

  it("Says in a note that the browser was not disguised", () => {
    const report = read(celebrityLoad({ captured: [graphCapture()] }));
    const note = report.notes.find((n) => /disguis/iu.test(n));
    expect(note).toMatch(/User-Agent/iu);
    expect(note).toMatch(/webdriver|automation/iu);
  });

  it("Skips captures that are not the cruiseSearch POST and reads the one that is", () => {
    const load = celebrityLoad({
      captured: [
        capturedResponse(CELEBRITY_GRAPH_URL, "{}", { method: "GET" }),
        graphCapture("{}", { requestBody: graphRequestBody(FILTERS, "query Other { x }") }),
        graphCapture(),
      ],
    });
    const report = read(load);
    expect(report.outcome).toBe("read");
    expect(report.browser?.watchedResponses).toBe(3);
  });

  it("Matches a graph URL whose path ends /graph even with a query string", () => {
    const load = celebrityLoad({
      captured: [graphCapture(recordedBody, { url: `${CELEBRITY_GRAPH_URL}?x=1` })],
    });
    expect(read(load).outcome).toBe("read");
  });

  it.each([
    ["a POST to another host", { url: "https://www.example.com/cruises/graph" }],
    ["a POST to Royal Caribbean's graph", { url: "https://www.royalcaribbean.com/cruises/graph" }],
    ["a GET", { method: "GET" }],
    [
      "a path that does not end /graph",
      { url: "https://www.celebritycruises.com/cruises/graphql" },
    ],
    [
      "a request body with no cruiseSearch",
      { requestBody: graphRequestBody(FILTERS, "query { x }") },
    ],
    ["no request body", { requestBody: null }],
    [
      "another search's filter string",
      { requestBody: graphRequestBody("nights:3~5|visiting:EUROP") },
    ],
  ] as const)("Does not read a captured response that is %s", (_label, overrides) => {
    const load = celebrityLoad({ captured: [graphCapture(recordedBody, overrides)] });
    const report = read(load);
    expect(report.outcome).toBe("failed");
    expect(report.requestUrl).toBe(CELEBRITY_SEARCH_URL);
    expect(report.http).toEqual(load.document);
  });

  it("Judges the first matching response, not a later one", () => {
    const load = celebrityLoad({
      captured: [graphCapture("Not JSON at all"), graphCapture(recordedBody)],
    });
    expectFailed(read(load), "not_json");
  });
});

describe("The same rules as the plain probe, on the captured response", () => {
  const cases: readonly (readonly [string, FailureReason, () => string])[] = [
    ["a body that is not JSON", "not_json", () => "<html>Not JSON</html>"],
    [
      "a GraphQL errors entry",
      "unexpected_shape",
      () =>
        constructed((root) => {
          root.errors = [{ message: "Boom" }];
        }),
    ],
    [
      "no cruises list",
      "unexpected_shape",
      () =>
        constructed((root) => {
          root.data = {};
        }),
    ],
    [
      "a ship code that is not Celebrity's",
      "unexpected_shape",
      () =>
        constructed((root) => {
          obj(itineraryAt(root, 0).ship).code = "XX";
        }),
    ],
    [
      "a sailing outside the search's dates",
      "filters_not_echoed",
      () =>
        constructed((root) => {
          const cruise = obj(arr(resultsOf(root).cruises)[0]);
          obj(arr(cruise.sailings)[0]).startDate = "2028-03-01";
        }),
    ],
    [
      "a total above the cruises held",
      "incomplete",
      () =>
        constructed((root) => {
          resultsOf(root).total = 30;
        }),
    ],
    [
      "a total below the cruises held",
      "unexpected_shape",
      () =>
        constructed((root) => {
          resultsOf(root).total = 2;
        }),
    ],
    [
      "no cruises and a total of 0",
      "empty_unconfirmed",
      () =>
        constructed((root) => {
          resultsOf(root).cruises = [];
          resultsOf(root).total = 0;
        }),
    ],
  ];

  it.each(cases)("Fails %s as the plain probe does, as %s", async (_label, reason, makeBody) => {
    const body = makeBody();
    const plain = await readCelebrityResponse(
      new Response(body, { status: 200, headers: { "content-type": JSON_TYPE } }),
      FETCHED_AT,
    );
    expect(plain.reason).toBe(reason);

    const report = read(celebrityLoad({ captured: [graphCapture(body)] }));
    expectFailed(report, reason);
    expect(report.count).toEqual(plain.count);
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
    expect(report.http).toEqual(RECORDED_HTTP);
  });

  it.each([
    [401, "refused"],
    [403, "refused"],
    [429, "refused"],
    [500, "http_status"],
    [302, "http_status"],
  ] as const)("Fails a captured response with status %i as %s", (status, reason) => {
    const http = {
      status,
      server: "AkamaiGHost",
      contentType: "text/html",
      cacheStatus: null,
      age: null,
    };
    const report = read(celebrityLoad({ captured: [graphCapture("<html></html>", { http })] }));
    expectFailed(report, reason);
    expect(report.http).toEqual(http);
  });

  it("Fails a 200 captured response whose body is the Under Maintenance page as maintenance_page", () => {
    const http = {
      status: 200,
      server: "AkamaiNetStorage",
      contentType: "text/html",
      cacheStatus: null,
      age: null,
    };
    const report = read(celebrityLoad({ captured: [graphCapture(maintenancePage, { http })] }));
    expectFailed(report, "maintenance_page");
  });

  it("Fails a 200 captured response whose body could not be read as browser_error", () => {
    const report = read(celebrityLoad({ captured: [graphCapture(null)] }));
    expectFailed(report, "browser_error");
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
  });

  it("Judges a captured redirect, whose body a browser cannot read, by its status and Location", () => {
    const http = {
      status: 301,
      server: "AkamaiGHost",
      contentType: null,
      cacheStatus: null,
      age: null,
    };
    const report = read(
      celebrityLoad({
        captured: [
          graphCapture(null, {
            http,
            headers: { location: "https://www.celebritycruises.com/moved?session=SECRET" },
          }),
        ],
      }),
    );
    expectFailed(report, "http_status");
    expect(report.http).toEqual(http);
    expect(report.detail).toContain(
      "Location header points to https://www.celebritycruises.com/moved, its query left out.",
    );
    expect(JSON.stringify(report)).not.toContain("SECRET");
  });

  it.each(["sailingNights", "startDate", "masterSailing"])(
    "Reads a response that holds every field even when the page's query text lacks the word %s",
    (field) => {
      // The query-text check is a word match, so it MUST NOT overturn a read of the response itself.
      const query = PAGE_QUERY.replace(field, "");
      const report = read(
        celebrityLoad({
          captured: [graphCapture(recordedBody, { requestBody: graphRequestBody(FILTERS, query) })],
        }),
      );
      expect(report.outcome).toBe("read");
      expect(report.count).toEqual({ value: 6, unit: "itineraries" });
    },
  );

  it("Names a field the page's own query does not ask for when the response lacks it", () => {
    const query = PAGE_QUERY.replace("sailingNights", "");
    const body = constructed((root) => {
      for (const index of arr(resultsOf(root).cruises).keys()) {
        delete itineraryAt(root, index).sailingNights;
      }
    });
    const report = read(
      celebrityLoad({
        captured: [graphCapture(body, { requestBody: graphRequestBody(FILTERS, query) })],
      }),
    );
    expectFailed(report, "unexpected_shape");
    expect(report.detail).toContain("has no whole number of sailingNights");
    expect(report.detail).toContain("does not ask for sailingNights");
  });

  it("Does not name the query's fields on a failure other than unexpected_shape", () => {
    const query = PAGE_QUERY.replace("sailingNights", "");
    const body = constructed((root) => {
      resultsOf(root).total = 30;
    });
    const report = read(
      celebrityLoad({
        captured: [graphCapture(body, { requestBody: graphRequestBody(FILTERS, query) })],
      }),
    );
    expectFailed(report, "incomplete");
    expect(report.detail).not.toContain("does not ask for");
  });
});

describe("The checks before the response is read, in order", () => {
  it("Fails a launch error as browser_error, with the browser's facts as far as they are known", () => {
    const load = failedLoad(CELEBRITY_SEARCH_URL, "launch", "No browser could be started");
    const report = read(load);
    expectFailed(report, "browser_error");
    expect(report.requestUrl).toBe(CELEBRITY_SEARCH_URL);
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
    const load = celebrityLoad({
      error: { stage: "launch", message: "No browser could be started" },
      captured: [graphCapture()],
    });
    expectFailed(read(load), "browser_error");
  });

  it("Fails a navigate error with no document as unreachable", () => {
    const load = failedLoad(CELEBRITY_SEARCH_URL, "navigate", "net::ERR_NAME_NOT_RESOLVED");
    const report = read(load);
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_RESPONSE);
  });

  it("Does not call a navigate error unreachable when a document did come back", () => {
    const load = celebrityLoad({
      error: { stage: "navigate", message: "Timeout 30000ms exceeded" },
      captured: [graphCapture()],
    });
    const report = read(load);
    expect(report.reason).not.toBe("unreachable");
    expect(report.reason).not.toBe("browser_error");
  });

  it.each([401, 403, 429])("Fails a document with status %i as refused", (status) => {
    const load = celebrityLoad({
      document: documentHttp({ status, server: "AkamaiGHost" }),
      captured: [graphCapture()],
    });
    const report = read(load);
    expectFailed(report, "refused");
    expect(report.http.status).toBe(status);
    expect(report.requestUrl).toBe(CELEBRITY_SEARCH_URL);
  });

  it('Fails a 200 document titled "Access Denied" as refused', () => {
    const load = celebrityLoad({ title: "Access Denied", captured: [graphCapture()] });
    expectFailed(read(load), "refused");
  });

  it("Puts a refusal before the maintenance check", () => {
    const load = celebrityLoad({
      document: documentHttp({ status: 403 }),
      title: MAINTENANCE_TITLE,
    });
    expectFailed(read(load), "refused");
  });

  it("Puts a navigate error with no document before a refusal title", () => {
    const load = failedLoad(CELEBRITY_SEARCH_URL, "navigate", "net::ERR_CONNECTION_RESET", {
      title: "Access Denied",
    });
    expectFailed(read(load), "unreachable");
  });

  it.each([true, false])(
    "Fails a 200 Under Maintenance title as maintenance_page and says navigator.webdriver was %s",
    (webdriver) => {
      expect(maintenancePage).toContain(`<title>${MAINTENANCE_TITLE}</title>`);
      const load = celebrityLoad({
        title: MAINTENANCE_TITLE,
        webdriver,
        text: "Under Maintenance. Please be patient with us as we improve your web experience.",
      });
      const report = read(load);
      expectFailed(report, "maintenance_page");
      expect(report.http.status).toBe(200);
      expect(report.detail).toMatch(/Akamai/u);
      expect(report.detail).toMatch(/headless/iu);
      expect(report.detail).toMatch(/webdriver/u);
      expect(report.detail).toContain(String(webdriver));
    },
  );

  it("Fails the Under Maintenance title whatever the case", () => {
    expectFailed(read(celebrityLoad({ title: "UNDER MAINTENANCE" })), "maintenance_page");
  });

  it("Puts the maintenance check before the captured response, so a read never hides it", () => {
    const load = celebrityLoad({ title: MAINTENANCE_TITLE, captured: [graphCapture()] });
    const report = read(load);
    expectFailed(report, "maintenance_page");
    expect(report.count).toBeNull();
  });
});

describe("A page that made no cruiseSearch request", () => {
  it("Fails as unexpected_shape, saying the page made no cruiseSearch request", () => {
    const report = read(celebrityLoad());
    expectFailed(report, "unexpected_shape");
    expect(report.detail).toMatch(/cruiseSearch/u);
    expect(report.requestUrl).toBe(CELEBRITY_SEARCH_URL);
    expect(report.http).toEqual(documentHttp());
  });

  it("Adds a wait error's message to the detail", () => {
    const load = celebrityLoad({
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
    expectFailed(read(celebrityLoad({ text })), "challenge");
  });

  it("Fails as challenge when the title is Pardon Our Interruption", () => {
    expectFailed(read(celebrityLoad({ title: "Pardon Our Interruption" })), "challenge");
  });

  it("Counts what the page fetched even when none of it was used", () => {
    const load = celebrityLoad({
      captured: [capturedResponse("https://www.celebritycruises.com/other", "{}")],
    });
    expect(read(load).browser?.watchedResponses).toBe(1);
  });
});

describe("Running the probe", () => {
  it("Loads the page once with the page plan, never calls fetch, and reads the load", async () => {
    const load = celebrityLoad({ captured: [graphCapture()] });
    const deps = browserDeps(load);
    const report = await probeCelebrityBrowser(deps);

    expect(deps.plans).toHaveLength(1);
    expect(deps.plans[0]).toBe(CELEBRITY_PAGE_PLAN);
    expect(deps.fetched).toEqual([]);
    expectBrowserReport(report, load, "celebrity", CELEBRITY_SEARCH_URL);
    expect(report.outcome).toBe("read");
    expect(report.count).toEqual({ value: 6, unit: "itineraries" });
  });

  it("Takes the fetch time from deps.now", async () => {
    const at = new Date("2027-03-04T05:06:07.000Z");
    const report = await probeCelebrityBrowser(
      browserDeps(celebrityLoad({ captured: [graphCapture()] }), () => at),
    );
    expect(report.fetchedAt).toBe("2027-03-04T05:06:07.000Z");
  });

  it.each([
    ["a launch error", failedLoad(CELEBRITY_SEARCH_URL, "launch", "No browser"), "browser_error"],
    ["a page with nothing captured", celebrityLoad(), "unexpected_shape"],
    ["a maintenance page", celebrityLoad({ title: MAINTENANCE_TITLE }), "maintenance_page"],
  ] as const)("Loads once and fetches nothing for %s", async (_label, load, reason) => {
    const deps = browserDeps(load);
    const report = await probeCelebrityBrowser(deps);
    expect(deps.plans).toHaveLength(1);
    expect(deps.fetched).toEqual([]);
    expectFailed(report, reason);
    expect(report.method).toBe("browser_rendering");
  });
});
