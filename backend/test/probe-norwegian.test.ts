import { describe, expect, it } from "vitest";
import { handle } from "../src/index";
import {
  NORWEGIAN_REQUEST_HEADERS,
  NORWEGIAN_SEARCH_URL,
  norwegianSailingsUrl,
  norwegianSearchApiUrl,
  probeNorwegian,
} from "../src/probe/norwegian";
import type { ProbeDeps, ProbeReport } from "../src/probe/report";
import { noLoadPage, testEnv } from "./browser-page";
import status200Html from "./fixtures/norwegian/constructed-200-html.html?raw";
import status500Html from "./fixtures/norwegian/constructed-500.html?raw";
import akamai403 from "./fixtures/norwegian/constructed-akamai-403.html?raw";
import dawnSailings from "./fixtures/norwegian/constructed-sailings-DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX.json";
import pearl2Sailings from "./fixtures/norwegian/constructed-sailings-PEARL12PHLPHIBGISLUANUSJUPOPPHL.json";
import echoMismatch from "./fixtures/norwegian/constructed-search-echo-mismatch.json";
import emptySearch from "./fixtures/norwegian/constructed-search-empty.json";
import incompleteSearch from "./fixtures/norwegian/constructed-search-incomplete.json";
import noTotalSearch from "./fixtures/norwegian/constructed-search-no-total.json";
import recordedSailingsMeta from "./fixtures/norwegian/recorded-sailings.meta.json";
import pearl1Sailings from "./fixtures/norwegian/recorded-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json";
import recordedSearch from "./fixtures/norwegian/recorded-search.json";
import recordedSearchMeta from "./fixtures/norwegian/recorded-search.meta.json";

// The fixtures are in backend/test/fixtures/norwegian, whose README says which responses were
// recorded and which were constructed. No test here reaches the network: every response comes
// from a fake `fetch`.

const BASE = "https://itinerarywatch.example";
const KEY = "a-test-key-that-is-not-a-real-one";
const NOW = new Date("2026-11-29T15:54:13.000Z");

const SEARCH_API_URL =
  "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0";

const [PEARL1, PEARL2, DAWN1] = recordedSearch.itineraries;
if (PEARL1 === undefined || PEARL2 === undefined || DAWN1 === undefined) {
  throw new Error("The recorded search holds fewer than 3 itineraries");
}
const FIRST_THREE = [PEARL1, PEARL2, DAWN1];

function sailingsUrl(code: string): string {
  return `https://www.ncl.com/api/vacations/sailings/${code}?dates=Jan-2028`;
}

const SAILINGS_URLS = FIRST_THREE.map((itinerary) => sailingsUrl(itinerary.code));

/** What the recorded search has per ship, counted from the capture. */
const PER_SHIP: readonly (readonly [string, number])[] = [
  ["Norwegian Bliss", 3],
  ["Norwegian Dawn", 3],
  ["Norwegian Gem", 1],
  ["Norwegian Jewel", 1],
  ["Norwegian Joy", 2],
  ["Norwegian Pearl", 3],
];

const JSON_HEADERS = { "content-type": "application/json", server: "istio-envoy" };
const HTML_HEADERS = { "content-type": "text/html", server: "AkamaiGHost" };

type Reply = Response | Error;
type Routes = Readonly<Record<string, () => Reply>>;

interface Call {
  readonly url: string;
  readonly init: RequestInit | undefined;
}

interface FakeDeps extends ProbeDeps {
  readonly calls: Call[];
  /** The most requests that were in flight at once. */
  readonly maxInFlight: () => number;
}

/** Deps whose fetch answers from `routes` by URL and records each call. */
function fakeDeps(routes: Routes, now: () => Date = () => NOW): FakeDeps {
  const calls: Call[] = [];
  let inFlight = 0;
  let maxInFlight = 0;
  return {
    calls,
    maxInFlight: () => maxInFlight,
    fetch: async (input, init) => {
      calls.push({ url: input, init });
      inFlight += 1;
      maxInFlight = Math.max(maxInFlight, inFlight);
      try {
        await Promise.resolve();
        const make = Object.hasOwn(routes, input) ? routes[input] : undefined;
        if (make === undefined) {
          return new Response("No route for this URL in the test", { status: 599 });
        }
        const made = make();
        if (made instanceof Error) {
          throw made;
        }
        return made;
      } finally {
        inFlight -= 1;
      }
    },
    loadPage: noLoadPage,
    now,
  };
}

function reply(status: number, body: unknown, headers: Record<string, string>): () => Response {
  return () =>
    new Response(typeof body === "string" ? body : JSON.stringify(body), { status, headers });
}

/** The search as the site answered it. */
function recordedSearchReply(body: unknown = recordedSearch): () => Response {
  return reply(recordedSearchMeta.status, body, recordedSearchMeta.headers);
}

