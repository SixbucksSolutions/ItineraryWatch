/**
 * The demo route, `GET /demo` (E0.1-T04-S01): one load runs every probe once and answers the page.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A request MUST pass the Basic key check (backend/src/demo/auth.ts) before anything else, and no
 *   probe MAY run for a request that does not.
 * - Only GET MAY run the probes. Every other method, HEAD included, MUST answer 405 with
 *   `Allow: GET`, since a HEAD would call the cruise lines for a page no one sees.
 * - One load MUST run `probeCelebrity`, `probeNorwegian`, `probeCelebrityBrowser`,
 *   `probeNorwegianBrowser` and `probeWhere` exactly once each, through the deps the Worker's
 *   `handle` was given, at the same time, with no retries. Each probe keeps its own limits (D23), and
 *   the route MUST NOT make any request of its own.
 * - A probe that throws MUST show as an error in its own panel and MUST NOT hide the others. The
 *   error MUST name only the error's type, never its message.
 * - Nothing here MAY write to `console`, and the response MUST NOT echo the key or the
 *   `Authorization` header.
 * - The answer MUST NOT be cached, indexed or framed, and MUST NOT refresh itself.
 */

import { probeCelebrity } from "../probe/celebrity";
import { probeCelebrityBrowser } from "../probe/celebrity-browser";
import { probeNorwegian } from "../probe/norwegian";
import { probeNorwegianBrowser } from "../probe/norwegian-browser";
import type { ProbeDeps } from "../probe/report";
import { probeWhere } from "../probe/where";
import { refuseWithoutBasicKey } from "./auth";
import { renderDemo } from "./render";
import type { Settled } from "./render";

/** The page's Content Security Policy, allowing only its own style and script, by nonce. */
export function demoCsp(nonce: string): string {
  return [
    "default-src 'none'",
    `style-src 'nonce-${nonce}'`,
    `script-src 'nonce-${nonce}'`,
    "img-src 'none'",
    "connect-src 'none'",
    "frame-ancestors 'none'",
    "base-uri 'none'",
    "form-action 'none'",
  ].join("; ");
}

/** The headers every demo page carries, whatever the probes read. */
function pageHeaders(nonce: string): Record<string, string> {
  return {
    "content-type": "text/html; charset=utf-8",
    "cache-control": "no-store",
    "x-robots-tag": "noindex",
    "referrer-policy": "no-referrer",
    "x-content-type-options": "nosniff",
    "content-security-policy": demoCsp(nonce),
  };
}

/** Runs one probe, catching what it throws as an error for its panel. */
async function settle<T>(run: () => Promise<T>): Promise<Settled<T>> {
  try {
    return { ok: true, value: await run() };
  } catch (error) {
    const name = error instanceof Error ? error.name : "a value that is not an Error";
    return { ok: false, error: `The probe threw ${name} before it could report.` };
  }
}

/** When the run started: the deps' clock, or the runtime's when that clock throws. */
function startTime(deps: ProbeDeps): string {
  try {
    return deps.now().toISOString();
  } catch {
    return new Date().toISOString();
  }
}

/** Answers `/demo`: the key check, the method check, then one run of every probe and its page. */
export async function demo(request: Request, env: Env, deps: ProbeDeps): Promise<Response> {
  const refusal = await refuseWithoutBasicKey(request, env.PROBE_KEY);
  if (refusal !== null) {
    return refusal;
  }
  if (request.method !== "GET") {
    return new Response("Method not allowed: the demo page answers GET only.\n", {
      status: 405,
      headers: {
        allow: "GET",
        "content-type": "text/plain; charset=utf-8",
        "cache-control": "no-store",
      },
    });
  }

  const startedAt = startTime(deps);
  const [celebrity, celebrityBrowser, norwegian, norwegianBrowser, where] = await Promise.all([
    settle(() => probeCelebrity(deps)),
    settle(() => probeCelebrityBrowser(deps)),
    settle(() => probeNorwegian(deps)),
    settle(() => probeNorwegianBrowser(deps)),
    settle(() => probeWhere(request, deps)),
  ]);

  const nonce = crypto.randomUUID();
  const page = renderDemo(
    { startedAt, celebrity, celebrityBrowser, norwegian, norwegianBrowser, where },
    nonce,
  );
  return new Response(page, { status: 200, headers: pageHeaders(nonce) });
}
