/**
 * Celebrity's probe (E0.1-T02-S02), with no network: every response is a recorded or constructed
 * one from test/fixtures/celebrity/ (its README says which is which).
 *
 * RFC 2119 keywords; the capitals are load-bearing. A response MUST be a read only when the probe
 * recognised the search's results, and a 200 alone MUST NOT count as one (D9).
 */

import { describe, expect, it } from "vitest";
import { handle } from "../src/index";
import {
  CELEBRITY_GRAPH_URL,
  CELEBRITY_REQUEST_HEADERS,
  CELEBRITY_SEARCH_URL,
  celebrityFilterString,
  celebritySearchBody,
  probeCelebrity,
  readCelebrityResponse,
} from "../src/probe/celebrity";
import type { FailureReason, ProbeDeps, ProbeReport } from "../src/probe/report";
import { noLoadPage, testEnv } from "./browser-page";
import accessDeniedPage from "./fixtures/celebrity/constructed-akamai-access-denied.html?raw";
import serverErrorPage from "./fixtures/celebrity/constructed-server-error.html?raw";
import maintenancePage from "./fixtures/celebrity/constructed-under-maintenance.html?raw";
import recordedBody from "./fixtures/celebrity/recorded-graph-response.json?raw";

const FILTERS = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";
const FETCHED_AT = new Date("2026-11-29T16:30:00.000Z");
const JSON_TYPE = "application/json; charset=utf-8";
const HTML_TYPE = "text/html; charset=utf-8";

/** The HTTP facts of the recorded response, from Celebrity's search API at 11:01am EST. */
const RECORDED_HTTP = {
  status: 200,
  server: "istio-envoy",
  contentType: JSON_TYPE,
  cacheStatus: null,
  age: null,
};
const NO_HTTP = { status: null, server: null, contentType: null, cacheStatus: null, age: null };

// A response body as data, so a constructed variant is the recorded response with one change.
type Json = null | boolean | number | string | Json[] | JsonObject;
// An interface is what lets this type refer to itself, which a Record alias cannot.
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

function cruiseAt(root: JsonObject, index: number): JsonObject {
  return obj(arr(resultsOf(root).cruises)[index]);
}

function itineraryAt(root: JsonObject, index: number): JsonObject {
  return obj(obj(cruiseAt(root, index).masterSailing).itinerary);
}

function sailingAt(root: JsonObject, index: number): JsonObject {
  return obj(arr(cruiseAt(root, index).sailings)[0]);
}

/** Moves a cruise's one sailing to the given dates. */
function moveSailing(root: JsonObject, index: number, start: string, end: string): void {
  const sailing = sailingAt(root, index);
  sailing.sailDate = start;
  sailing.startDate = start;
  sailing.endDate = end;
}

/** The recorded response with `edit` applied, as the JSON text a response would carry. */
function constructed(edit: (root: JsonObject) => void): string {
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- The recorded response is JSON text.
  const root = obj(JSON.parse(recordedBody) as Json);
  edit(root);
  return JSON.stringify(root);
}

/** A response with a body and the headers Celebrity's search API answered with, unless changed. */
function respond(
  body: string,
  { status = 200, server = "istio-envoy", contentType = JSON_TYPE } = {},
): Response {
  const headers = new Headers({ "content-type": contentType, server });
  return new Response(status === 204 ? null : body, { status, headers });
}

function expectFailed(report: ProbeReport, reason: FailureReason): void {
  expect(report.outcome).toBe("failed");
  expect(report.reason).toBe(reason);
  expect(report.detail).not.toBe("");
  expect(report.results).toBeNull();
  expect(report.subrequests).toEqual([]);
  expect(report.browser).toBeNull();
}

function capital(text: string): string {
  return `${text.slice(0, 1).toUpperCase()}${text.slice(1)}`;
}

