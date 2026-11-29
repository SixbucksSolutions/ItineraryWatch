/**
 * The probe routes' key check (the v0.1 epic, docs/epics/v0.1.md).
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A request MUST carry `Authorization: Bearer <key>`, where the key matches the Worker secret
 *   `PROBE_KEY`, or it is refused, so that no one else can use the Worker to call the cruise lines.
 * - The comparison MUST take the same time whatever the key sent: both are hashed with SHA-256 and
 *   the digests compared with `crypto.subtle.timingSafeEqual`, so neither a key's length nor its
 *   first differing byte shows in the timing.
 * - While `PROBE_KEY` is unset or empty, every request MUST be refused.
 * - The key MUST NOT appear in a response or a log line.
 */

const JSON_HEADERS = { "content-type": "application/json" } as const;

async function sha256(text: string): Promise<ArrayBuffer> {
  return crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
}

/** The key the request carries, or null when it carries none. */
function presentedKey(request: Request): string | null {
  const header = request.headers.get("authorization");
  if (header === null) {
    return null;
  }
  const match = /^Bearer (.+)$/u.exec(header);
  return match?.[1] ?? null;
}

/**
 * Checks the request's key against `PROBE_KEY`. Answers the refusal to send, or null when the
 * request MAY go on.
 */
export async function refuseWithoutKey(
  request: Request,
  probeKey: string | undefined,
): Promise<Response | null> {
  if (probeKey === undefined || probeKey === "") {
    return new Response(JSON.stringify({ error: "probe_disabled" }), {
      status: 503,
      headers: JSON_HEADERS,
    });
  }

  const presented = presentedKey(request) ?? "";
  const [expected, actual] = await Promise.all([sha256(probeKey), sha256(presented)]);

  if (presented !== "" && crypto.subtle.timingSafeEqual(expected, actual)) {
    return null;
  }

  return new Response(JSON.stringify({ error: "unauthorized" }), {
    status: 401,
    headers: { ...JSON_HEADERS, "www-authenticate": 'Bearer realm="probe"' },
  });
}
