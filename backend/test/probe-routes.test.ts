import { describe, expect, it } from "vitest";
import { handle } from "../src/index";
import type { ProbeDeps, ProbeReport } from "../src/probe/report";

const BASE = "https://itinerarywatch.example";
const KEY = "a-test-key-that-is-not-a-real-one";
const ROUTES = ["/probe/celebrity", "/probe/norwegian"];

/** Deps whose fetch fails the test if a probe calls out: no route test reaches a cruise line. */
function noNetwork(): ProbeDeps & { calls: string[] } {
  const calls: string[] = [];
  return {
    calls,
    fetch: (input) => {
      calls.push(input);
      return Promise.resolve(new Response("No network in tests", { status: 599 }));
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
    for (const env of [{}, { PROBE_KEY: "" }] satisfies Env[]) {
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
    const response = await handle(
      new Request(`${BASE}${route}`, { headers }),
      { PROBE_KEY: KEY },
      deps,
    );
    expect(response.status).toBe(401);
    expect(response.headers.get("www-authenticate")).toBe('Bearer realm="probe"');
    const body = await response.text();
    expect(body).toBe(JSON.stringify({ error: "unauthorized" }));
    expect(body).not.toContain(KEY);
    expect(deps.calls).toEqual([]);
  });

  it("Answers 405 to a method other than GET when the key is right", async () => {
    const response = await call(
      route,
      { PROBE_KEY: KEY },
      { authorization: `Bearer ${KEY}` },
      "POST",
    );
    expect(response.status).toBe(405);
    expect(response.headers.get("allow")).toBe("GET");
  });

  it("Answers 200 with a report when the key is right", async () => {
    const response = await call(
      route,
      { PROBE_KEY: KEY },
      {
        authorization: `Bearer ${KEY}`,
      },
    );
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("application/json");
    expect(response.headers.get("cache-control")).toBe("no-store");
    const report = await response.json<ProbeReport>();
    expect(report.line).toBe(route.slice("/probe/".length));
    expect(report.method).toBe("plain_fetch");
    expect(["read", "failed"]).toContain(report.outcome);
    expect(JSON.stringify(report)).not.toContain(KEY);
  });
});

describe("A probe that throws", () => {
  it.each(ROUTES)("Answers %s with 500 and no detail", async (route) => {
    const deps: ProbeDeps = {
      fetch: () => Promise.reject(new Error("Unreachable in this test")),
      now: () => {
        throw new Error("A clock that fails");
      },
    };
    const response = await handle(
      new Request(`${BASE}${route}`, { headers: { authorization: `Bearer ${KEY}` } }),
      { PROBE_KEY: KEY },
      deps,
    );
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({ error: "probe_error" });
  });
});

describe("Paths beside the probe routes", () => {
  it.each(["/probe", "/probe/", "/probe/royal", "/probe/celebrity/", "/probe/toString"])(
    "Answers %s with 404",
    async (path) => {
      const response = await call(
        path,
        { PROBE_KEY: KEY },
        {
          authorization: `Bearer ${KEY}`,
        },
      );
      expect(response.status).toBe(404);
    },
  );
});
