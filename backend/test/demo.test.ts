/**
 * The demo page, `GET /demo` (E0.1-T04-S01), with no network: every cruise line and outside
 * service answers from a fake `fetch`, and every browser load is a constructed `PageLoad`.
 *
 * RFC 2119 keywords; the capitals are load-bearing. No test here MAY reach a live site.
 */

import { describe, expect, it } from "vitest";
import { basicPassword } from "../src/demo/auth";
import { escapeHtml, html } from "../src/demo/html";
import { renderDemo, utcClock, VERDICT_URL } from "../src/demo/render";
import type { DemoRun } from "../src/demo/render";
import { handle } from "../src/index";
import type { PageLoad, PagePlan } from "../src/probe/browser";
import {
  CELEBRITY_GRAPH_URL,
  CELEBRITY_SEARCH_URL,
  celebrityFilterString,
} from "../src/probe/celebrity";
import { NORWEGIAN_SEARCH_URL, norwegianSearchApiUrl } from "../src/probe/norwegian";
import type { ProbeDeps, ProbeReport } from "../src/probe/report";
import { AKAMAI_URL, HTTPBIN_URL, TRACE_URL } from "../src/probe/where";
import type { WhereReport } from "../src/probe/where";
import { CELEBRITY_PAGE_QUERY, capturedResponse, pageLoad, testEnv } from "./browser-page";
import celebrityBody from "./fixtures/celebrity/recorded-graph-response.json?raw";
import norwegianBody from "./fixtures/norwegian/recorded-search.json?raw";

const BASE = "https://itinerarywatch.example";
/** A distinctive fake key, so that any echo of it is easy to find. */
const KEY = "Zq7-demo-test-key-NOT-REAL-8812";
const NOW = new Date("2026-11-29T20:07:00.000Z");
const CHALLENGE = 'Basic realm="ItineraryWatch demo", charset="UTF-8"';
const HOSTILE = "<script>alert(1)</script>";
const ESCAPED_HOSTILE = "&lt;script&gt;alert(1)&lt;/script&gt;";

const NORWEGIAN_API_URL = norwegianSearchApiUrl(NORWEGIAN_SEARCH_URL);
const NORWEGIAN_FILTERED_URL =
  "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14,15&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0";

const JSON_HEADERS = { "content-type": "application/json", server: "istio-envoy" };

/** The Basic `Authorization` value for a user name and password, encoded as UTF-8. */
function basic(user: string, password: string): string {
  const bytes = new TextEncoder().encode(`${user}:${password}`);
  return `Basic ${btoa(String.fromCharCode(...bytes))}`;
}

interface Call {
  readonly url: string;
  readonly init: RequestInit | undefined;
}

interface DemoDeps extends ProbeDeps {
  readonly calls: Call[];
  readonly loads: PagePlan[];
}

interface FakeOptions {
  /** The Celebrity search API's body; the recorded one when omitted. */
  readonly celebrity?: string;
  /** The Norwegian browser page's title. */
  readonly norwegianTitle?: string;
  /** Akamai's location line. */
  readonly akamaiLocation?: string;
  /** A load to throw for, by plan URL. */
  readonly throwFor?: string;
}

/** A constructed browser load of each line's search, as the browser probes' tests make them. */
function loadFor(plan: PagePlan, options: FakeOptions): PageLoad {
  if (plan.url === CELEBRITY_SEARCH_URL) {
    return pageLoad(plan.url, {
      captured: [
        capturedResponse(CELEBRITY_GRAPH_URL, celebrityBody, {
          method: "POST",
          requestBody: JSON.stringify({
            query: CELEBRITY_PAGE_QUERY,
            variables: { filters: celebrityFilterString(CELEBRITY_SEARCH_URL) },
          }),
        }),
      ],
    });
  }
  return pageLoad(plan.url, {
    title: options.norwegianTitle ?? "Cruise search",
    captured: [capturedResponse(NORWEGIAN_FILTERED_URL, norwegianBody)],
  });
}

