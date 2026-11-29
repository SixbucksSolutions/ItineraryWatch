import { describe, expect, it } from "vitest";
import { handle } from "../src/index";
import type { ProbeDeps } from "../src/probe/report";
import type { WhereReport } from "../src/probe/where";
import {
  AKAMAI_URL,
  HTTPBIN_URL,
  incomingPlace,
  parseAkamai,
  parseHttpbin,
  parseTrace,
  probeWhere,
  TRACE_URL,
} from "../src/probe/where";
import { noLoadPage, testEnv } from "./browser-page";

// RFC 2119 keywords; the capitals are load-bearing. No test here reaches the network: the trace is
// a constructed body from a fake `fetch`, with values from the documentation ranges.

const BASE = "https://itinerarywatch.example";
const KEY = "a-test-key-that-is-not-a-real-one";
const ROUTE = "/probe/where";
const NOW = new Date("2026-11-29T19:30:00.000Z");

/** A trace body shaped like Cloudflare's, with fake values and keys the report MUST NOT keep. */
const TRACE_BODY = [
  "fl=1f1",
  "h=www.cloudflare.com",
  "ip=192.0.2.1",
  "ts=1796000000.123",
  "visit_scheme=https",
  "uag=Mozilla/5.0 (fake)",
  "colo=IAD",
  "sliver=none",
  "http=http/2",
  "loc=US",
  "tls=TLSv1.3",
  "sni=plaintext",
  "warp=off",
  "gateway=off",
  "rbi=off",
  "kex=X25519",
  "",
].join("\n");

/** A body shaped like Akamai's debug page, with fake values from the documentation ranges. */
const AKAMAI_BODY = [
  "Client-IP: 192.0.2.7",
  "Location: Ashburn, VA, US",
  "Network: AS64496 Example Network",
  "X-Forwarded-For: 198.51.100.9",
  "User-Agent: Example/1.0",
  "",
].join("\n");

/** The same page when no X-Forwarded-For arrived. */
const AKAMAI_BODY_NO_XFF = AKAMAI_BODY.replace("X-Forwarded-For: 198.51.100.9\n", "");

/** A body shaped like httpbin's `/anything`, with fake values. */
const HTTPBIN_BODY = JSON.stringify({
  args: {},
  headers: {
    Accept: "*/*",
    "Cf-Connecting-Ip": "192.0.2.56",
    "Cf-Ipcountry": "US",
    "Cf-Worker": "example.workers.dev",
    Host: "httpbin.org",
    "User-Agent": "Example/1.0",
    Via: "1.1 example",
    "X-Forwarded-For": "192.0.2.55, 2001:db8::1",
    "X-Other-Header": "not-kept",
  },
  method: "GET",
  origin: "192.0.2.55",
  url: "https://httpbin.org/anything",
});

interface Call {
  readonly url: string;
  readonly init: RequestInit | undefined;
}

interface FakeDeps extends ProbeDeps {
  readonly calls: Call[];
}

type Answer = (nthCallToThisUrl: number) => Response | Promise<Response>;

/** The answers each outside service gets by default. The Akamai URL's second call has no XFF. */
function defaults(): Record<string, Answer> {
  return {
    [TRACE_URL]: () => new Response(TRACE_BODY, { status: 200 }),
    [AKAMAI_URL]: (n) => new Response(n === 0 ? AKAMAI_BODY : AKAMAI_BODY_NO_XFF, { status: 200 }),
    [HTTPBIN_URL]: () => new Response(HTTPBIN_BODY, { status: 200 }),
  };
}

/** Deps whose fetch answers by URL and records each call; any other URL answers 599. */
function fakeDeps(overrides: Record<string, Answer> = {}): FakeDeps {
  const answers = { ...defaults(), ...overrides };
  const counts = new Map<string, number>();
  const calls: Call[] = [];
  return {
    calls,
    fetch: (input, init) => {
      calls.push({ url: input, init });
      const n = counts.get(input) ?? 0;
      counts.set(input, n + 1);
      const answer = Object.hasOwn(answers, input) ? answers[input] : undefined;
      try {
        return Promise.resolve(answer?.(n) ?? new Response("Not a service", { status: 599 }));
      } catch (error) {
        return Promise.reject(error instanceof Error ? error : new Error("Failed"));
      }
    },
    loadPage: noLoadPage,
    now: () => NOW,
  };
}

function authorized(method = "GET"): Request {
  return new Request(`${BASE}${ROUTE}`, {
    method,
    headers: { authorization: `Bearer ${KEY}` },
  });
}