describe("The search", () => {
  it("Is Terry's example search, answered by the shared graph endpoint", () => {
    expect(CELEBRITY_SEARCH_URL).toBe(
      "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD",
    );
    expect(CELEBRITY_GRAPH_URL).toBe("https://www.celebritycruises.com/cruises/graph");
  });

  it("Takes the filter string from the search's own search= value", () => {
    expect(celebrityFilterString(CELEBRITY_SEARCH_URL)).toBe(FILTERS);
    expect(
      celebrityFilterString(
        "https://www.celebritycruises.com/cruises?search=nights:3~5|visiting:EUROP&sort=by:NIGHTS|order:DESC",
      ),
    ).toBe("nights:3~5|visiting:EUROP");
  });

  it("Puts the filter string in the request's variables, beside a query and a pagination", () => {
    const body = celebritySearchBody(FILTERS);
    expect(body.variables.filters).toBe(FILTERS);
    expect(body.query).toContain("cruiseSearch");
    expect(Number.isInteger(body.variables.pagination.count)).toBe(true);
    expect(body.variables.pagination.count).toBeGreaterThanOrEqual(6);
    expect(body.variables.pagination.skip).toBe(0);
  });

  it("Sends the headers a browser would, and Brand C, with no cookie or key", () => {
    const headers = new Headers(CELEBRITY_REQUEST_HEADERS);
    expect(headers.get("user-agent")).toMatch(/^Mozilla\/5\.0 .*Chrome\//u);
    expect(headers.get("user-agent")).not.toMatch(/curl|HeadlessChrome|workers/iu);
    expect(headers.get("brand")).toBe("C");
    expect(headers.get("content-type")).toBe("application/json");
    expect(headers.get("accept")).not.toBeNull();
    expect(headers.has("cookie")).toBe(false);
    expect(headers.has("authorization")).toBe(false);
  });
});

describe("Reading the recorded response", () => {
  it("Reads the 6 itineraries the search has", async () => {
    const report = await readCelebrityResponse(respond(recordedBody), FETCHED_AT);
    expect(report.outcome).toBe("read");
    expect(report.reason).toBeNull();
    expect(report.line).toBe("celebrity");
    expect(report.method).toBe("plain_fetch");
    expect(report.browser).toBeNull();
    expect(report.searchUrl).toBe(CELEBRITY_SEARCH_URL);
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
    expect(report.fetchedAt).toBe("2026-11-29T16:30:00.000Z");
    expect(report.http).toEqual(RECORDED_HTTP);
    expect(report.detail).not.toBe("");
    expect(report.count).toEqual({ value: 6, unit: "itineraries" });
    expect(report.subrequests).toEqual([]);
    expect(report.notes.some((note) => note.includes("visiting"))).toBe(true);
    expect(report.notes.some((note) => note.includes("country or currency"))).toBe(true);
  });

  it("Counts 3 on Celebrity Eclipse and 3 on Celebrity Ascent, named", async () => {
    const report = await readCelebrityResponse(respond(recordedBody), FETCHED_AT);
    const perShip = [...(report.perShip ?? [])].toSorted((a, b) => a.ship.localeCompare(b.ship));
    expect(perShip).toEqual([
      { ship: "Celebrity Ascent", shipCode: "AT", count: 3 },
      { ship: "Celebrity Eclipse", shipCode: "EC", count: 3 },
    ]);
  });

  it("Lists the 6 sailings by ship, departure date, code and name", async () => {
    const report = await readCelebrityResponse(respond(recordedBody), FETCHED_AT);
    const results = [...(report.results ?? [])].toSorted((a, b) =>
      (a.itineraryCode ?? "").localeCompare(b.itineraryCode ?? ""),
    );
    expect(results).toEqual([
      {
        ship: "Celebrity Ascent",
        departureDate: "2028-01-14",
        itineraryCode: "AT10D099",
        title: "Ultimate Southern Caribbean",
      },
      {
        ship: "Celebrity Ascent",
        departureDate: "2028-01-03",
        itineraryCode: "AT11C026",
        title: "Panama Canal & Southern Caribbean",
      },
      {
        ship: "Celebrity Ascent",
        departureDate: "2028-01-24",
        itineraryCode: "AT11D098",
        title: "Best of Southern Caribbean",
      },
      {
        ship: "Celebrity Eclipse",
        departureDate: "2028-01-29",
        itineraryCode: "EC09D138",
        title: "Best of Southern Caribbean",
      },
      {
        ship: "Celebrity Eclipse",
        departureDate: "2028-01-05",
        itineraryCode: "EC12D058",
        title: "Ultimate Southern Caribbean",
      },
      {
        // D5's example sailing.
        ship: "Celebrity Eclipse",
        departureDate: "2028-01-17",
        itineraryCode: "EC12D059",
        title: "Ultimate Southern Caribbean",
      },
    ]);
  });

  it("Reads the results beside an empty GraphQL errors list, as constructed", async () => {
    const body = constructed((root) => {
      root.errors = [];
    });
    const report = await readCelebrityResponse(respond(body), FETCHED_AT);
    expect(report.outcome).toBe("read");
  });

  it("Takes its time from the argument, not from the clock", async () => {
    const report = await readCelebrityResponse(
      respond(recordedBody),
      new Date("2031-02-03T04:05:06.789Z"),
    );
    expect(report.fetchedAt).toBe("2031-02-03T04:05:06.789Z");
  });

  it("Reads a ship that is another of Celebrity's, by its code, as constructed", async () => {
    const body = constructed((root) => {
      itineraryAt(root, 0).ship = { code: "EQ" };
    });
    const report = await readCelebrityResponse(respond(body), FETCHED_AT);
    expect(report.outcome).toBe("read");
    expect(report.perShip?.find((ship) => ship.shipCode === "EQ")).toEqual({
      ship: "Celebrity Equinox",
      shipCode: "EQ",
      count: 1,
    });
    expect(report.perShip?.find((ship) => ship.shipCode === "EC")?.count).toBe(2);
  });
});

/** A failure, and what the report allows for its count and its per-ship counts. */
interface FailureCase {
  readonly label: string;
  readonly response: () => Response;
  readonly reason: FailureReason;
  readonly http: {
    status: number;
    server: string | null;
    contentType: string | null;
    cacheStatus: null;
    age: null;
  };
  /** A count would be another search's or none, so it MUST be null unless the case says. */
  readonly count?: "null" | "null_or_zero" | "any";
}

/** Cases that answer one reason from a list of constructed bodies. */
function bodies(
  reason: FailureReason,
  prefix: string,
  list: readonly (readonly [string, string])[],
): FailureCase[] {
  return list.map(([label, body]) => ({
    label: capital(`${prefix}${label}`),
    response: () => respond(body),
    reason,
    http: RECORDED_HTTP,
  }));
}

function totalOf(total: number, cruises?: Json[]): string {
  return constructed((root) => {
    resultsOf(root).total = total;
    if (cruises !== undefined) {
      resultsOf(root).cruises = cruises;
    }
  });
}

const FAILURES: readonly FailureCase[] = [
  // The status says no.
  ...[401, 403, 429].map((status): FailureCase => ({
    label: `A ${String(status)} from Akamai`,
    response: () =>
      respond(accessDeniedPage, { status, server: "AkamaiGHost", contentType: HTML_TYPE }),
    reason: "refused",
    http: { status, server: "AkamaiGHost", contentType: HTML_TYPE, cacheStatus: null, age: null },
  })),
  ...[
    [500, serverErrorPage, HTML_TYPE],
    [502, "Bad gateway", "text/plain"],
    [404, "{}", JSON_TYPE],
    [503, "{}", JSON_TYPE],
    [302, "", HTML_TYPE],
    [204, "", JSON_TYPE],
  ].map(([status, body, contentType]): FailureCase => ({
    label: `A ${String(status)}`,
    response: () =>
      respond(String(body), { status: Number(status), contentType: String(contentType) }),
    reason: "http_status",
    http: {
      status: Number(status),
      server: "istio-envoy",
      contentType: String(contentType),
      cacheStatus: null,
      age: null,
    },
  })),
  // A 200 that is not the search.
  {
    label: "A 200 Under Maintenance page",
    response: () =>
      respond(maintenancePage, { server: "AkamaiNetStorage", contentType: HTML_TYPE }),
    reason: "maintenance_page",
    http: {
      status: 200,
      server: "AkamaiNetStorage",
      contentType: HTML_TYPE,
      cacheStatus: null,
      age: null,
    },
  },
  ...bodies("not_json", "", [
    [
      "a 200 HTML page",
      "<!DOCTYPE html><html><head><title>Find cruises</title></head><body></body></html>",
    ],
    ["a 200 with an empty body", ""],
    ["a 200 with a cut-off JSON body", recordedBody.slice(0, 200)],
    ["a 200 with text", "OK"],
  ]),
  // JSON that is not the search's results.
  ...bodies("unexpected_shape", "", [
    [
      "a GraphQL errors array and no data",
      JSON.stringify({ errors: [{ message: "Bad" }], data: null }),
    ],
    [
      "a GraphQL errors array beside the results",
      constructed((root) => {
        root.errors = [{ message: "Partial failure" }];
      }),
    ],
    [
      "a GraphQL errors entry that is not a list, beside the results",
      constructed((root) => {
        root.errors = { message: "Partial failure" };
      }),
    ],
    ["a body that is a list", "[]"],
    ["a body that is null", "null"],
    ["a body that is a number", "42"],
    ["an empty object", "{}"],
    ["no cruiseSearch", JSON.stringify({ data: {} })],
    ["a null cruiseSearch", JSON.stringify({ data: { cruiseSearch: null } })],
    [
      "no results",
      constructed((root) => {
        delete obj(obj(root.data).cruiseSearch).results;
      }),
    ],
    [
      "no cruises",
      constructed((root) => {
        delete resultsOf(root).cruises;
      }),
    ],
    [
      "cruises that is not a list",
      constructed((root) => {
        resultsOf(root).cruises = { EC: 3 };
      }),
    ],
    [
      "no total",
      constructed((root) => {
        delete resultsOf(root).total;
      }),
    ],
    ["a total that is a string", totalOf(6).replace('"total":6', '"total":"6"')],
    [
      "a cruise with no masterSailing",
      constructed((root) => {
        delete cruiseAt(root, 2).masterSailing;
      }),
    ],
    [
      "a cruise with no itinerary code",
      constructed((root) => {
        delete itineraryAt(root, 1).code;
      }),
    ],
    [
      "a cruise with no ship",
      constructed((root) => {
        delete itineraryAt(root, 3).ship;
      }),
    ],
    [
      "a cruise whose ship code is not a string",
      constructed((root) => {
        itineraryAt(root, 3).ship = { code: 7 };
      }),
    ],
    [
      "a cruise whose sailingNights is not a number",
      constructed((root) => {
        itineraryAt(root, 0).sailingNights = "9";
      }),
    ],
    [
      "a cruise with no sailings",
      constructed((root) => {
        delete cruiseAt(root, 4).sailings;
      }),
    ],
    [
      "a cruise with an empty sailings list",
      constructed((root) => {
        cruiseAt(root, 4).sailings = [];
      }),
    ],
    [
      "a sailing with no startDate",
      constructed((root) => {
        delete sailingAt(root, 5).startDate;
      }),
    ],
    [
      "a sailing whose startDate is not a date",
      constructed((root) => {
        sailingAt(root, 5).startDate = "January";
      }),
    ],
  ]),
  // Another line's results: the endpoint answers for Royal Caribbean without `Brand: C`.
  ...bodies("unexpected_shape", "A response with ", [
    [
      "every ship code Royal Caribbean's",
      constructed((root) => {
        for (let index = 0; index < 6; index += 1) {
          itineraryAt(root, index).ship = { code: index % 2 === 0 ? "OA" : "WN" };
        }
      }),
    ],
    [
      "one ship code that is not Celebrity's",
      constructed((root) => {
        itineraryAt(root, 2).ship = { code: "WN" };
      }),
    ],
  ]),
  // Results that are not this search's.
  ...bodies("filters_not_echoed", "A sailing with ", [
    [
      "a startDate after January 2028",
      constructed((root) => {
        moveSailing(root, 0, "2028-02-12", "2028-02-21");
      }),
    ],
    [
      "a startDate before January 2028",
      constructed((root) => {
        moveSailing(root, 1, "2027-12-31", "2028-01-12");
      }),
    ],
    [
      "a second sailing outside January 2028",
      constructed((root) => {
        cruiseAt(root, 2).sailings = [
          sailingAt(root, 2),
          { sailDate: "2028-03-04", startDate: "2028-03-04", endDate: "2028-03-16" },
        ];
      }),
    ],
    [
      "7 sailingNights",
      constructed((root) => {
        itineraryAt(root, 3).sailingNights = 7;
      }),
    ],
    [
      "8 sailingNights",
      constructed((root) => {
        itineraryAt(root, 4).sailingNights = 8;
      }),
    ],
  ]),
  // Fewer results than the total, or none.
  ...[
    ["A total of 7 over 6 cruises", totalOf(7)],
    ["A total of 24 over 6 cruises", totalOf(24)],
    ["A total of 6 over no cruises", totalOf(6, [])],
  ].map(([label, body]): FailureCase => ({
    label: String(label),
    response: () => respond(String(body)),
    reason: "incomplete",
    http: RECORDED_HTTP,
    count: "any",
  })),
  {
    label: "A total of 0 over no cruises",
    response: () => respond(totalOf(0, [])),
    reason: "empty_unconfirmed",
    http: RECORDED_HTTP,
    count: "null_or_zero",
  },
];

describe("Failures", () => {
  it.each(FAILURES)("Fails $label as $reason", async ({ response, reason, http, count }) => {
    const report = await readCelebrityResponse(response(), FETCHED_AT);
    expectFailed(report, reason);
    expect(report.line).toBe("celebrity");
    expect(report.searchUrl).toBe(CELEBRITY_SEARCH_URL);
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
    expect(report.fetchedAt).toBe("2026-11-29T16:30:00.000Z");
    expect(report.http).toEqual(http);

    // oxlint-disable vitest/no-conditional-expect -- each case of this test table asserts its own expected count.
    switch (count ?? "null") {
      case "null":
        expect(report.count).toBeNull();
        expect(report.perShip).toBeNull();
        break;
      case "null_or_zero":
        expect(report.count === null || report.count.value === 0).toBe(true);
        expect(report.perShip === null || report.perShip.length === 0).toBe(true);
        break;
      case "any":
        break;
    }
    // oxlint-enable vitest/no-conditional-expect
  });

  it("Never reads a 200 alone", async () => {
    const twoHundreds = FAILURES.filter((candidate) => candidate.http.status === 200);
    expect(twoHundreds.length).toBeGreaterThan(10);
    for (const failure of twoHundreds) {
      const report = await readCelebrityResponse(failure.response(), FETCHED_AT);
      expect(report.outcome, failure.label).toBe("failed");
      expect(report.reason, failure.label).not.toBeNull();
    }
  });

  it("Reads nothing from a refusal that carries the recorded body", async () => {
    const report = await readCelebrityResponse(
      respond(recordedBody, { status: 403, server: "AkamaiGHost" }),
      FETCHED_AT,
    );
    expectFailed(report, "refused");
  });

  it("Does not take the maintenance page for a search with no results", async () => {
    const report = await readCelebrityResponse(
      respond(maintenancePage, { server: "AkamaiNetStorage", contentType: HTML_TYPE }),
      FETCHED_AT,
    );
    expect(report.reason).not.toBe("empty_unconfirmed");
    expect(report.count).toBeNull();
  });
});

interface Call {
  input: string;
  init: RequestInit | undefined;
}

/** Deps that record each call and answer with `answer`; no test reaches a cruise line. */
function recording(
  answer: () => Response | Promise<Response>,
  now = new Date("2026-11-29T17:45:00.000Z"),
): ProbeDeps & { calls: Call[] } {
  const calls: Call[] = [];
  return {
    calls,
    fetch: (input, init) => {
      calls.push({ input, init });
      return Promise.resolve(answer());
    },
    loadPage: noLoadPage,
    now: () => now,
  };
}

describe("probeCelebrity", () => {
  it("Passes cache no-store and sends Cache-Control no-cache on its one request", async () => {
    const deps = recording(() => respond(recordedBody));
    await probeCelebrity(deps);

    expect(deps.calls).toHaveLength(1);
    const [call] = deps.calls;
    expect(call?.init?.cache).toBe("no-store");
    expect(new Headers(call?.init?.headers).get("cache-control")).toBe("no-cache");
    expect(call?.init?.redirect).toBe("manual");
  });

  it("Posts the search to the graph endpoint once, with the browser headers and Brand C", async () => {
    const deps = recording(() => respond(recordedBody));
    await probeCelebrity(deps);

    expect(deps.calls).toHaveLength(1);
    const [call] = deps.calls;
    expect(call?.input).toBe(CELEBRITY_GRAPH_URL);
    expect(call?.init?.method).toBe("POST");

    const sent = new Headers(call?.init?.headers);
    new Headers(CELEBRITY_REQUEST_HEADERS).forEach((value, name) => {
      expect(sent.get(name), name).toBe(value);
    });
    expect(sent.get("user-agent")).toMatch(/^Mozilla\/5\.0 .*Chrome\//u);
    expect(sent.get("brand")).toBe("C");
    expect(sent.get("content-type")).toBe("application/json");
    expect(sent.has("cookie")).toBe(false);
    expect(sent.has("authorization")).toBe(false);
    // A timeout, so a stalled request ends in a report rather than holding the route open.
    expect(call?.init?.signal).toBeInstanceOf(AbortSignal);
    // A redirect is reported by its status, never followed into a second request.
    expect(call?.init?.redirect).toBe("manual");
  });

  it("Sends a JSON body whose filters are the search's own", async () => {
    const deps = recording(() => respond(recordedBody));
    await probeCelebrity(deps);

    const body = deps.calls[0]?.init?.body;
    if (typeof body !== "string") {
      throw new TypeError("The body is not a string");
    }
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- The body the probe sent is the JSON of celebritySearchBody.
    const sent = JSON.parse(body) as ReturnType<typeof celebritySearchBody>;
    expect(sent.variables.filters).toBe(FILTERS);
    expect(sent.query).toContain("cruiseSearch");
    expect(sent).toEqual(celebritySearchBody(celebrityFilterString(CELEBRITY_SEARCH_URL)));
  });

  it("Reads the recorded response, with the time from deps.now", async () => {
    const deps = recording(() => respond(recordedBody), new Date("2027-05-06T07:08:09.000Z"));
    const report = await probeCelebrity(deps);
    expect(report.outcome).toBe("read");
    expect(report.fetchedAt).toBe("2027-05-06T07:08:09.000Z");
    expect(report.count).toEqual({ value: 6, unit: "itineraries" });
    expect(report.searchUrl).toBe(CELEBRITY_SEARCH_URL);
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
  });

  it.each([
    ["a 403", () => respond(accessDeniedPage, { status: 403, server: "AkamaiGHost" })],
    ["a 429", () => respond("Slow down", { status: 429 })],
    ["a 500", () => respond(serverErrorPage, { status: 500 })],
    ["a maintenance page", () => respond(maintenancePage, { contentType: HTML_TYPE })],
    ["a partial result", () => respond(totalOf(24))],
  ])("Makes no second request after %s", async (_label, answer) => {
    const deps = recording(answer);
    const report = await probeCelebrity(deps);
    expect(report.outcome).toBe("failed");
    expect(deps.calls).toHaveLength(1);
  });

  it("Answers unreachable, with no HTTP facts, when the fetch rejects", async () => {
    const deps = recording(() => Promise.reject(new Error("Connection reset")));
    const report = await probeCelebrity(deps);
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_HTTP);
    expect(report.count).toBeNull();
    expect(report.perShip).toBeNull();
    expect(report.fetchedAt).toBe("2026-11-29T17:45:00.000Z");
    expect(report.requestUrl).toBe(CELEBRITY_GRAPH_URL);
    expect(deps.calls).toHaveLength(1);
  });

  it("Answers unreachable when the fetch throws before it returns a promise", async () => {
    let calls = 0;
    const report = await probeCelebrity({
      fetch: () => {
        calls += 1;
        throw new TypeError("Network connection lost");
      },
      loadPage: noLoadPage,
      now: () => new Date("2026-11-29T18:00:00.000Z"),
    });
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_HTTP);
    expect(report.fetchedAt).toBe("2026-11-29T18:00:00.000Z");
    expect(calls).toBe(1);
  });

  it("Answers unreachable when the request times out", async () => {
    const deps = recording(() =>
      Promise.reject(new DOMException("The operation was aborted due to timeout", "TimeoutError")),
    );
    const report = await probeCelebrity(deps);
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_HTTP);
    expect(report.detail).toContain("timeout");
    expect(deps.calls).toHaveLength(1);
  });

  it("Answers unreachable when the fetch rejects with something that is not an error", async () => {
    const report = await probeCelebrity({
      // oxlint-disable-next-line typescript/prefer-promise-reject-errors -- The test is about a rejection that is not an Error.
      fetch: () => Promise.reject("Timed out"),
      loadPage: noLoadPage,
      now: () => FETCHED_AT,
    });
    expectFailed(report, "unreachable");
    expect(report.http).toEqual(NO_HTTP);
  });
});