function recordedSailingsReply(body: unknown): () => Response {
  return reply(recordedSailingsMeta.status, body, recordedSailingsMeta.headers);
}

/** Routes for the recorded search and its first 3 itineraries' sailings. */
function recordedRoutes(overrides: Routes = {}): Routes {
  return {
    [SEARCH_API_URL]: recordedSearchReply(),
    [SAILINGS_URLS[0] ?? ""]: recordedSailingsReply(pearl1Sailings),
    [SAILINGS_URLS[1] ?? ""]: recordedSailingsReply(pearl2Sailings),
    [SAILINGS_URLS[2] ?? ""]: recordedSailingsReply(dawnSailings),
    ...overrides,
  };
}

/** Routes for a search that answers `search` and, if asked, the first 3 sailings as recorded. */
function searchOnly(search: () => Reply): Routes {
  return recordedRoutes({ [SEARCH_API_URL]: search });
}

type FilterParam = "destinations" | "dates" | "durations" | "sort";

/** The recorded search with exactly the options in `selected` marked selected for `param`. */
function withSelected(param: FilterParam, selected: readonly string[]): typeof recordedSearch {
  const body = structuredClone(recordedSearch);
  for (const option of body.filters[param].options) {
    option.isSelected = selected.includes(option.code);
  }
  return body;
}

/** The recorded search cut to its first `n` itineraries, with `total` to match. */
function firstItineraries(n: number): typeof recordedSearch {
  const body = structuredClone(recordedSearch);
  body.itineraries = body.itineraries.slice(0, n);
  body.total = n;
  return body;
}

function requestHeaders(call: Call | undefined): Headers {
  return new Headers(call?.init?.headers);
}

function expectBrowserLikeHeaders(calls: readonly Call[]): void {
  for (const call of calls) {
    const headers = requestHeaders(call);
    expect(headers.get("user-agent"), call.url).toMatch(/^Mozilla\/5\.0 .*Chrome\/\d+/u);
    expect(headers.get("accept"), call.url).toBe("application/json, text/plain, */*");
    expect(headers.get("cookie"), call.url).toBe("ak_country=USA");
    // Following a redirect would be another request to the site, so none is followed.
    expect(call.init?.redirect, call.url).toBe("manual");
  }
}

const NO_HTTP = { status: null, server: null, contentType: null, cacheStatus: null, age: null };

describe("The Norwegian search URL and its helpers", () => {
  it("Names the search for Terry's trip in the form the site's own page rewrites it to", () => {
    expect(NORWEGIAN_SEARCH_URL).toBe(
      "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc",
    );
  });

  it("Turns the page's search URL into the search API's URL with the filter config and one page of 12", () => {
    expect(norwegianSearchApiUrl(NORWEGIAN_SEARCH_URL)).toBe(SEARCH_API_URL);
  });

  it("Carries the page's own parameters over to the API unchanged", () => {
    const url = new URL(
      norwegianSearchApiUrl(
        "https://www.ncl.com/vacations?destinations=ALASKA&dates=Jul-2028&durations=5-8&sort=price_asc",
      ),
    );
    expect(url.origin + url.pathname).toBe("https://www.ncl.com/api/v2/vacations/search");
    expect(Object.fromEntries(url.searchParams)).toEqual({
      destinations: "ALASKA",
      dates: "Jul-2028",
      durations: "5-8",
      sort: "price_asc",
      filterConfig: "search-filters-configuration",
      limit: "12",
      offset: "0",
    });
  });

  it("Builds the sailings URL with the month the search asked for", () => {
    expect(norwegianSailingsUrl("GEM9MIANPICBRORJWILFMHMIA", "Jan-2028")).toBe(
      "https://www.ncl.com/api/vacations/sailings/GEM9MIANPICBRORJWILFMHMIA?dates=Jan-2028",
    );
  });

  it("Builds the sailings URL with no dates parameter when the search has no dates", () => {
    expect(norwegianSailingsUrl("GEM9MIANPICBRORJWILFMHMIA", null)).toBe(
      "https://www.ncl.com/api/vacations/sailings/GEM9MIANPICBRORJWILFMHMIA",
    );
  });

  it("Sends a browser-like User-Agent and asks for JSON", () => {
    const headers = new Headers(NORWEGIAN_REQUEST_HEADERS);
    expect(headers.get("user-agent")).toMatch(/^Mozilla\/5\.0 .*Chrome\/\d+/u);
    expect(headers.get("accept")).toBe("application/json, text/plain, */*");
  });

  it("Sends only the one cookie that asks for the US market", () => {
    const headers = new Headers(NORWEGIAN_REQUEST_HEADERS);
    expect(headers.get("cookie")).toBe("ak_country=USA");
    expect(headers.get("cookie")).not.toMatch(/Ncl_region/iu);
  });
});

