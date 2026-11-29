/**
 * The ItineraryWatch backend Worker.
 *
 * Its routes:
 * - `GET /health` says the Worker is up.
 * - `GET /probe/celebrity` and `GET /probe/norwegian` run one plain-fetch probe of that line's
 *   search and answer its report (backend/src/probe/report.ts).
 * - `GET /probe/celebrity/browser` and `GET /probe/norwegian/browser` run one Browser Rendering
 *   probe of that line's search, through the `BROWSER` binding, and answer its report.
 *
 * - `GET /probe/where` answers which data centre and country the Worker runs in and where its
 *   outgoing requests leave from (backend/src/probe/where.ts). It calls no cruise line.
 * - `GET /demo` runs each of the five probes above once and answers one HTML page of what they read
 *   (backend/src/demo/route.ts), for Terry to open in a browser.
 *
 * Each probe route needs the probe key as a Bearer token (backend/src/probe/key.ts). `/demo` needs
 * it as the password of HTTP Basic, with any user name (backend/src/demo/auth.ts), so that a
 * browser can prompt for it.
 */

import { demo } from "./demo/route";
import { browserPageLoader } from "./probe/browser";
import { probeCelebrity } from "./probe/celebrity";
import { probeCelebrityBrowser } from "./probe/celebrity-browser";
import { refuseWithoutKey } from "./probe/key";
import { probeNorwegian } from "./probe/norwegian";
import { probeNorwegianBrowser } from "./probe/norwegian-browser";
import type { ProbeDeps, ProbeReport } from "./probe/report";
import { probeWhere } from "./probe/where";

const JSON_HEADERS = { "content-type": "application/json" } as const;

/** The methods `/health` answers; HEAD is GET without a body. */
const HEALTH_METHODS = ["GET", "HEAD"] as const;

/** Each probe route and the probe it runs. */
const PROBES: Readonly<Record<string, (deps: ProbeDeps) => Promise<ProbeReport>>> = {
  "/probe/celebrity": probeCelebrity,
  "/probe/norwegian": probeNorwegian,
  "/probe/celebrity/browser": probeCelebrityBrowser,
  "/probe/norwegian/browser": probeNorwegianBrowser,
};

/** The deps a deployed probe uses: the runtime's fetch and clock, and the `BROWSER` binding. */
function liveDeps(env: Env): ProbeDeps {
  return {
    fetch: (input, init) => fetch(input, init),
    now: () => new Date(),
    loadPage: browserPageLoader(env.BROWSER),
  };
}

function json(body: unknown, status: number, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { ...JSON_HEADERS, ...headers },
  });
}

function isHealthMethod(method: string): method is (typeof HEALTH_METHODS)[number] {
  return (HEALTH_METHODS as readonly string[]).includes(method);
}

function health(request: Request): Response {
  if (!isHealthMethod(request.method)) {
    return json({ error: "method_not_allowed" }, 405, { allow: HEALTH_METHODS.join(", ") });
  }
  return json({ status: "ok" }, 200);
}

/**
 * Runs a probe for a request that carries the key. The report is the answer, whether the read
 * succeeded or failed, so the status is 200 either way; the report's `outcome` says which.
 */
async function probe(request: Request, env: Env, run: () => Promise<unknown>): Promise<Response> {
  const refusal = await refuseWithoutKey(request, env.PROBE_KEY);
  if (refusal !== null) {
    return refusal;
  }
  if (request.method !== "GET") {
    return json({ error: "method_not_allowed" }, 405, { allow: "GET" });
  }
  try {
    return json(await run(), 200, { "cache-control": "no-store" });
  } catch {
    // A probe reports every failure it can name. Anything else MUST still answer, without saying
    // more about what went wrong.
    return json({ error: "probe_error" }, 500, { "cache-control": "no-store" });
  }
}

/**
 * Answers one request. `deps` lets a test give the probes recorded responses and page loads; when
 * it is omitted, the live deps are built from `env`.
 */
export async function handle(
  request: Request,
  env: Env,
  deps: ProbeDeps = liveDeps(env),
): Promise<Response> {
  const { pathname } = new URL(request.url);

  if (pathname === "/health") {
    return health(request);
  }

  const run = Object.hasOwn(PROBES, pathname) ? PROBES[pathname] : undefined;
  if (run !== undefined) {
    return probe(request, env, () => run(deps));
  }

  if (pathname === "/probe/where") {
    return probe(request, env, () => probeWhere(request, deps));
  }

  if (pathname === "/demo") {
    return demo(request, env, deps);
  }

  return json({ error: "not_found" }, 404);
}

export default {
  fetch(request, env) {
    return handle(request, env);
  },
} satisfies ExportedHandler<Env>;
