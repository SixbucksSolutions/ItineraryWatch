/**
 * The demo page's key check (E0.1-T04-S01): HTTP Basic, with the probe key as the password, so that
 * Terry can open the page in a browser, which prompts for it.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * - A request MUST carry `Authorization: Basic <base64 of user:password>`, where the password is the
 *   Worker secret `PROBE_KEY`. The user name is ignored, whatever it is.
 * - The password MUST be compared through `keyMatches` (backend/src/probe/key.ts), in constant time.
 * - While `PROBE_KEY` is unset or empty, every request MUST be refused with 503, and MUST NOT be
 *   answered with a `WWW-Authenticate` prompt, since no password could be right.
 * - A missing, malformed or wrong `Authorization` header MUST be refused with 401 and the Basic
 *   prompt.
 * - Neither the key nor the `Authorization` header MAY appear in a response or a log line.
 */

import { keyIsSet, keyMatches } from "../probe/key";

/** The prompt a browser shows for the password. */
export const DEMO_CHALLENGE = 'Basic realm="ItineraryWatch demo", charset="UTF-8"';

const TEXT_HEADERS = {
  "content-type": "text/plain; charset=utf-8",
  "cache-control": "no-store",
  "x-content-type-options": "nosniff",
} as const;

/** A Basic `Authorization` value: the scheme, case-insensitive, and one token of base64. */
const BASIC = /^basic +([A-Za-z0-9+/]+={0,2})$/i;

/**
 * The password a Basic `Authorization` header carries, or null when the header is missing or
 * malformed: another scheme, base64 that does not decode, bytes that are not UTF-8, or no colon.
 */
export function basicPassword(header: string | null): string | null {
  if (header === null) {
    return null;
  }
  const match = BASIC.exec(header.trim());
  const token = match?.[1];
  if (token === undefined) {
    return null;
  }
  let decoded: string;
  try {
    const bytes = Uint8Array.from(atob(token), (char) => char.charCodeAt(0));
    decoded = new TextDecoder("utf-8", { fatal: true, ignoreBOM: false }).decode(bytes);
  } catch {
    return null;
  }
  const colon = decoded.indexOf(":");
  return colon === -1 ? null : decoded.slice(colon + 1);
}

/**
 * Checks the request's Basic password against `PROBE_KEY`. Answers the refusal to send, or null
 * when the request MAY go on.
 */
export async function refuseWithoutBasicKey(
  request: Request,
  probeKey: string | undefined,
): Promise<Response | null> {
  if (!keyIsSet(probeKey)) {
    return new Response("The demo is disabled: the Worker's probe key is not set.\n", {
      status: 503,
      headers: TEXT_HEADERS,
    });
  }

  const password = basicPassword(request.headers.get("authorization")) ?? "";
  if (await keyMatches(password, probeKey)) {
    return null;
  }

  return new Response("Sign in with the probe key as the password; any user name will do.\n", {
    status: 401,
    headers: { ...TEXT_HEADERS, "www-authenticate": DEMO_CHALLENGE },
  });
}