describe("GET /probe/where, the key", () => {
  it("Refuses every request with 503 while PROBE_KEY is unset", async () => {
    for (const env of [testEnv(), testEnv("")]) {
      const deps = fakeDeps();
      const response = await handle(authorized(), env, deps);
      expect(response.status).toBe(503);
      expect(await response.json()).toEqual({ error: "probe_disabled" });
      expect(deps.calls).toEqual([]);
    }
  });

  it.each([
    ["no Authorization header", {}],
    ["a wrong key", { authorization: "Bearer not-the-key" }],
    ["a longer key with the right prefix", { authorization: `Bearer ${KEY}x` }],
    ["the key without the Bearer scheme", { authorization: KEY }],
    ["an empty bearer", { authorization: "Bearer " }],
  ])(
    "Refuses %s with 401 and makes no request",
    async (_label, headers: Record<string, string>) => {
      const deps = fakeDeps();
      const response = await handle(
        new Request(`${BASE}${ROUTE}`, { headers }),
        testEnv(KEY),
        deps,
      );
      expect(response.status).toBe(401);
      expect(response.headers.get("www-authenticate")).toBe('Bearer realm="probe"');
      const body = await response.text();
      expect(body).toBe(JSON.stringify({ error: "unauthorized" }));
      expect(body).not.toContain(KEY);
      expect(deps.calls).toEqual([]);
    },
  );

  it.each(["POST", "PUT", "DELETE", "PATCH"])(
    "Answers 405 to a %s when the key is right, without a request",
    async (method) => {
      const deps = fakeDeps();
      const response = await handle(authorized(method), testEnv(KEY), deps);
      expect(response.status).toBe(405);
      expect(response.headers.get("allow")).toBe("GET");
      expect(deps.calls).toEqual([]);
    },
  );

  it("Answers 500 and no detail when the probe throws", async () => {
    const deps: ProbeDeps = {
      fetch: () => Promise.reject(new Error("Unreachable in this test")),
      loadPage: noLoadPage,
      now: () => {
        throw new Error("A clock that fails");
      },
    };
    const response = await handle(authorized(), testEnv(KEY), deps);
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({ error: "probe_error" });
  });
});