function request(headers: Record<string, string>): Request {
  return new Request("https://itinerarywatch.example/probe/celebrity", { headers });
}

describe("GET /probe/celebrity", () => {
  const KEY = "a-test-key-that-is-not-a-real-one";

  it("Answers 200 with the read report, from deps alone", async () => {
    const deps = recording(() => respond(recordedBody));
    const response = await handle(request({ authorization: `Bearer ${KEY}` }), testEnv(KEY), deps);

    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    const report = await response.json<ProbeReport>();
    expect(report.line).toBe("celebrity");
    expect(report.outcome).toBe("read");
    expect(report.reason).toBeNull();
    expect(report.fetchedAt).toBe("2026-11-29T17:45:00.000Z");
    expect(report.count).toEqual({ value: 6, unit: "itineraries" });
    const perShip = report.perShip?.map((ship) => `${ship.shipCode ?? ""}:${String(ship.count)}`);
    expect(perShip?.toSorted()).toEqual(["AT:3", "EC:3"]);
    expect(report.results).toHaveLength(6);
    expect(JSON.stringify(report)).not.toContain(KEY);
    expect(deps.calls).toHaveLength(1);
    expect(deps.calls[0]?.input).toBe(CELEBRITY_GRAPH_URL);
  });

  it("Answers 200 with the failed report when Celebrity refuses", async () => {
    const deps = recording(() =>
      respond(accessDeniedPage, { status: 403, server: "AkamaiGHost", contentType: HTML_TYPE }),
    );
    const response = await handle(request({ authorization: `Bearer ${KEY}` }), testEnv(KEY), deps);

    expect(response.status).toBe(200);
    const report = await response.json<ProbeReport>();
    expect(report.outcome).toBe("failed");
    expect(report.reason).toBe("refused");
    expect(report.http.status).toBe(403);
    expect(deps.calls).toHaveLength(1);
  });

  it("Calls no cruise line when the key is missing", async () => {
    const deps = recording(() => respond(recordedBody));
    const response = await handle(request({}), testEnv(KEY), deps);
    expect(response.status).toBe(401);
    expect(deps.calls).toEqual([]);
  });
});

