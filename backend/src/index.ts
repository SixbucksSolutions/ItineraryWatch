/**
 * The ItineraryWatch backend Worker.
 *
 * Its routes:
 * - `GET /health` says the Worker is up.
 * - `GET /probe/celebrity` and `GET /probe/norwegian` run one plain-fetch probe of that line's
 *   search and answer its report (backend/src/probe/report.ts). Each needs the probe key
 *   (backend/src/probe/key.ts).
 */

import { probeCelebrity } from "./probe/celebrity";
import { refuseWithoutKey } from "./probe/key";
import { probeNorwegian } from "./probe/norwegian";
import type { ProbeDeps, ProbeReport } from "./probe/report";
import { liveDeps } from "./probe/report";

const JSON_HEADERS = { "content-type": "application/json" } as const;

/** The methods `/health` answers; HEAD is GET without a body. */
const HEALTH_METHODS = ["GET", "HEAD"] as const;

/** Each probe route and the probe it runs. */
const PROBES: Readonly<Record<string, (deps: ProbeDeps) => Promise<ProbeReport>>> = {
  "/probe/celebrity": probeCelebrity,
  "/probe/norwegian": probeNorwegian,
};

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
async function probe(
  request: Request,
  env: Env,
  run: (deps: ProbeDeps) => Promise<ProbeReport>,
  deps: ProbeDeps,
): Promise<Response> {
  const refusal = await refuseWithoutKey(request, env.PROBE_KEY);
  if (refusal !== null) {
    return refusal;
  }
  if (request.method !== "GET") {
    return json({ error: "method_not_allowed" }, 405, { allow: "GET" });
  }
  try {
    return json(await run(deps), 200, { "cache-control": "no-store" });
  } catch {
    // A probe reports every failure it can name. Anything else MUST still answer, without saying
    // more about what went wrong.
    return json({ error: "probe_error" }, 500, { "cache-control": "no-store" });
  }
}

/** Answers one request. `deps` lets a test give the probes recorded responses. */
export async function handle(
  request: Request,
  env: Env,
  deps: ProbeDeps = liveDeps,
): Promise<Response> {
  const { pathname } = new URL(request.url);

  if (pathname === "/health") {
    return health(request);
  }

  const run = Object.hasOwn(PROBES, pathname) ? PROBES[pathname] : undefined;
  if (run !== undefined) {
    return probe(request, env, run, deps);
  }

  return json({ error: "not_found" }, 404);
}

export default {
  fetch(request, env) {
    return handle(request, env);
  },
} satisfies ExportedHandler<Env>;