/** Deps that answer every probe from fakes and record each fetch and page load. */
function fakeDeps(options: FakeOptions = {}): DemoDeps {
  const calls: Call[] = [];
  const loads: PagePlan[] = [];
  const akamai = (withXff: boolean): string =>
    [
      "Client-IP: 192.0.2.7",
      `Location: ${options.akamaiLocation ?? "Ashburn, VA, US"}`,
      "Network: AS64496 Example Network",
      ...(withXff ? ["X-Forwarded-For: 198.51.100.9"] : []),
    ].join("<br>");
  let akamaiCalls = 0;
  const answer = (url: string): Response => {
    switch (url) {
      case CELEBRITY_GRAPH_URL:
        return new Response(options.celebrity ?? celebrityBody, { headers: JSON_HEADERS });
      case NORWEGIAN_API_URL:
        return new Response(norwegianBody, { headers: JSON_HEADERS });
      case TRACE_URL:
        return new Response("ip=192.0.2.1\ncolo=IAD\nloc=US\nwarp=off\n");
      case AKAMAI_URL:
        akamaiCalls += 1;
        return new Response(akamai(akamaiCalls === 1));
      case HTTPBIN_URL:
        return new Response(
          JSON.stringify({
            headers: { Host: "httpbin.org", "X-Forwarded-For": "192.0.2.55" },
            origin: "192.0.2.55",
          }),
        );
      default:
        return new Response("No route for this URL in the test", { status: 599 });
    }
  };
  return {
    calls,
    loads,
    fetch: (input, init) => {
      calls.push({ url: input, init });
      return Promise.resolve(answer(input));
    },
    loadPage: (plan) => {
      loads.push(plan);
      if (plan.url === options.throwFor) {
        return Promise.reject(new Error(`SECRET-MESSAGE ${HOSTILE}`));
      }
      return Promise.resolve(loadFor(plan, options));
    },
    now: () => NOW,
  };
}

function demoRequest(headers: Record<string, string> = {}, method = "GET"): Request {
  return new Request(`${BASE}/demo`, { method, headers });
}

function authorized(method = "GET"): Request {
  return demoRequest({ authorization: basic("terry", KEY) }, method);
}

function headerText(response: Response): string {
  return [...response.headers].map(([name, value]) => `${name}: ${value}`).join("\n");
}

function nonceOf(response: Response): string {
  const match = /script-src 'nonce-([^']+)'/.exec(
    response.headers.get("content-security-policy") ?? "",
  );
  if (match?.[1] === undefined) {
    throw new Error("No script nonce in the CSP");
  }
  return match[1];
}