describe("GET /probe/where, the report", () => {
  it("Answers 200 no-store JSON with each service's facts and the clock's time", async () => {
    const deps = fakeDeps();
    const response = await handle(authorized(), testEnv(KEY), deps);
    expect(response.status).toBe(200);
    expect(response.headers.get("cache-control")).toBe("no-store");
    const report = await response.json<WhereReport>();
    expect(report.fetchedAt).toBe("2026-11-29T19:30:00.000Z");
    expect(report.egress).toEqual({ ip: "192.0.2.1", colo: "IAD", loc: "US", warp: "off" });
    expect(report.egressError).toBeNull();
    expect(report.akamai).toEqual({
      clientIp: "192.0.2.7",
      location: "Ashburn, VA, US",
      network: "AS64496 Example Network",
      xForwardedFor: "198.51.100.9",
    });
    expect(report.akamaiError).toBeNull();
    expect(report.akamaiWithoutXff).toEqual({
      clientIp: "192.0.2.7",
      location: "Ashburn, VA, US",
      network: "AS64496 Example Network",
      xForwardedFor: null,
      xffArrived: false,
    });
    expect(report.akamaiWithoutXffError).toBeNull();
    expect(report.httpbin?.headerNames).toContain("X-Forwarded-For");
    expect(report.httpbinError).toBeNull();
    expect(isStringOrNull(report.incoming.colo)).toBe(true);
    expect(isStringOrNull(report.incoming.country)).toBe(true);
    expect(report.notes.every((note) => /^[A-Z]/u.test(note))).toBe(true);
  });

  it("Makes exactly four fetches, one to the trace, two to Akamai and one to httpbin, each no-store, with a timeout and no retry, and none to a cruise line", async () => {
    const deps = fakeDeps();
    await handle(authorized(), testEnv(KEY), deps);
    expect(deps.calls.map((call) => call.url).toSorted()).toEqual(
      [TRACE_URL, AKAMAI_URL, AKAMAI_URL, HTTPBIN_URL].toSorted(),
    );
    expect(TRACE_URL).toBe("https://www.cloudflare.com/cdn-cgi/trace");
    expect(AKAMAI_URL).toBe("https://whatismyip.akamai.com/advanced?debug");
    expect(HTTPBIN_URL).toBe("https://httpbin.org/anything?show_env=1");
    for (const call of deps.calls) {
      expect(call.init?.cache, call.url).toBe("no-store");
      expect(call.init?.method, call.url).toBe("GET");
      expect(call.init?.signal, call.url).toBeInstanceOf(AbortSignal);
    }
    expect(deps.calls.some((made) => /ncl\.com|celebritycruises\.com/u.test(made.url))).toBe(false);
  });

  it("Builds every outgoing request from scratch: none carries the key or any incoming header", async () => {
    const incoming = new Request(`${BASE}${ROUTE}`, {
      headers: {
        authorization: `Bearer ${KEY}`,
        cookie: "session=SECRET-COOKIE",
        "x-forwarded-for": "203.0.113.77",
        "x-custom-header": "SECRET-CUSTOM",
        "cf-connecting-ip": "203.0.113.78",
        "user-agent": "Incoming-Agent/9",
      },
    });
    const deps = fakeDeps();
    const response = await handle(incoming, testEnv(KEY), deps);
    expect(response.status).toBe(200);
    expect(deps.calls).toHaveLength(4);

    const incomingNames = [
      "authorization",
      "cookie",
      "x-forwarded-for",
      "x-custom-header",
      "cf-connecting-ip",
      "user-agent",
    ];
    for (const call of deps.calls) {
      const headers = new Headers(call.init?.headers);
      const sent = [...headers].map(([name, value]) => `${name}: ${value}`).join("\n");
      expect(sent, call.url).not.toContain(KEY);
      expect(sent, call.url).not.toContain("SECRET");
      expect(sent, call.url).not.toContain("203.0.113");
      expect(sent, call.url).not.toContain("Incoming-Agent");
      for (const name of incomingNames) {
        expect(headers.has(name), `${call.url} ${name}`).toBe(false);
      }
      expect(call.url).not.toContain(KEY);
      expect(call.init?.body ?? null, call.url).toBeNull();
    }
  });

  it("Sets no X-Forwarded-For or other address header on any outgoing request", async () => {
    const deps = fakeDeps();
    await handle(authorized(), testEnv(KEY), deps);
    const address = [
      "x-forwarded-for",
      "x-real-ip",
      "forwarded",
      "via",
      "cf-connecting-ip",
      "true-client-ip",
    ];
    for (const call of deps.calls) {
      const headers = new Headers(call.init?.headers);
      for (const name of address) {
        expect(headers.has(name), `${call.url} ${name}`).toBe(false);
      }
    }
  });

  it("Does not put the key, a raw body or any trace line but the four kept in the answer", async () => {
    const response = await handle(authorized(), testEnv(KEY), fakeDeps());
    const text = await response.text();
    expect(text).not.toContain(KEY);
    for (const dropped of [
      "www.cloudflare.com",
      "Mozilla",
      "TLSv1.3",
      "1796000000",
      "X25519",
      "Example/1.0",
      "not-kept",
    ]) {
      expect(text).not.toContain(dropped);
    }
  });

  it("Gives the trace null and says why on a non-200, and still reports the others", async () => {
    const deps = fakeDeps({ [TRACE_URL]: () => new Response("Down", { status: 503 }) });
    const report = await probeWhere(new Request(`${BASE}${ROUTE}`), deps);
    expect(report.egress).toBeNull();
    expect(report.egressError).toBe("The trace answered 503 instead of 200.");
    expect(report.akamai).not.toBeNull();
    expect(report.akamaiWithoutXff).not.toBeNull();
    expect(report.httpbin).not.toBeNull();
    expect(deps.calls.filter((call) => call.url === TRACE_URL)).toHaveLength(1);
  });

  it("Gives the trace null and says why when its request throws, and still reports the others", async () => {
    const deps = fakeDeps({
      [TRACE_URL]: () => {
        throw new TypeError("Network connection lost");
      },
    });
    const report = await probeWhere(new Request(`${BASE}${ROUTE}`), deps);
    expect(report.egress).toBeNull();
    expect(report.egressError).toBe("The trace request threw TypeError before any response.");
    expect(report.egressError).not.toContain("Network connection lost");
    expect(report.akamai).not.toBeNull();
    expect(report.httpbin).not.toBeNull();
    expect(deps.calls.filter((call) => call.url === TRACE_URL)).toHaveLength(1);
  });

  it("Gives the trace null when its body cannot be read", async () => {
    const body = new ReadableStream<Uint8Array>({
      start(controller) {
        controller.error(new Error("Cut off"));
      },
    });
    const deps = fakeDeps({ [TRACE_URL]: () => new Response(body, { status: 200 }) });
    const report = await probeWhere(new Request(`${BASE}${ROUTE}`), deps);
    expect(report.egress).toBeNull();
    expect(report.egressError).toBe("The trace's body could not be read.");
  });

  it("Reports each failing service by itself, without a 500 and without hiding the others", async () => {
    const deps = fakeDeps({
      [AKAMAI_URL]: (n) =>
        n === 0
          ? new Response("Down", { status: 502 })
          : new Response(AKAMAI_BODY, { status: 200 }),
      [HTTPBIN_URL]: () => new Response("<html>not json</html>", { status: 200 }),
    });
    const response = await handle(authorized(), testEnv(KEY), deps);
    expect(response.status).toBe(200);
    const report = await response.json<WhereReport>();
    expect(report.egress).not.toBeNull();
    expect(report.akamai).toBeNull();
    expect(report.akamaiError).toBe("The Akamai request answered 502 instead of 200.");
    expect(report.akamaiWithoutXff?.xffArrived).toBe(true);
    expect(report.akamaiWithoutXffError).toBeNull();
    expect(report.httpbin).toBeNull();
    expect(report.httpbinError).toBe(
      "The httpbin request answered 200 with a body that is not its JSON.",
    );
  });

  it("Names the failing Akamai request without X-Forwarded-For, and httpbin's throw, in their own errors", async () => {
    const deps = fakeDeps({
      [AKAMAI_URL]: (n) => {
        if (n === 1) {
          throw new TypeError("Reset");
        }
        return new Response(AKAMAI_BODY, { status: 200 });
      },
      [HTTPBIN_URL]: () => new Response("Down", { status: 500 }),
    });
    const report = await probeWhere(new Request(`${BASE}${ROUTE}`), deps);
    expect(report.akamai).not.toBeNull();
    expect(report.akamaiWithoutXff).toBeNull();
    expect(report.akamaiWithoutXffError).toBe(
      "The Akamai request without X-Forwarded-For request threw TypeError before any response.",
    );
    expect(report.httpbinError).toBe("The httpbin request answered 500 instead of 200.");
  });
});

