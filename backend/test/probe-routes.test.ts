import { describe, expect, it } from "vitest";
import { handle } from "../src/index";
import type { PageLoad, PagePlan } from "../src/probe/browser";
import { CELEBRITY_GRAPH_URL, CELEBRITY_SEARCH_URL } from "../src/probe/celebrity";
import { celebrityFilterString } from "../src/probe/celebrity";
import { NORWEGIAN_SEARCH_URL } from "../src/probe/norwegian";
import type { ProbeDeps, ProbeReport } from "../src/probe/report";
import { CELEBRITY_PAGE_QUERY, capturedResponse, pageLoad, testEnv } from "./browser-page";
import celebrityBody from "./fixtures/celebrity/recorded-graph-response.json?raw";
import norwegianBody from "./fixtures/norwegian/recorded-search.json?raw";

const BASE = "https://itinerarywatch.example";
const KEY = "a-test-key-that-is-not-a-real-one";
const PLAIN_ROUTES = ["/probe/celebrity", "/probe/norwegian"];
const BROWSER_ROUTES = ["/probe/celebrity/browser", "/probe/norwegian/browser"];
const ROUTES = [...PLAIN_ROUTES, ...BROWSER_ROUTES];

const NORWEGIAN_FILTERED_URL =
  "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14,15&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0";

/** A page load the browser routes' fake browser answers with: the recorded search, as captured. */
function loadFor(plan: PagePlan): PageLoad {
  if (plan.url === CELEBRITY_SEARCH_URL) {
    return pageLoad(plan.url, {
      captured: [
        capturedResponse(CELEBRITY_GRAPH_URL, celebrityBody, {
          method: "POST",
          requestBody: JSON.stringify({
            query: CELEBRITY_PAGE_QUERY,
            variables: { filters: celebrityFilterString(CELEBRITY_SEARCH_URL) },
          }),
          http: {
            status: 200,
            server: "istio-envoy",
            contentType: "application/json",
            cacheStatus: null,
            age: null,
          },
        }),
      ],
    });
  }
  return pageLoad(plan.url, {
    captured: [
      capturedResponse(NORWEGIAN_FILTERED_URL, norwegianBody, {
        http: {
          status: 200,
          server: "istio-envoy",
          contentType: "application/json",
          cacheStatus: null,
          age: null,
        },
      }),
    ],
  });
}

interface RouteDeps extends ProbeDeps {
  /** The URLs `fetch` was called with. */
  readonly calls: string[];
  /** The plans `loadPage` was called with. */
  readonly loads: PagePlan[];
}

/**
 * Deps whose fetch answers 599 and whose browser answers a constructed page: no route test reaches
 * a cruise line.
 */
function noNetwork(): RouteDeps {
  const calls: string[] = [];
  const loads: PagePlan[] = [];
  return {
    calls,
    loads,
    fetch: (input) => {
      calls.push(input);
      return Promise.resolve(new Response("No network in tests", { status: 599 }));
    },
    loadPage: (plan) => {
      loads.push(plan);
      return Promise.resolve(loadFor(plan));
    },
    now: () => new Date("2026-11-29T15:00:00.000Z"),
  };
}

function call(
  path: string,
  env: Env,
  headers: Record<string, string> = {},
  method = "GET",
): Promise<Response> {
  return handle(new Request(`${BASE}${path}`, { method, headers }), env, noNetwork());
}

describe.each(ROUTES)("%s", (route) => {
  it("Refuses every request with 503 while PROBE_KEY is unset", async () => {
    for (const env of [testEnv(), testEnv("")]) {
      const response = await call(route, env, { authorization: `Bearer ${KEY}` });
      expect(response.status).toBe(503);
      expect(await response.json()).toEqual({ error: "probe_disabled" });
    }
  });

  it.each([
    ["no Authorization header", {}],
    ["a wrong key", { authorization: "Bearer not-the-key" }],
    ["a longer key with the right prefix", { authorization: `Bearer ${KEY}x` }],
    ["the key without the Bearer scheme", { authorization: KEY }],
    ["an empty bearer", { authorization: "Bearer " }],
  ])("Refuses %s with 401", async (_label, headers: Record<string, string>) => {
    const deps = noNetwork();
    const response = await handle(new Request(`${BASE}${route}`, { headers }), testEnv(KEY), deps);
    expect(response.status).toBe(401);
    expect(response.headers.get("www-authenticate")).toBe('Bearer realm="probe"');
    const body = await response.text();
    expect(body).toBe(JSON.stringify({ error: "unauthorized" }));
    expect(body).not.toContain(KEY);
    expect(deps.calls).toEqual([]);
    expect(deps.loads).toEqual([]);
  });

  it("Refuses with 503 while PROBE_KEY is unset without starting a probe", async () => {
    const deps = noNetwork();
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      testEnv(),
      deps,
    );
    expect(response.status).toBe(503);
    expect(deps.calls).toEqual([]);
    expect(deps.loads).toEqual([]);
  });

  it.each(["POST", "PUT", "DELETE", "PATCH"])(
    "Answers 405 to a %s when the key is right, without starting a probe",
    async (method) => {
      const deps = noNetwork();
      const response = await handle(
        new Request(`${BASE}${route}`, { method, headers: { authorization: `Bearer ${KEY}` } }),
        testEnv(KEY),
        deps,
      );
      expect(response.status).toBe(405);
      expect(response.headers.get("allow")).toBe("GET");
      expect(deps.calls).toEqual([]);
      expect(deps.loads).toEqual([]);
    },
  );

  it("Answers 401 to a POST with the wrong key, not 405", async () => {
    const response = await call(route, testEnv(KEY), { authorization: "Bearer no" }, "POST");
    expect(response.status).toBe(401);
  });
});