describe("GET /demo, the key", () => {
  it.each([
    ["unset", testEnv()],
    ["empty", testEnv("")],
  ])("Refuses with 503 and no prompt while PROBE_KEY is %s, running no probe", async (_l, env) => {
    const deps = fakeDeps();
    const response = await handle(authorized(), env, deps);
    expect(response.status).toBe(503);
    expect(response.headers.has("www-authenticate")).toBe(false);
    expect(response.headers.get("cache-control")).toBe("no-store");
    expect(await response.text()).toMatch(/^The demo is disabled/);
    expect(deps.calls).toEqual([]);
    expect(deps.loads).toEqual([]);
  });

  it.each([
    ["no Authorization header", {}],
    ["the key as a Bearer token", { authorization: `Bearer ${KEY}` }],
    ["the key bare", { authorization: KEY }],
    ["another scheme", { authorization: `Digest ${btoa(`terry:${KEY}`)}` }],
    ["base64 that does not decode", { authorization: "Basic !!!not-base64!!!" }],
    ["base64 of bytes that are not UTF-8", { authorization: "Basic /w==" }],
    ["no colon", { authorization: `Basic ${btoa(`terry${KEY}`)}` }],
    ["a Basic scheme with nothing after it", { authorization: "Basic " }],
    ["two tokens", { authorization: `Basic ${btoa(`terry:${KEY}`)} extra` }],
    ["a wrong password", { authorization: basic("terry", "not-the-key") }],
    ["the key with one more character", { authorization: basic("terry", `${KEY}x`) }],
    ["the key as the user name", { authorization: basic(KEY, "") }],
    ["an empty password", { authorization: basic("terry", "") }],
  ])(
    "Refuses %s with 401 and the Basic prompt, running no probe",
    async (_label, headers: Record<string, string>) => {
      const deps = fakeDeps();
      const response = await handle(demoRequest(headers), testEnv(KEY), deps);
      expect(response.status).toBe(401);
      expect(response.headers.get("www-authenticate")).toBe(CHALLENGE);
      expect(response.headers.get("cache-control")).toBe("no-store");
      const body = await response.text();
      for (const text of [body, headerText(response)]) {
        expect(text).not.toContain(KEY);
        // A bare "Basic " is also the start of the prompt's own value, so only a longer one is looked for.
        if (headers.authorization !== undefined && headers.authorization !== "Basic ") {
          expect(text).not.toContain(headers.authorization);
        }
      }
      expect(deps.calls).toEqual([]);
      expect(deps.loads).toEqual([]);
    },
  );

  it.each(["", "terry", "anyone at all", "Ünïcode-user"])(
    "Answers 200 with the page for the right password and the user name %j",
    async (user) => {
      const deps = fakeDeps();
      const response = await handle(
        demoRequest({ authorization: basic(user, KEY) }),
        testEnv(KEY),
        deps,
      );
      expect(response.status).toBe(200);
      expect(response.headers.get("content-type")).toBe("text/html; charset=utf-8");
      expect(await response.text()).toMatch(/^<!doctype html>/);
    },
  );

  it("Takes the scheme in any case, and a password that holds a colon", async () => {
    const key = `${KEY}:with:colons`;
    const token = btoa(`terry:${key}`);
    const response = await handle(
      demoRequest({ authorization: `bAsIc ${token}` }),
      testEnv(key),
      fakeDeps(),
    );
    expect(response.status).toBe(200);
  });

  it("Reads the password after the first colon, and refuses malformed headers", () => {
    expect(basicPassword(basic("terry", "a:b"))).toBe("a:b");
    expect(basicPassword(basic("", "pw"))).toBe("pw");
    expect(basicPassword(null)).toBeNull();
    expect(basicPassword(`Bearer ${btoa("a:b")}`)).toBeNull();
    expect(basicPassword(`Basic ${btoa("ab")}`)).toBeNull();
    expect(basicPassword("Basic %%%")).toBeNull();
  });

  it.each(["POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"])(
    "Answers 405 with Allow: GET to a %s with the right key, running no probe",
    async (method) => {
      const deps = fakeDeps();
      const response = await handle(authorized(method), testEnv(KEY), deps);
      expect(response.status).toBe(405);
      expect(response.headers.get("allow")).toBe("GET");
      expect(deps.calls).toEqual([]);
      expect(deps.loads).toEqual([]);
    },
  );

  it("Answers 401, not 405, to a POST with a wrong password", async () => {
    const response = await handle(
      demoRequest({ authorization: basic("terry", "no") }, "POST"),
      testEnv(KEY),
      fakeDeps(),
    );
    expect(response.status).toBe(401);
  });

  it("Leaves the probe routes on Bearer only: Basic with the key is refused there", async () => {
    const deps = fakeDeps();
    const response = await handle(
      new Request(`${BASE}/probe/celebrity`, { headers: { authorization: basic("terry", KEY) } }),
      testEnv(KEY),
      deps,
    );
    expect(response.status).toBe(401);
    expect(response.headers.get("www-authenticate")).toBe('Bearer realm="probe"');
    expect(deps.calls).toEqual([]);
  });
});