function redirect(status: number, location: string | null): Response {
  const headers = new Headers({ server: "AkamaiGHost" });
  if (location !== null) {
    headers.set("location", location);
  }
  return new Response(null, { status, headers });
}

describe("A redirect from Celebrity's API", () => {
  it("Names where its Location points, by scheme, host and path only, never its query", async () => {
    const report = await readCelebrityResponse(
      redirect(301, "https://www.celebritycruises.com/maintenance/index.html?auth=SECRET#x"),
      FETCHED_AT,
    );
    expectFailed(report, "http_status");
    expect(report.http.status).toBe(301);
    expect(report.detail).toContain(
      "Location header points to https://www.celebritycruises.com/maintenance/index.html, its query left out.",
    );
    expect(JSON.stringify(report)).not.toContain("SECRET");
  });

  it("Resolves a relative Location against the graph endpoint", async () => {
    const report = await readCelebrityResponse(redirect(302, "/cruises/graph/"), FETCHED_AT);
    expect(report.detail).toContain(
      "Location header points to https://www.celebritycruises.com/cruises/graph/.",
    );
  });

  it("Says when a redirect carried no Location header", async () => {
    const report = await readCelebrityResponse(redirect(307, null), FETCHED_AT);
    expectFailed(report, "http_status");
    expect(report.detail).toContain("It carried no Location header.");
  });

  it("Says nothing of a Location on a status that is not a redirect", async () => {
    const report = await readCelebrityResponse(
      new Response("{}", { status: 500, headers: { location: "https://example.com/" } }),
      FETCHED_AT,
    );
    expect(report.detail).not.toContain("Location");
  });
});