describe.each(PLAIN_ROUTES)("%s, a plain-fetch route", (route) => {
  it("Answers 200 with a plain_fetch report that has no browser facts, and loads no page", async () => {
    const deps = noNetwork();
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      testEnv(KEY),
      deps,
    );
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(response.headers.get("cache-control")).toBe("no-store");
    const report = await response.json<ProbeReport>();
    expect(report.line).toBe(route.slice("/probe/".length));
    expect(report.method).toBe("plain_fetch");
    expect(report.browser).toBeNull();
    expect(["read", "failed"]).toContain(report.outcome);
    expect(JSON.stringify(report)).not.toContain(KEY);
    expect(deps.calls.length).toBeGreaterThan(0);
    expect(deps.loads).toEqual([]);
  });
});

describe.each(BROWSER_ROUTES)("%s, a Browser Rendering route", (route) => {
  const line = route.split("/")[2];

  it("Answers 200 with a browser_rendering read, loading one page and fetching nothing", async () => {
    const deps = noNetwork();
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      testEnv(KEY),
      deps,
    );
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(response.headers.get("cache-control")).toBe("no-store");
    const report = await response.json<ProbeReport>();
    expect(report).toMatchObject({
      line,
      method: "browser_rendering",
      outcome: "read",
      reason: null,
      fetchedAt: "2026-11-29T15:00:00.000Z",
      subrequests: [],
    });
    expect(report.browser).toMatchObject({ watchedResponses: 1 });
    expect(JSON.stringify(report)).not.toContain(KEY);
    expect(deps.loads).toHaveLength(1);
    expect(deps.loads[0]?.url).toBe(
      line === "celebrity" ? CELEBRITY_SEARCH_URL : NORWEGIAN_SEARCH_URL,
    );
    expect(deps.calls).toEqual([]);
  });

  it("Answers 200 with a failed report when the browser could not be launched", async () => {
    const deps: RouteDeps = {
      ...noNetwork(),
      loadPage: (plan) =>
        Promise.resolve(
          pageLoad(plan.url, {
            finalUrl: null,
            document: {
              status: null,
              server: null,
              contentType: null,
              cacheStatus: null,
              age: null,
            },
            error: { stage: "launch", message: "No browser" },
          }),
        ),
    };
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      testEnv(KEY),
      deps,
    );
    expect(response.status).toBe(200);
    expect(await response.json<ProbeReport>()).toMatchObject({
      method: "browser_rendering",
      outcome: "failed",
      reason: "browser_error",
    });
  });
});

describe("A probe that throws", () => {
  it.each(ROUTES)("Answers %s with 500 and no detail", async (route) => {
    const deps: ProbeDeps = {
      fetch: () => Promise.reject(new Error("Unreachable in this test")),
      loadPage: () => Promise.reject(new Error("A browser that fails")),
      now: () => {
        throw new Error("A clock that fails");
      },
    };
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      testEnv(KEY),
      deps,
    );
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({ error: "probe_error" });
  });
});

describe("Paths beside the probe routes", () => {
  it.each([
    "/probe",
    "/probe/",
    "/probe/royal",
    "/probe/celebrity/",
    "/probe/toString",
    "/probe/browser",
    "/probe/royal/browser",
    "/probe/celebrity/browser/",
    "/probe/celebrity/browser/extra",
    "/probe/norwegian/Browser",
  ])("Answers %s with 404", async (path) => {
    const response = await call(path, testEnv(KEY), {
      authorization: `Bearer ${KEY}`,
    });
    expect(response.status).toBe(404);
  });
});