describe("GET /demo, one run", () => {
  it("Runs each of the five probes exactly once", async () => {
    const deps = fakeDeps();
    const response = await handle(authorized(), testEnv(KEY), deps);
    expect(response.status).toBe(200);

    const byHost = new Map<string, number>();
    for (const call of deps.calls) {
      const host = new URL(call.url).host;
      byHost.set(host, (byHost.get(host) ?? 0) + 1);
    }
    expect(deps.calls.filter((call) => call.url === CELEBRITY_GRAPH_URL)).toHaveLength(1);
    expect(byHost.get("www.celebritycruises.com")).toBe(1);
    expect(deps.calls.filter((call) => call.url === NORWEGIAN_API_URL)).toHaveLength(1);
    // The search once, and at most one sailings request for each of the first 3 results (D23).
    const ncl = deps.calls.filter((call) => new URL(call.url).host === "www.ncl.com");
    expect(ncl.length).toBeGreaterThanOrEqual(1);
    expect(ncl.length).toBeLessThanOrEqual(4);
    expect(new Set(ncl.map((call) => call.url)).size).toBe(ncl.length);
    expect(byHost.get("www.cloudflare.com")).toBe(1);
    expect(byHost.get("whatismyip.akamai.com")).toBe(2);
    expect(byHost.get("httpbin.org")).toBe(1);
    expect([...byHost.keys()].sort()).toEqual([
      "httpbin.org",
      "whatismyip.akamai.com",
      "www.celebritycruises.com",
      "www.cloudflare.com",
      "www.ncl.com",
    ]);

    expect(deps.loads.map((plan) => plan.url).sort()).toEqual(
      [CELEBRITY_SEARCH_URL, NORWEGIAN_SEARCH_URL].sort(),
    );
  });

  it("Sends neither the key nor the Authorization header on any outgoing request", async () => {
    const authorization = basic("terry", KEY);
    const deps = fakeDeps();
    await handle(demoRequest({ authorization }), testEnv(KEY), deps);
    const token = authorization.slice("Basic ".length);
    expect(deps.calls.length).toBeGreaterThan(0);
    for (const call of deps.calls) {
      const headers = new Headers(call.init?.headers);
      const sent = [...headers].map(([name, value]) => `${name}: ${value}`).join("\n");
      expect(headers.has("authorization"), call.url).toBe(false);
      for (const secret of [KEY, token]) {
        expect(sent, call.url).not.toContain(secret);
        expect(call.url).not.toContain(secret);
        expect(typeof call.init?.body === "string" ? call.init.body : "").not.toContain(secret);
      }
    }
    for (const plan of deps.loads) {
      expect(JSON.stringify(plan)).not.toContain(KEY);
      expect(JSON.stringify(plan)).not.toContain(token);
    }
  });

  it("Never echoes the key or the Authorization header in the page or its headers", async () => {
    const authorization = basic("terry", KEY);
    const response = await handle(demoRequest({ authorization }), testEnv(KEY), fakeDeps());
    const body = await response.text();
    for (const text of [body, headerText(response)]) {
      expect(text).not.toContain(KEY);
      expect(text).not.toContain(authorization.slice("Basic ".length));
    }
  });

  it("Answers with no-store, noindex, no-referrer and a strict CSP whose nonce the script carries", async () => {
    const response = await handle(authorized(), testEnv(KEY), fakeDeps());
    expect(response.headers.get("content-type")).toBe("text/html; charset=utf-8");
    expect(response.headers.get("cache-control")).toBe("no-store");
    expect(response.headers.get("x-robots-tag")).toBe("noindex");
    expect(response.headers.get("referrer-policy")).toBe("no-referrer");
    const csp = response.headers.get("content-security-policy") ?? "";
    for (const directive of [
      "default-src 'none'",
      "frame-ancestors 'none'",
      "base-uri 'none'",
      "form-action 'none'",
    ]) {
      expect(csp).toContain(directive);
    }
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toMatch(/script-src[^;]*unsafe-inline/);
    const nonce = nonceOf(response);
    expect(csp).toContain(`style-src 'nonce-${nonce}'`);
    const body = await response.text();
    const scripts = [...body.matchAll(/<script\b([^>]*)>/g)];
    expect(scripts).toHaveLength(1);
    expect(scripts[0]?.[1]).toBe(` nonce="${nonce}"`);
    expect(body).toContain(`<style nonce="${nonce}">`);
  });

  it("Gives each load a fresh nonce", async () => {
    const first = await handle(authorized(), testEnv(KEY), fakeDeps());
    const second = await handle(authorized(), testEnv(KEY), fakeDeps());
    expect(nonceOf(first)).not.toBe(nonceOf(second));
  });

  it("Neither refreshes itself nor loads anything", async () => {
    const response = await handle(authorized(), testEnv(KEY), fakeDeps());
    expect(response.headers.has("refresh")).toBe(false);
    const body = await response.text();
    expect(body).not.toMatch(/http-equiv/i);
    expect(body).not.toMatch(/<(?:img|iframe|link|object|embed|form)\b/i);
    expect(body).not.toMatch(/\bsrc=/i);
    const script = /<script\b[^>]*>([\s\S]*?)<\/script>/.exec(body)?.[1] ?? "";
    expect(script).toContain('querySelectorAll("time[datetime]")');
    for (const forbidden of [
      "location",
      "reload",
      "fetch",
      "XMLHttpRequest",
      "setTimeout",
      "setInterval",
      "innerHTML",
      "eval",
      "import",
      "sendBeacon",
      "WebSocket",
    ]) {
      expect(script, forbidden).not.toContain(forbidden);
    }
  });

  it("Shows all four panels, the where section, the verdict link and the start time", async () => {
    const response = await handle(authorized(), testEnv(KEY), fakeDeps());
    const body = await response.text();
    for (const heading of [
      "Celebrity, plain fetch",
      "Celebrity, Browser Rendering",
      "Norwegian, plain fetch",
      "Norwegian, Browser Rendering",
      "Where the Worker's requests come from",
    ]) {
      expect(body).toContain(heading);
    }
    expect(body).toContain(`href="${VERDICT_URL}"`);
    expect(body).toContain(`<time datetime="${NOW.toISOString()}">8:07pm UTC</time>`);
    // The recorded responses read, and their ships show.
    expect(body).toContain('<section class="panel read">');
    expect(body).toContain("Celebrity Eclipse");
    expect(body).toContain("Norwegian Pearl");
    expect(body).toContain("192.0.2.7");
    expect(body).toContain("IAD");
  });

  it("Escapes a hostile value from a cruise line's response or a page title", async () => {
    const hostileCelebrity = celebrityBody
      .replaceAll("Ultimate Southern Caribbean", HOSTILE)
      .replaceAll("Best of Southern Caribbean", HOSTILE);
    const response = await handle(
      authorized(),
      testEnv(KEY),
      fakeDeps({
        celebrity: hostileCelebrity,
        norwegianTitle: HOSTILE,
        akamaiLocation: '"><img src=x onerror=alert(2)>',
      }),
    );
    const body = await response.text();
    expect(body).not.toContain(HOSTILE);
    expect(body).not.toContain("<img");
    expect(body).toContain(ESCAPED_HOSTILE);
    expect(body).toContain("&quot;&gt;&lt;img src=x onerror=alert(2)&gt;");
    expect([...body.matchAll(/<script\b/g)]).toHaveLength(1);
  });

  it("Shows a probe that throws as an error in its own panel and still shows the others", async () => {
    const response = await handle(
      authorized(),
      testEnv(KEY),
      fakeDeps({ throwFor: CELEBRITY_SEARCH_URL }),
    );
    expect(response.status).toBe(200);
    const body = await response.text();
    expect(body).toContain("The probe threw Error before it could report.");
    expect(body).not.toContain("SECRET-MESSAGE");
    expect(body).toContain("Norwegian, Browser Rendering");
    expect(body).toContain("Celebrity Eclipse");
    expect(body).toContain("Norwegian Pearl");
    expect(body).toContain("192.0.2.7");
  });

  it("Still answers the page when every probe throws", async () => {
    const deps: ProbeDeps = {
      fetch: () => Promise.reject(new Error("No network")),
      loadPage: () => Promise.reject(new Error("No browser")),
      now: () => {
        throw new Error("No clock");
      },
    };
    const response = await handle(authorized(), testEnv(KEY), deps);
    expect(response.status).toBe(200);
    const body = await response.text();
    expect(body.match(/The probe threw Error before it could report\./g)).toHaveLength(5);
  });
});