describe("A read of the recorded search", () => {
  it("Reports 13 itineraries with the ship counts, market and HTTP facts of the capture", async () => {
    const deps = fakeDeps(recordedRoutes());
    const report = await probeNorwegian(deps);

    expect(report).toMatchObject({
      line: "norwegian",
      method: "plain_fetch",
      browser: null,
      searchUrl: NORWEGIAN_SEARCH_URL,
      requestUrl: SEARCH_API_URL,
      outcome: "read",
      reason: null,
      http: {
        status: 200,
        server: "istio-envoy",
        contentType: "application/json",
        cacheStatus: null,
        age: null,
      },
      count: { value: 13, unit: "itineraries" },
      market: { country: "us", currency: "USD" },
    });
    expect(report.detail).toMatch(/^[A-Z0-9]/u);
    expect(
      report.perShip
        ?.map((entry) => [entry.ship, entry.count] as const)
        .toSorted(([a], [b]) => a.localeCompare(b)),
    ).toEqual(PER_SHIP);
    expect(report.perShip?.reduce((sum, entry) => sum + entry.count, 0)).toBe(13);
  });

  it("Takes the fetch time from deps.now", async () => {
    const at = new Date("2027-03-04T05:06:07.000Z");
    const report = await probeNorwegian(fakeDeps(recordedRoutes(), () => at));
    expect(report.fetchedAt).toBe("2027-03-04T05:06:07.000Z");
  });

  it("Takes the market's country from x-nclh-country and its currency from the first itinerary", async () => {
    const withCountry = await probeNorwegian(
      fakeDeps(
        recordedRoutes({
          [SEARCH_API_URL]: reply(200, recordedSearch, { ...JSON_HEADERS, "x-nclh-country": "ca" }),
        }),
      ),
    );
    expect(withCountry.market).toEqual({ country: "ca", currency: "USD" });

    const withoutCountry = await probeNorwegian(
      fakeDeps(recordedRoutes({ [SEARCH_API_URL]: reply(200, recordedSearch, JSON_HEADERS) })),
    );
    expect(withoutCountry.market).toEqual({ country: null, currency: "USD" });
  });

  it("Asks for the APIs at their un-prefixed paths, since a /us/en/ path was redirected under /uk/en/ (run 3)", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    expect(deps.calls).toHaveLength(4);
    for (const call of deps.calls) {
      expect(call.url).toMatch(/^https:\/\/www\.ncl\.com\/api\//u);
    }
  });

  it("Passes cache no-store and sends Cache-Control no-cache on every request", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    expect(deps.calls).toHaveLength(4);
    for (const call of deps.calls) {
      expect(call.init?.cache, call.url).toBe("no-store");
      expect(requestHeaders(call).get("cache-control"), call.url).toBe("no-cache");
      expect(call.init?.redirect, call.url).toBe("manual");
    }
  });

  it("Sends exactly the cookie ak_country=USA on every request, and no other cookie", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    expect(deps.calls).toHaveLength(4);
    for (const call of deps.calls) {
      expect(requestHeaders(call).get("cookie"), call.url).toBe("ak_country=USA");
    }
    expect(NORWEGIAN_REQUEST_HEADERS.Cookie).toBe("ak_country=USA");
  });

  it("Adds no market note for the US market and USD", async () => {
    const report = await probeNorwegian(
      fakeDeps(
        recordedRoutes({
          [SEARCH_API_URL]: reply(200, recordedSearch, { ...JSON_HEADERS, "x-nclh-country": "US" }),
        }),
      ),
    );
    expect(report.outcome).toBe("read");
    expect(report.notes.filter((note) => note.includes("not the US market"))).toEqual([]);
  });

  it("Adds no market note when the response names no country", async () => {
    const report = await probeNorwegian(fakeDeps(recordedRoutes()));
    expect(report.notes.filter((note) => note.includes("not the US market"))).toEqual([]);
  });

  it("Notes, without failing, a read whose x-nclh-country is not us", async () => {
    const report = await probeNorwegian(
      fakeDeps(
        recordedRoutes({
          [SEARCH_API_URL]: reply(200, recordedSearch, { ...JSON_HEADERS, "x-nclh-country": "gb" }),
        }),
      ),
    );
    expect(report.outcome).toBe("read");
    expect(report.reason).toBeNull();
    expect(report.notes).toContain(
      "The response names x-nclh-country gb, not the US market (us, USD) the search is for, so the results may be another market's.",
    );
  });

  it("Notes, without failing, a read whose currency is not USD", async () => {
    const body = structuredClone(recordedSearch);
    for (const itinerary of body.itineraries) {
      (itinerary as { currencyCode: string }).currencyCode = "GBP";
    }
    const report = await probeNorwegian(
      fakeDeps(
        recordedRoutes({
          [SEARCH_API_URL]: reply(200, body, { ...JSON_HEADERS, "x-nclh-country": "us" }),
        }),
      ),
    );
    expect(report.outcome).toBe("read");
    expect(report.market).toEqual({ country: "us", currency: "GBP" });
    expect(report.notes).toContain(
      "The response names currency GBP, not the US market (us, USD) the search is for, so the results may be another market's.",
    );
  });

  it("Names both in one note when the country and the currency are not the US market's", async () => {
    const body = structuredClone(recordedSearch);
    for (const itinerary of body.itineraries) {
      (itinerary as { currencyCode: string }).currencyCode = "GBP";
    }
    const report = await probeNorwegian(
      fakeDeps(
        recordedRoutes({
          [SEARCH_API_URL]: reply(200, body, { ...JSON_HEADERS, "x-nclh-country": "gb" }),
        }),
      ),
    );
    expect(report.notes).toContain(
      "The response names x-nclh-country gb and currency GBP, not the US market (us, USD) the search is for, so the results may be another market's.",
    );
  });

  it("Is not fooled by the order of a filter's options", async () => {
    const body = structuredClone(recordedSearch);
    for (const filter of Object.values(body.filters)) {
      filter.options.reverse();
    }
    const report = await probeNorwegian(
      fakeDeps(recordedRoutes({ [SEARCH_API_URL]: recordedSearchReply(body) })),
    );
    expect(report.outcome).toBe("read");
    expect(report.reason).toBeNull();
  });

  it("Survives a round trip through JSON, as the route sends it", async () => {
    const report = await probeNorwegian(fakeDeps(recordedRoutes()));
    expect(JSON.parse(JSON.stringify(report))).toStrictEqual(report);
  });
});

