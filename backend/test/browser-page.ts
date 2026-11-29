/**
 * Helpers for the browser probes' tests (E0.1-T03-S01): a constructed `PageLoad`, deps with a fake
 * `loadPage`, and the checks every browser report MUST pass. No test reaches the network: a page
 * load is a constructed value, and `deps.fetch` fails the test when a browser probe calls it.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 */

import { expect } from "vitest";
import type { CapturedResponse, PageLoad, PagePlan } from "../src/probe/browser";
import type { CruiseLine, HttpFacts, ProbeDeps, ProbeReport } from "../src/probe/report";
import { NO_RESPONSE } from "../src/probe/report";

export const FETCHED_AT = new Date("2026-11-29T17:20:00.000Z");

/** What Browser Rendering's Chrome says about itself, which the probe leaves as it is. */
export const HEADLESS_USER_AGENT =
  "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/141.0.0.0 Safari/537.36";

/** A query like Celebrity's page's own: it asks for `cruiseSearch` and every field the reader needs. */
export const CELEBRITY_PAGE_QUERY =
  "query CruiseSearch($filters: String, $pagination: CruiseSearchPagination) { cruiseSearch(filters: $filters, pagination: $pagination) { results { cruises { masterSailing { itinerary { name code sailingNights ship { code } } } sailings { startDate } } total } } }";

export const HTML_TYPE = "text/html; charset=utf-8";
export const JSON_TYPE = "application/json; charset=utf-8";

/** The HTTP facts of a top-level document that answered 200. */
export function documentHttp(overrides: Partial<HttpFacts> = {}): HttpFacts {
  return {
    status: 200,
    server: "AkamaiNetStorage",
    contentType: HTML_TYPE,
    cacheStatus: null,
    age: null,
    ...overrides,
  };
}

/** A constructed page load of `url`: a 200 document, nothing captured, no error. */
export function pageLoad(url: string, overrides: Partial<PageLoad> = {}): PageLoad {
  return {
    url,
    finalUrl: url,
    document: documentHttp(),
    title: "Cruise search",
    text: "A page of cruise search results.",
    captured: [],
    webdriver: true,
    userAgent: HEADLESS_USER_AGENT,
    error: null,
    ...overrides,
  };
}

/** A page load that failed before the browser answered anything. */
export function failedLoad(
  url: string,
  stage: "launch" | "navigate" | "wait",
  message: string,
  overrides: Partial<PageLoad> = {},
): PageLoad {
  return pageLoad(url, {
    finalUrl: null,
    document: NO_RESPONSE,
    title: null,
    text: "",
    webdriver: null,
    userAgent: null,
    error: { stage, message },
    ...overrides,
  });
}

/** One captured response, with the fields a test does not care about filled in. */
export function capturedResponse(
  url: string,
  body: string | null,
  overrides: Partial<CapturedResponse> = {},
): CapturedResponse {
  return {
    url,
    method: "GET",
    requestBody: null,
    http: {
      status: 200,
      server: "istio-envoy",
      contentType: JSON_TYPE,
      cacheStatus: null,
      age: null,
    },
    headers: {},
    body,
    ...overrides,
  };
}

/** A `loadPage` for a plain-fetch test, which MUST NOT start a browser: it fails the test. */
export function noLoadPage(): Promise<PageLoad> {
  return Promise.reject(new Error("A plain-fetch probe MUST NOT load a page in a browser"));
}

/**
 * An `Env` for a test: the probe key as given (unset when omitted) and a `BROWSER` binding that
 * fails when used, since every browser test gives the probe a fake `loadPage` instead.
 */
export function testEnv(probeKey?: string): Env {
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- A fake binding that has only `fetch`, which fails when used.
  const browser = {
    fetch: () => Promise.reject(new Error("A test MUST NOT use the Browser Rendering binding")),
  } as unknown as BrowserRun;
  return probeKey === undefined ? { BROWSER: browser } : { BROWSER: browser, PROBE_KEY: probeKey };
}

export interface BrowserDeps extends ProbeDeps {
  /** The plans `loadPage` was called with, in order. */
  readonly plans: PagePlan[];
  /** The URLs `fetch` was called with: a browser probe MUST leave this empty. */
  readonly fetched: string[];
}

/** Deps whose `loadPage` answers `load` and whose `fetch` records any call and answers 599. */
export function browserDeps(load: PageLoad, now: () => Date = () => FETCHED_AT): BrowserDeps {
  const plans: PagePlan[] = [];
  const fetched: string[] = [];
  return {
    plans,
    fetched,
    fetch: (input) => {
      fetched.push(input);
      return Promise.resolve(new Response("No network in tests", { status: 599 }));
    },
    loadPage: (plan) => {
      plans.push(plan);
      return Promise.resolve(load);
    },
    now,
  };
}

/** What every browser report holds, whatever the outcome (the contract's "What every browser report holds"). */
export function expectBrowserReport(
  report: ProbeReport,
  load: PageLoad,
  line: CruiseLine,
  searchUrl: string,
): void {
  expect(report.line).toBe(line);
  expect(report.method).toBe("browser_rendering");
  expect(report.searchUrl).toBe(searchUrl);
  expect(report.fetchedAt).toBe(FETCHED_AT.toISOString());
  expect(report.browser).toEqual({
    finalUrl: load.finalUrl,
    title: load.title,
    webdriver: load.webdriver,
    userAgent: load.userAgent,
    watchedResponses: load.captured.length,
  });
  expect(report.subrequests).toEqual([]);
  expect(
    report.notes.some((note) => /disguis/iu.test(note) && /user-agent/iu.test(note)),
    "A note says the browser was not disguised",
  ).toBe(true);
  expect(report.detail).toMatch(/^[A-Z0-9]/u);
  if (report.outcome === "read") {
    expect(report.reason).toBeNull();
  } else {
    expect(report.reason).not.toBeNull();
    expect(report.detail).not.toBe("");
    expect(report.results).toBeNull();
  }
  // A report is sent as JSON and MUST survive the trip.
  expect(JSON.parse(JSON.stringify(report))).toStrictEqual(report);
}