describe("The demo page's rendering", () => {
  /** A report with a hostile value in every string field. */
  function hostileReport(outcome: "read" | "failed"): ProbeReport {
    return {
      line: "celebrity",
      method: "browser_rendering",
      searchUrl: HOSTILE,
      requestUrl: HOSTILE,
      fetchedAt: "2026-11-29T15:00:00.000Z",
      outcome,
      http: {
        status: 200,
        server: HOSTILE,
        contentType: HOSTILE,
        cacheStatus: HOSTILE,
        age: HOSTILE,
      },
      reason: outcome === "read" ? null : "refused",
      detail: HOSTILE,
      count: { value: 7, unit: "unknown" },
      perShip: [{ ship: HOSTILE, shipCode: HOSTILE, count: 1 }],
      results: [{ ship: HOSTILE, departureDate: HOSTILE, itineraryCode: HOSTILE, title: HOSTILE }],
      market: { country: HOSTILE, currency: HOSTILE },
      subrequests: [
        {
          url: HOSTILE,
          outcome: "failed",
          http: { status: 403, server: null, contentType: null, cacheStatus: null, age: null },
          reason: "refused",
        },
      ],
      notes: [HOSTILE],
      browser: {
        finalUrl: HOSTILE,
        title: HOSTILE,
        webdriver: true,
        userAgent: HOSTILE,
        watchedResponses: 0,
      },
    };
  }

  const hostileWhere: WhereReport = {
    fetchedAt: "2026-11-29T15:00:00.000Z",
    incoming: { colo: HOSTILE, country: HOSTILE },
    egress: { ip: HOSTILE, colo: HOSTILE, loc: HOSTILE, warp: HOSTILE },
    egressError: null,
    akamai: { clientIp: HOSTILE, location: HOSTILE, network: HOSTILE, xForwardedFor: HOSTILE },
    akamaiError: null,
    akamaiWithoutXff: null,
    akamaiWithoutXffError: HOSTILE,
    httpbin: {
      headerNames: [HOSTILE],
      origin: HOSTILE,
      values: {
        "X-Forwarded-For": HOSTILE,
        "Cf-Connecting-Ip": null,
        "Cf-Worker": null,
        "Cf-Ipcountry": null,
        "X-Real-Ip": null,
        Forwarded: null,
        Via: null,
      },
    },
    httpbinError: null,
    notes: [HOSTILE],
  };

  function run(overrides: Partial<DemoRun> = {}): DemoRun {
    return {
      startedAt: "2026-11-29T15:00:00.000Z",
      celebrity: { ok: true, value: hostileReport("read") },
      celebrityBrowser: { ok: true, value: hostileReport("failed") },
      norwegian: { ok: false, error: HOSTILE },
      norwegianBrowser: { ok: true, value: hostileReport("read") },
      where: { ok: true, value: hostileWhere },
      ...overrides,
    };
  }

  it("Escapes every value from every report", () => {
    const page = renderDemo(run(), "nonce-value");
    expect(page).not.toContain(HOSTILE);
    expect(page).toContain(ESCAPED_HOSTILE);
    expect([...page.matchAll(/<script\b/g)]).toHaveLength(1);
  });

  it("Escapes the nonce too, and marks read and failed panels apart", () => {
    const page = renderDemo(run(), '"><b>');
    expect(page).toContain('nonce="&quot;&gt;&lt;b&gt;"');
    expect(page).toContain('<section class="panel read">');
    expect(page).toContain('<section class="panel failed">');
    expect(page).toContain('<span class="tag read">Read</span>');
    expect(page).toContain('<span class="tag failed">Failed</span>');
  });

  it("Shows a where report that could not be read as its error", () => {
    const page = renderDemo(run({ where: { ok: false, error: "The probe threw Error." } }), "n");
    expect(page).toContain("Where the Worker's requests come from");
    expect(page).toContain("The probe threw Error.");
  });

  it("Shows missing fields as words, not blanks", () => {
    const sparse: ProbeReport = {
      ...hostileReport("failed"),
      http: { status: null, server: null, contentType: null, cacheStatus: null, age: null },
      count: null,
      perShip: null,
      results: null,
      market: null,
      subrequests: [],
      notes: [],
      browser: null,
    };
    const page = renderDemo(run({ celebrity: { ok: true, value: sparse } }), "n");
    expect(page).toContain('<span class="none">Not read</span>');
    expect(page).toContain('<span class="none">Not given</span>');
  });

  it("Writes times as h:mmam in UTC until the script rewrites them", () => {
    expect(utcClock("2026-11-29T00:05:00.000Z")).toBe("12:05am UTC");
    expect(utcClock("2026-11-29T09:30:00.000Z")).toBe("9:30am UTC");
    expect(utcClock("2026-11-29T12:00:00.000Z")).toBe("12:00pm UTC");
    expect(utcClock("2026-11-29T15:07:00.000Z")).toBe("3:07pm UTC");
    expect(utcClock("not a time")).toBeNull();
  });

  it("Escapes the five characters HTML gives a meaning, and nothing else", () => {
    expect(escapeHtml(`<a href="x" title='y'>&</a>`)).toBe(
      "&lt;a href=&quot;x&quot; title=&#39;y&#39;&gt;&amp;&lt;/a&gt;",
    );
    expect(escapeHtml("Plain text, 12 ships")).toBe("Plain text, 12 ships");
    expect(
      html`<p>${HOSTILE}</p>
        ${[html`<i>${"&"}</i>`, 3, null]}`
        .toString()
        .replace(/>\s+</g, "><"),
    ).toBe(`<p>${ESCAPED_HOSTILE}</p><i>&amp;</i>3`);
  });
});