describe("The requests of a read", () => {
  it("Makes exactly 4 fetches, the search and then the first 3 itineraries' sailings, in order", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);

    expect(deps.calls.map((call) => call.url)).toEqual([SEARCH_API_URL, ...SAILINGS_URLS]);
    expect(SAILINGS_URLS).toEqual([
      "https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHISLUBGIANUSJUPOPPHL?dates=Jan-2028",
      "https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHIBGISLUANUSJUPOPPHL?dates=Jan-2028",
      "https://www.ncl.com/api/vacations/sailings/DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX?dates=Jan-2028",
    ]);
  });

  it("Sends the browser-like headers on every request", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    expect(deps.calls).toHaveLength(4);
    expectBrowserLikeHeaders(deps.calls);
  });

  it("Makes the requests one at a time", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    expect(deps.maxInFlight()).toBe(1);
  });

  it("Calls the sailings of the search's first 3 itineraries, not of the other 10", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    const asked = deps.calls.map((call) => call.url);
    for (const other of recordedSearch.itineraries.slice(3)) {
      expect(asked).not.toContain(sailingsUrl(other.code));
    }
  });

  it.each([
    [1, 2],
    [2, 3],
    [3, 4],
  ])(
    "Makes 1 + %i fetches, %i in all, for a search of that many itineraries",
    async (count, calls) => {
      const deps = fakeDeps(
        recordedRoutes({ [SEARCH_API_URL]: recordedSearchReply(firstItineraries(count)) }),
      );
      const report = await probeNorwegian(deps);
      expect(report.outcome).toBe("read");
      expect(report.count).toEqual({ value: count, unit: "itineraries" });
      expect(deps.calls).toHaveLength(calls);
      expect(report.subrequests).toHaveLength(count);
    },
  );
});

describe("The sailings of a read", () => {
  it("Records each sailings call as a read subrequest with its HTTP facts", async () => {
    const report = await probeNorwegian(fakeDeps(recordedRoutes()));

    expect(report.subrequests).toEqual(
      SAILINGS_URLS.map((url) => ({
        url,
        outcome: "read",
        http: {
          status: 200,
          server: "istio-envoy",
          contentType: "application/json",
          cacheStatus: null,
          age: null,
        },
        reason: null,
      })),
    );
  });

  it("Gives one result for each sailing, by ship and departure date, in the search's order", async () => {
    const report = await probeNorwegian(fakeDeps(recordedRoutes()));

    expect(report.results).toEqual([
      {
        ship: "Norwegian Pearl",
        departureDate: "2028-01-15",
        itineraryCode: "PEARL12PHLPHISLUBGIANUSJUPOPPHL",
        title: "12-Day Caribbean Round-trip Philadelphia: San Juan & Dominican Republic",
      },
      {
        ship: "Norwegian Pearl",
        departureDate: "2028-01-27",
        itineraryCode: "PEARL12PHLPHIBGISLUANUSJUPOPPHL",
        title: PEARL2.title,
      },
      {
        ship: "Norwegian Dawn",
        departureDate: "2028-01-04",
        itineraryCode: "DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX",
        title: DAWN1.title,
      },
      {
        ship: "Norwegian Dawn",
        departureDate: "2028-01-16",
        itineraryCode: "DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX",
        title: DAWN1.title,
      },
    ]);
  });

  it("Counts a sailing once however many stateroom rows it has", async () => {
    expect(pearl1Sailings.pricingStateRooms).toHaveLength(6);
    expect(new Set(pearl1Sailings.pricingStateRooms.map((row) => row.sailId)).size).toBe(1);

    const report = await probeNorwegian(fakeDeps(recordedRoutes()));
    const pearl = report.results?.filter(
      (result) => result.itineraryCode === "PEARL12PHLPHISLUBGIANUSJUPOPPHL",
    );
    expect(pearl).toHaveLength(1);
  });

  it("Keeps the date part of sailStartDate and nothing of the time", async () => {
    const report = await probeNorwegian(fakeDeps(recordedRoutes()));
    for (const result of report.results ?? []) {
      expect(result.departureDate).toMatch(/^\d{4}-\d{2}-\d{2}$/u);
    }
  });
});