function isStringOrNull(value: unknown): boolean {
  return value === null || typeof value === "string";
}

describe("parseTrace", () => {
  it("Keeps ip, colo, loc and warp from a trace body", () => {
    expect(parseTrace(TRACE_BODY)).toEqual({
      ip: "192.0.2.1",
      colo: "IAD",
      loc: "US",
      warp: "off",
    });
  });

  it("Keeps only those four keys", () => {
    expect(Object.keys(parseTrace(TRACE_BODY)).toSorted()).toEqual(["colo", "ip", "loc", "warp"]);
  });

  it("Gives null for a key the trace lacks", () => {
    expect(parseTrace("ip=192.0.2.1\ncolo=IAD\n")).toEqual({
      ip: "192.0.2.1",
      colo: "IAD",
      loc: null,
      warp: null,
    });
  });

  it("Gives all nulls for an empty body or lines without an equals sign", () => {
    const none = { ip: null, colo: null, loc: null, warp: null };
    expect(parseTrace("")).toEqual(none);
    expect(parseTrace("no equals here\n=nokey\n")).toEqual(none);
  });

  it("Reads a value that holds an equals sign whole, and tolerates CRLF line ends", () => {
    expect(parseTrace("ip=192.0.2.1\r\ncolo=A=B\r\n").colo).toBe("A=B");
    expect(parseTrace("ip=192.0.2.1\r\n").ip).toBe("192.0.2.1");
  });
});

