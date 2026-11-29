/**
 * The probe key check (the v0.1 epic, docs/epics/v0.1.md): the probe routes' Bearer check, and the
 * one constant-time comparison it shares with the demo page's Basic check (backend/src/demo/auth.ts).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A probe request MUST carry `Authorization: Bearer <key>`, where the key matches the Worker
 *   secret `PROBE_KEY`, or it is refused, so that no one else can use the Worker to call the cruise
 *   lines.
 * - Every comparison with the key MUST go through `keyMatches`, which takes the same time whatever
 *   the key sent: both are hashed with SHA-256 and the digests compared with
 *   `crypto.subtle.timingSafeEqual`, so neither a key's length nor its first differing byte shows
 *   in the timing.
 * - While `PROBE_KEY` is unset or empty, every request MUST be refused.
 * - The key MUST NOT appear in a response or a log line.
 */

const JSON_HEADERS = { "content-type": "application/json" } as const;

async function sha256(text: string): Promise<ArrayBuffer> {
  return crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
}

/** True when `PROBE_KEY` is set to something other than an empty string. */
export function keyIsSet(probeKey: string | undefined): probeKey is string {
  return probeKey !== undefined && probeKey !== "";
}

/**
 * True when `presented` is the key, compared in constant time. An empty `presented`, which stands
 * for no key at all, never matches; it is hashed all the same, so the time taken is the same.
 */
export async function keyMatches(presented: string, probeKey: string): Promise<boolean> {
  const [expected, actual] = await Promise.all([sha256(probeKey), sha256(presented)]);
  const equal = crypto.subtle.timingSafeEqual(expected, actual);
  return presented !== "" && equal;
}

/** The key a Bearer `Authorization` header carries, or null when it carries none. */
function bearerKey(request: Request): string | null {
  const header = request.headers.get("authorization");
  if (header === null) {
    return null;
  }
  const match = /^Bearer (.+)$/.exec(header);
  return match?.[1] ?? null;
}

/**
 * Checks the request's Bearer key against `PROBE_KEY`. Answers the refusal to send, or null when
 * the request MAY go on.
 */
export async function refuseWithoutKey(
  request: Request,
  probeKey: string | undefined,
): Promise<Response | null> {
  if (!keyIsSet(probeKey)) {
    return new Response(JSON.stringify({ error: "probe_disabled" }), {
      status: 503,
      headers: JSON_HEADERS,
    });
  }

  if (await keyMatches(bearerKey(request) ?? "", probeKey)) {
    return null;
  }

  return new Response(JSON.stringify({ error: "unauthorized" }), {
    status: 401,
    headers: { ...JSON_HEADERS, "www-authenticate": 'Bearer realm="probe"' },
  });
}