describe("A failed sailings call", () => {
  const SECOND = SAILINGS_URLS[1] ?? "";

  it.each<[string, () => Reply, string, number | null, string | null]>([
    ["an HTTP 500", reply(500, status500Html, HTML_HEADERS), "http_status", 500, "text/html"],
    ["an HTTP 404", reply(404, status500Html, HTML_HEADERS), "http_status", 404, "text/html"],
    ["an HTTP 403 block page", reply(403, akamai403, HTML_HEADERS), "refused", 403, "text/html"],
    [
      "an HTTP 429",
      reply(429, "Slow down", { "content-type": "text/plain" }),
      "refused",
      429,
      "text/plain",
    ],
    ["a 200 HTML page", reply(200, status200Html, HTML_HEADERS), "not_json", 200, "text/html"],
    [
      "a 200 body that is not an object",
      reply(200, "[]", JSON_HEADERS),
      "unexpected_shape",
      200,
      "application/json",
    ],
    [
      "JSON with no pricingStateRooms",
      reply(200, { itineraryCode: "X" }, JSON_HEADERS),
      "unexpected_shape",
      200,
      "application/json",
    ],
    [
      "rows with no sailId",
      reply(
        200,
        { itineraryCode: PEARL2.code, pricingStateRooms: [{ sailStartDate: "2028-01-15T00:00" }] },
        JSON_HEADERS,
      ),
      "unexpected_shape",
      200,
      "application/json",
    ],
    [
      "a sailStartDate that is not a date",
      reply(
        200,
        { itineraryCode: PEARL2.code, pricingStateRooms: [{ sailId: "1", sailStartDate: "soon" }] },
        JSON_HEADERS,
      ),
      "unexpected_shape",
      200,
      "application/json",
    ],
    [
      "no sailings at all",
      reply(200, { itineraryCode: PEARL2.code, pricingStateRooms: [] }, JSON_HEADERS),
      "empty_unconfirmed",
      200,
      "application/json",
    ],
    [
      "another itinerary's sailings",
      recordedSailingsReply(pearl1Sailings),
      "filters_not_echoed",
      200,
      "application/json",
    ],
    [
      "sailings that name no itinerary",
      reply(200, { pricingStateRooms: pearl2Sailings.pricingStateRooms }, JSON_HEADERS),
      "filters_not_echoed",
      200,
      "application/json",
    ],
    [
      "a request that throws",
      () => new TypeError("Network connection lost"),
      "unreachable",
      null,
      null,
    ],
  ])(
    "Does not fail the search's read when the second itinerary gets %s",
    async (_label, make, reason, status, contentType) => {
      const deps = fakeDeps(recordedRoutes({ [SECOND]: make }));
      const report = await probeNorwegian(deps);

      // The search itself was read, and the other two sailings calls still ran, once each.
      expect(report.outcome).toBe("read");
      expect(report.reason).toBeNull();
      expect(report.count).toEqual({ value: 13, unit: "itineraries" });
      expect(deps.calls.map((call) => call.url)).toEqual([SEARCH_API_URL, ...SAILINGS_URLS]);

      expect(report.subrequests.map((sub) => sub.outcome)).toEqual(["read", "failed", "read"]);
      const failed = report.subrequests[1];
      expect(failed).toMatchObject({ url: SECOND, outcome: "failed", reason });
      expect(failed?.http.status).toBe(status);
      expect(failed?.http.contentType).toBe(contentType);
      // With no status, nothing else of the response is known either.
      const expectedHttp: unknown = status === null ? NO_HTTP : failed?.http;
      expect(failed?.http).toEqual(expectedHttp);

      // Its itinerary has one result with no date; the others are as before.
      expect(report.results).toEqual([
        expect.objectContaining({ itineraryCode: PEARL1.code, departureDate: "2028-01-15" }),
        {
          ship: "Norwegian Pearl",
          departureDate: null,
          itineraryCode: "PEARL12PHLPHIBGISLUANUSJUPOPPHL",
          title: PEARL2.title,
        },
        expect.objectContaining({ itineraryCode: DAWN1.code, departureDate: "2028-01-04" }),
        expect.objectContaining({ itineraryCode: DAWN1.code, departureDate: "2028-01-16" }),
      ]);
    },
  );

  it("Reads the search and gives each itinerary one undated result when all 3 sailings calls fail, with no retry", async () => {
    const deps = fakeDeps(
      recordedRoutes({
        [SAILINGS_URLS[0] ?? ""]: reply(500, status500Html, HTML_HEADERS),
        [SAILINGS_URLS[1] ?? ""]: reply(500, status500Html, HTML_HEADERS),
        [SAILINGS_URLS[2] ?? ""]: reply(500, status500Html, HTML_HEADERS),
      }),
    );
    const report = await probeNorwegian(deps);

    expect(report.outcome).toBe("read");
    expect(deps.calls).toHaveLength(4);
    expect(report.subrequests.map((sub) => sub.outcome)).toEqual(["failed", "failed", "failed"]);
    expect(report.results?.map((result) => [result.itineraryCode, result.departureDate])).toEqual(
      FIRST_THREE.map((itinerary) => [itinerary.code, null]),
    );
  });
});