describe("parseAkamai", () => {
  it("Reads the page's <br>-separated HTML, keeping the client's Location over the server's", () => {
    // Constructed in the layout seen from the host on 2026-11-29, with documentation-range addresses.
    const html =
      "<html><br>Client-IP: 192.0.2.7<br>Location: LONDON, GB<br>Network: AS 13335<br><br><br><hr><br>" +
      "Akamai Server IP: 198.51.100.1/198.51.100.2<br>Location: CHICAGO, IL, US<br>Network: AS 20940<br>" +
      "<br>X-Forwarded-For: 2001:db8::103<br>Accept: */*<br></html>";
    expect(parseAkamai(html)).toEqual({
      clientIp: "192.0.2.7",
      location: "LONDON, GB",
      network: "AS 13335",
      xForwardedFor: "2001:db8::103",
    });
  });

  it("Reads Client-IP, Location, Network and the echoed X-Forwarded-For", () => {
    expect(parseAkamai(AKAMAI_BODY)).toEqual({
      clientIp: "192.0.2.7",
      location: "Ashburn, VA, US",
      network: "AS64496 Example Network",
      xForwardedFor: "198.51.100.9",
    });
  });

  it("Is null for a line Akamai did not send", () => {
    expect(parseAkamai(AKAMAI_BODY_NO_XFF).xForwardedFor).toBeNull();
    expect(parseAkamai("")).toEqual({
      clientIp: null,
      location: null,
      network: null,
      xForwardedFor: null,
    });
  });

  it("Matches loosely: any case, spaces for hyphens, an equals sign, CRLF and an IPv6 address", () => {
    const body =
      "client ip = 2001:db8::7\r\nLOCATION: Example City\r\nnetwork=AS64496\r\nx-forwarded-for: 2001:db8::1, 192.0.2.9\r\n";
    expect(parseAkamai(body)).toEqual({
      clientIp: "2001:db8::7",
      location: "Example City",
      network: "AS64496",
      xForwardedFor: "2001:db8::1, 192.0.2.9",
    });
  });

  it("Keeps only the first of a repeated line and nothing else of the body", () => {
    const facts = parseAkamai("Client-IP: 192.0.2.1\nClient-IP: 192.0.2.2\nCookie: SECRET\n");
    expect(facts.clientIp).toBe("192.0.2.1");
    expect(JSON.stringify(facts)).not.toContain("SECRET");
  });
});

describe("parseHttpbin", () => {
  it("Reports httpbin's origin, the forwarded chain, and null when it is missing", () => {
    expect(parseHttpbin(HTTPBIN_BODY)?.origin).toBe("192.0.2.55");
    const chain = JSON.stringify({ headers: {}, origin: "2001:db8::103, 192.0.2.9" });
    expect(parseHttpbin(chain)?.origin).toBe("2001:db8::103, 192.0.2.9");
    expect(parseHttpbin(JSON.stringify({ headers: {} }))?.origin).toBeNull();
  });

  it("Gives every received header's name, sorted, and the seven kept values", () => {
    const facts = parseHttpbin(HTTPBIN_BODY);
    expect(facts?.headerNames).toEqual([
      "Accept",
      "Cf-Connecting-Ip",
      "Cf-Ipcountry",
      "Cf-Worker",
      "Host",
      "User-Agent",
      "Via",
      "X-Forwarded-For",
      "X-Other-Header",
    ]);
    expect(facts?.values).toEqual({
      "X-Forwarded-For": "192.0.2.55, 2001:db8::1",
      "Cf-Connecting-Ip": "192.0.2.56",
      "Cf-Worker": "example.workers.dev",
      "Cf-Ipcountry": "US",
      "X-Real-Ip": null,
      Forwarded: null,
      Via: "1.1 example",
    });
  });

  it("Finds a kept header whatever the case of its name", () => {
    const body = JSON.stringify({
      headers: { "x-real-ip": "192.0.2.3", FORWARDED: "for=192.0.2.4" },
    });
    const facts = parseHttpbin(body);
    expect(facts?.values["X-Real-Ip"]).toBe("192.0.2.3");
    expect(facts?.values.Forwarded).toBe("for=192.0.2.4");
  });

  it("Is null for a body that is not httpbin's JSON", () => {
    expect(parseHttpbin("<html></html>")).toBeNull();
    expect(parseHttpbin("[]")).toBeNull();
    expect(parseHttpbin("{}")).toBeNull();
    expect(parseHttpbin('{"headers":[]}')).toBeNull();
  });
});

describe("incomingPlace", () => {
  it("Is null for both when the request carries no cf", () => {
    // oxlint-disable-next-line unicorn/no-useless-undefined -- The parameter is required, and a request without cf carries undefined.
    expect(incomingPlace(undefined)).toEqual({ colo: null, country: null });
  });

  it("Reads the colo and the country of an incoming request's cf", () => {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- A fake cf with only the fields the reader reads.
    const cf = { colo: "IAD", country: "US" } as unknown as IncomingRequestCfProperties;
    expect(incomingPlace(cf)).toEqual({ colo: "IAD", country: "US" });
  });

  it("Is null for a country the cf lacks", () => {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- A fake cf with only the fields the reader reads.
    const cf = { colo: "IAD" } as unknown as IncomingRequestCfProperties;
    expect(incomingPlace(cf)).toEqual({ colo: "IAD", country: null });
  });
});