/** Runs the probe and checks the fetch count: a failed search MUST make no sailings calls. */
async function failedRun(search: () => Reply): Promise<{ report: ProbeReport; deps: FakeDeps }> {
  const deps = fakeDeps(searchOnly(search));
  const report = await probeNorwegian(deps);
  expect(deps.calls.map((call) => call.url)).toEqual([SEARCH_API_URL]);
  expectBrowserLikeHeaders(deps.calls);
  expect(report.outcome).toBe("failed");
  expect(report.subrequests).toEqual([]);
  expect(report.count).toBeNull();
  expect(report.results ?? []).toEqual([]);
  expect(report.detail).toMatch(/^[A-Z0-9]/u);
  expect(report.searchUrl).toBe(NORWEGIAN_SEARCH_URL);
  expect(report.requestUrl).toBe(SEARCH_API_URL);
  return { report, deps };
}

describe("A failed search", () => {
  it("Reports unreachable, with no HTTP facts, when the fetch throws", async () => {
    const { report } = await failedRun(() => new TypeError("Network connection lost"));
    expect(report.reason).toBe("unreachable");
    expect(report.http).toEqual(NO_HTTP);
  });

  it.each([401, 403, 429])("Reports refused for an HTTP %i", async (status) => {
    const { report } = await failedRun(reply(status, akamai403, HTML_HEADERS));
    expect(report.reason).toBe("refused");
    expect(report.http).toEqual({
      status,
      server: "AkamaiGHost",
      contentType: "text/html",
      cacheStatus: null,
      age: null,
    });
  });

  it("Reports refused for Akamai's 403 block page", async () => {
    const { report } = await failedRun(reply(403, akamai403, HTML_HEADERS));
    expect(report.reason).toBe("refused");
  });

  it("Reports a 301 to the UK market by where its Location points", async () => {
    const { report } = await failedRun(
      reply(301, "", {
        location: "https://www.ncl.com/uk/en/api/v2/vacations/search?destinations=X",
      }),
    );
    expect(report.reason).toBe("http_status");
    expect(report.detail).toContain(
      "Location header points to https://www.ncl.com/uk/en/api/v2/vacations/search, its query left out.",
    );
  });

  it.each([400, 404, 500, 502, 503])("Reports http_status for an HTTP %i", async (status) => {
    const { report } = await failedRun(reply(status, status500Html, HTML_HEADERS));
    expect(report.reason).toBe("http_status");
    expect(report.http.status).toBe(status);
  });

  it("Reports http_status for a redirect it did not follow", async () => {
    const { report } = await failedRun(
      reply(302, "", { "content-type": "text/html", location: "https://www.ncl.com/maintenance" }),
    );
    expect(report.reason).toBe("http_status");
    expect(report.http.status).toBe(302);
    expect(report.detail).toContain("Location header points to https://www.ncl.com/maintenance.");
  });

  it("Names a redirect's Location by scheme, host and path only, never its query", async () => {
    const { report, deps } = await failedRun(
      reply(301, "", {
        server: "cloudflare",
        location: "https://user:pass@www.ncl.com:8443/api/v2/vacations/search/?token=SECRET#frag",
      }),
    );
    expect(deps.calls).toHaveLength(1);
    expect(report.reason).toBe("http_status");
    expect(report.http.status).toBe(301);
    expect(report.http.server).toBe("cloudflare");
    expect(report.detail).toContain(
      "Location header points to https://www.ncl.com:8443/api/v2/vacations/search/, its query left out.",
    );
    expect(JSON.stringify(report)).not.toMatch(/SECRET|frag|user|pass@/u);
  });

  it("Resolves a relative Location against the request, and cuts a long one", async () => {
    const relative = await failedRun(reply(308, "", { location: "/vacations/search?x=1" }));
    expect(relative.report.detail).toContain(
      "Location header points to https://www.ncl.com/vacations/search, its query left out.",
    );
    const long = await failedRun(reply(302, "", { location: `/${"a".repeat(500)}` }));
    const target = /points to (\S+?)\.$/u.exec(long.report.detail)?.[1] ?? "";
    expect(target.length).toBeLessThanOrEqual(201);
    expect(target.endsWith("…")).toBe(true);
  });

  it("Says when a redirect carried no Location header", async () => {
    const { report } = await failedRun(reply(301, "", { server: "cloudflare" }));
    expect(report.detail).toContain("It carried no Location header.");
  });

  it("Never counts a 200 alone as a read: an HTML page is not_json", async () => {
    const { report } = await failedRun(reply(200, status200Html, HTML_HEADERS));
    expect(report.reason).toBe("not_json");
    expect(report.http).toEqual({
      status: 200,
      server: "AkamaiGHost",
      contentType: "text/html",
      cacheStatus: null,
      age: null,
    });
  });

  it.each([
    ["an empty body", ""],
    ["a JSON body cut off", '{"itineraries": [{"code": "PEARL'],
  ])("Reports not_json for %s", async (_label, body) => {
    const { report } = await failedRun(reply(200, body, JSON_HEADERS));
    expect(report.reason).toBe("not_json");
  });

  it.each([
    ["an empty object", {}],
    ["an array", []],
    ["null", "null"],
    ["a string", '"ok"'],
    ["a number", "13"],
    ["an error object", { error: "Something went wrong", status: 500 }],
    ["no itineraries", { ...recordedSearch, itineraries: undefined }],
    ["itineraries that is not an array", { ...recordedSearch, itineraries: {} }],
    ["no total", noTotalSearch],
    ["a total that is a string", { ...recordedSearch, total: "13" }],
    ["a total that is null", { ...recordedSearch, total: null }],
    ["no filters", { ...recordedSearch, filters: undefined }],
    ["filters that is not an object", { ...recordedSearch, filters: [] }],
  ])("Never counts a 200 with %s as a read: it is unexpected_shape", async (_label, body) => {
    const { report } = await failedRun(reply(200, body, JSON_HEADERS));
    expect(report.reason).toBe("unexpected_shape");
    expect(report.http.status).toBe(200);
  });

  it("Reports filters_not_echoed for a response that selects another destination", async () => {
    const { report } = await failedRun(recordedSearchReply(echoMismatch));
    expect(report.reason).toBe("filters_not_echoed");
    expect(report.http.status).toBe(200);
  });

  it.each<[string, FilterParam, string[]]>([
    ["destinations", "destinations", ["ALASKA"]],
    ["destinations with an extra one", "destinations", ["CARIBBEAN", "BAHAMAS"]],
    ["no destination at all", "destinations", []],
    ["dates", "dates", ["Feb-2028"]],
    ["dates with an extra month", "dates", ["Jan-2028", "Feb-2028"]],
    ["durations with one bucket missing", "durations", ["15"]],
    ["durations with an extra bucket", "durations", ["15", "9-14", "1-4"]],
    ["durations of other buckets", "durations", ["1-4", "5-8"]],
    ["sort", "sort", ["price_asc"]],
    ["no sort at all", "sort", []],
  ])(
    "Reports filters_not_echoed for selected %s that differ from the request",
    async (_label, param, selected) => {
      const { report } = await failedRun(recordedSearchReply(withSelected(param, selected)));
      expect(report.reason).toBe("filters_not_echoed");
    },
  );

  it("Reports filters_not_echoed for an empty result whose filters were not echoed", async () => {
    const body = structuredClone(emptySearch);
    for (const option of body.filters.destinations.options) {
      option.isSelected = option.code === "ALASKA";
    }
    const { report } = await failedRun(recordedSearchReply(body));
    expect(report.reason).toBe("filters_not_echoed");
  });

  it("Reports incomplete when total is more than the itineraries it holds", async () => {
    const { report } = await failedRun(recordedSearchReply(incompleteSearch));
    expect(report.reason).toBe("incomplete");
    expect(report.http.status).toBe(200);
  });

  it("Takes the fetch time from deps.now on a failure too", async () => {
    const at = new Date("2027-03-04T05:06:07.000Z");
    const deps = fakeDeps(
      searchOnly(() => new TypeError("Network connection lost")),
      () => at,
    );
    const report = await probeNorwegian(deps);
    expect(report.fetchedAt).toBe("2027-03-04T05:06:07.000Z");
  });
});

describe("A search that has no results", () => {
  it("Reads it as a count of 0 when the site said so and echoed the filters, with no sailings calls", async () => {
    const deps = fakeDeps(searchOnly(recordedSearchReply(emptySearch)));
    const report = await probeNorwegian(deps);

    expect(emptySearch.total).toBe(0);
    expect(emptySearch.itineraries).toEqual([]);
    expect(report).toMatchObject({
      outcome: "read",
      reason: null,
      http: {
        status: 200,
        server: "istio-envoy",
        contentType: "application/json",
        cacheStatus: null,
        age: null,
      },
      count: { value: 0, unit: "itineraries" },
      market: { country: "us" },
    });
    expect(report.perShip ?? []).toEqual([]);
    expect(report.results ?? []).toEqual([]);
    expect(report.subrequests).toEqual([]);
    expect(deps.calls.map((call) => call.url)).toEqual([SEARCH_API_URL]);
    expectBrowserLikeHeaders(deps.calls);
  });

  it("Does not read an empty list with no total as the site saying there are no results", async () => {
    const body = { ...noTotalSearch, itineraries: [] };
    const deps = fakeDeps(searchOnly(recordedSearchReply(body)));
    const report = await probeNorwegian(deps);
    expect(report.outcome).toBe("failed");
    expect(report.reason).toBe("unexpected_shape");
    expect(deps.calls).toHaveLength(1);
  });

  it("Does not read an empty list with no filters as the site saying there are no results", async () => {
    const body = { ...emptySearch, filters: undefined };
    const deps = fakeDeps(searchOnly(recordedSearchReply(body)));
    const report = await probeNorwegian(deps);
    expect(report.outcome).toBe("failed");
    expect(report.reason).toBe("unexpected_shape");
    expect(deps.calls).toHaveLength(1);
  });
});

describe("The number of fetches", () => {
  it("Is exactly 1 for each failure of the search, 1 for an empty result and 4 for a read of 13", async () => {
    const searches: readonly [string, () => Reply][] = [
      ["a thrown fetch", () => new TypeError("Network connection lost")],
      ["a 403", reply(403, akamai403, HTML_HEADERS)],
      ["a 500", reply(500, status500Html, HTML_HEADERS)],
      ["a 200 page", reply(200, status200Html, HTML_HEADERS)],
      ["a 200 with no total", recordedSearchReply(noTotalSearch)],
      ["an echo mismatch", recordedSearchReply(echoMismatch)],
      ["an incomplete search", recordedSearchReply(incompleteSearch)],
      ["an empty result", recordedSearchReply(emptySearch)],
    ];
    for (const [label, search] of searches) {
      const deps = fakeDeps(searchOnly(search));
      await probeNorwegian(deps);
      expect(deps.calls, label).toHaveLength(1);
    }

    const read = fakeDeps(recordedRoutes());
    await probeNorwegian(read);
    expect(read.calls).toHaveLength(1 + Math.min(3, recordedSearch.itineraries.length));
    expect(read.calls).toHaveLength(4);
  });

  it("Does not grow on a second run: each run makes its own 4", async () => {
    const deps = fakeDeps(recordedRoutes());
    await probeNorwegian(deps);
    await probeNorwegian(deps);
    expect(deps.calls).toHaveLength(8);
  });
});

function get(deps: ProbeDeps, headers: Record<string, string>): Promise<Response> {
  return handle(new Request(`${BASE}/probe/norwegian`, { headers }), testEnv(KEY), deps);
}

describe("GET /probe/norwegian", () => {
  it("Answers 200 with the report of the recorded search when the key is right", async () => {
    const deps = fakeDeps(recordedRoutes());
    const response = await get(deps, { authorization: `Bearer ${KEY}` });

    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(response.headers.get("cache-control")).toBe("no-store");
    const report = await response.json<ProbeReport>();
    expect(report).toMatchObject({
      line: "norwegian",
      method: "plain_fetch",
      outcome: "read",
      fetchedAt: NOW.toISOString(),
      count: { value: 13, unit: "itineraries" },
    });
    expect(report.subrequests).toHaveLength(3);
    expect(report.results).toHaveLength(4);
    expect(deps.calls.map((call) => call.url)).toEqual([SEARCH_API_URL, ...SAILINGS_URLS]);
    expect(JSON.stringify(report)).not.toContain(KEY);
  });

  it("Answers 200 with a failed report when the search fails", async () => {
    const deps = fakeDeps(searchOnly(reply(403, akamai403, HTML_HEADERS)));
    const response = await get(deps, { authorization: `Bearer ${KEY}` });

    expect(response.status).toBe(200);
    const report = await response.json<ProbeReport>();
    expect(report).toMatchObject({ outcome: "failed", reason: "refused" });
    expect(deps.calls).toHaveLength(1);
  });

  it("Makes no request to Norwegian without the key", async () => {
    const deps = fakeDeps(recordedRoutes());
    const response = await get(deps, {});

    expect(response.status).toBe(401);
    expect(deps.calls).toEqual([]);
  });
});
