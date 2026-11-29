/**
 * The "where" probe (E0.1-T03-S02, docs/epics/v0.1.md): which data centre and country the Worker
 * runs in, and where its outgoing requests leave from, as three outside services see them.
 *
 * RFC 2119 keywords; the capitals are load-bearing.
 *
 * It exists to set against Norwegian's redirect of the Worker's plain request to its UK market
 * (`/uk/en/`, proof runs 1 to 5 on 2026-11-29): if the Worker, or its egress, is placed outside the
 * US, that is a candidate cause. Nothing here is proven about the redirect; it only reports places.
 *
 * - The probe MUST NOT call any cruise line. It makes exactly four outgoing requests, one to each of
 *   Cloudflare's trace (`https://www.cloudflare.com/cdn-cgi/trace`), Akamai's
 *   `https://whatismyip.akamai.com/advanced?debug` (twice, the second with `X-Forwarded-For`
 *   deleted) and `https://httpbin.org/anything`, each through `deps.fetch` with `cache: "no-store"`,
 *   no retries and a 10 second timeout.
 * - **Every outgoing request MUST be built from scratch.** None MAY carry any header of the
 *   incoming request, above all `Authorization`, which holds the probe key, and none MAY set
 *   `X-Forwarded-For` or any other address header to a value (D33: no spoofing a visitor's
 *   location). The second Akamai request MAY delete `X-Forwarded-For` from its own fresh headers;
 *   the runtime may add one back after the probe.
 * - It MUST keep only what each service's parse names (the trace's `ip`, `colo`, `loc` and `warp`;
 *   Akamai's client IP, location, network and echoed `X-Forwarded-For`; httpbin's header names, and
 *   the values of seven address-related headers), each null when missing, and MUST NOT report a
 *   raw body.
 * - Each request MUST report its own error, briefly: a status other than 200, a throw, a body it
 *   cannot read or a body it cannot parse gives null facts and an error, and MUST NOT make the
 *   route fail or hide the others.
 */

import type { ProbeDeps } from "./report";

/** Cloudflare's trace of the request as its edge sees it, which names the egress. */
export const TRACE_URL = "https://www.cloudflare.com/cdn-cgi/trace";

/** How long the one trace request MAY take. */
const TRACE_TIMEOUT_MS = 10_000;

/** The trace keys the report keeps. */
const KEPT_KEYS = ["ip", "colo", "loc", "warp"] as const;

/** Where the request that reached this Worker entered Cloudflare's network. */
export interface Incoming {
  /** The IATA code of the data centre that took the request, from `request.cf.colo`. */
  readonly colo: string | null;
  /** The country the request came from, from `request.cf.country`. */
  readonly country: string | null;
}

/** What Cloudflare's trace says about the Worker's own outgoing request. */
export interface Egress {
  readonly ip: string | null;
  readonly colo: string | null;
  readonly loc: string | null;
  readonly warp: string | null;
}

/** True for the `cf` an incoming request carries, which names the data centre. */
function isIncoming(cf: unknown): cf is IncomingRequestCfProperties {
  return typeof cf === "object" && cf !== null && "colo" in cf && typeof cf.colo === "string";
}

/** The place the request entered, each field null when the runtime gave none. */
export function incomingPlace(cf: Request["cf"]): Incoming {
  if (!isIncoming(cf)) {
    return { colo: null, country: null };
  }
  return {
    colo: cf.colo,
    country: typeof cf.country === "string" ? cf.country : null,
  };
}

/** The four kept keys from a trace's `key=value` lines, each null when missing. */
export function parseTrace(body: string): Egress {
  const found = new Map<string, string>();
  for (const line of body.split("\n")) {
    const at = line.indexOf("=");
    if (at <= 0) {
      continue;
    }
    const key = line.slice(0, at).trim();
    const value = line.slice(at + 1).trim();
    if ((KEPT_KEYS as readonly string[]).includes(key) && value !== "" && !found.has(key)) {
      found.set(key, value);
    }
  }
  return {
    ip: found.get("ip") ?? null,
    colo: found.get("colo") ?? null,
    loc: found.get("loc") ?? null,
    warp: found.get("warp") ?? null,
  };
}

/** Akamai's page that echoes how it sees the client, with a debug listing of its request. */
export const AKAMAI_URL = "https://whatismyip.akamai.com/advanced?debug";

/** httpbin's endpoint that echoes the request it received. */
/**
 * httpbin's echo. `show_env=1` makes it list the forwarding headers it otherwise hides, such as
 * X-Forwarded-For, and its `origin` is the forwarded chain, comma-separated.
 */
export const HTTPBIN_URL = "https://httpbin.org/anything?show_env=1";

/** The httpbin headers whose VALUES the report keeps; every received header's name is kept. */
const HTTPBIN_VALUE_HEADERS = [
  "X-Forwarded-For",
  "Cf-Connecting-Ip",
  "Cf-Worker",
  "Cf-Ipcountry",
  "X-Real-Ip",
  "Forwarded",
  "Via",
] as const;

/** What Akamai's page says about the request it received. */
export interface AkamaiFacts {
  readonly clientIp: string | null;
  readonly location: string | null;
  readonly network: string | null;
  /** The `X-Forwarded-For` value Akamai echoed, null when it echoed none. */
  readonly xForwardedFor: string | null;
}

/** Akamai's facts for the request with `X-Forwarded-For` deleted. */
export interface AkamaiFactsWithoutXff extends AkamaiFacts {
  /** True when Akamai echoed an `X-Forwarded-For` anyway, such as one the runtime added. */
  readonly xffArrived: boolean;
}

/** What httpbin says it received. */
export interface HttpbinFacts {
  /** The name of every header httpbin says it received, sorted. */
  readonly headerNames: readonly string[];
  /** httpbin's `origin`: the forwarded address chain as it saw it, comma-separated, or null. */
  readonly origin: string | null;
  /** The value of each of seven address-related headers, null when httpbin did not receive it. */
  readonly values: Readonly<Record<(typeof HTTPBIN_VALUE_HEADERS)[number], string | null>>;
}

/** A failure to read one service, said briefly. */
interface Failure {
  readonly error: string;
}

/** One outgoing GET, built from scratch: fresh headers and nothing of the incoming request. */
function outgoing(url: string, deleteXff = false): [string, RequestInit] {
  const headers = new Headers();
  if (deleteXff) {
    headers.delete("X-Forwarded-For");
  }
  return [
    url,
    {
      method: "GET",
      headers,
      cache: "no-store",
      signal: AbortSignal.timeout(TRACE_TIMEOUT_MS),
    },
  ];
}

/** The body of one service's answer, or a brief failure saying why not. */
async function getBody(
  deps: ProbeDeps,
  what: string,
  [url, init]: [string, RequestInit],
): Promise<{ readonly body: string } | Failure> {
  let response: Response;
  try {
    response = await deps.fetch(url, init);
  } catch (error) {
    const name = error instanceof Error ? error.name : "an error";
    return { error: `The ${what} request threw ${name} before any response.` };
  }
  if (response.status !== 200) {
    return { error: `The ${what} answered ${String(response.status)} instead of 200.` };
  }
  try {
    return { body: await response.text() };
  } catch {
    return { error: `The ${what}'s body could not be read.` };
  }
}

function failed(result: { readonly body: string } | Failure): result is Failure {
  return "error" in result;
}

/** A line's key, lowercased with spaces and underscores as hyphens, and its trimmed value. */
function keyValue(line: string): readonly [string, string] | null {
  const match = /^\s*([^:=]+?)\s*[:=]\s*(.*?)\s*$/u.exec(line);
  if (match === null) {
    return null;
  }
  const key = (match[1] ?? "").toLowerCase().replaceAll(/[\s_]+/gu, "-");
  return [key, match[2] ?? ""];
}

/**
 * Akamai's `Client-IP`, `Location`, `Network` and `X-Forwarded-For` lines, loosely, by key. The page
 * is HTML whose lines are separated by `<br>` (seen from the host at 2:26pm EST on 2026-11-29), so a
 * line ends at a `<br>` or a newline. The client's `Location` comes before the Akamai server's, so
 * the first occurrence of a key is kept.
 */
export function parseAkamai(body: string): AkamaiFacts {
  const found = new Map<string, string>();
  for (const line of body.split(/<br\s*\/?>|\r?\n/iu)) {
    const pair = keyValue(line);
    if (pair !== null && pair[1] !== "" && !found.has(pair[0])) {
      found.set(pair[0], pair[1]);
    }
  }
  return {
    clientIp: found.get("client-ip") ?? null,
    location: found.get("location") ?? null,
    network: found.get("network") ?? null,
    xForwardedFor: found.get("x-forwarded-for") ?? null,
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** httpbin's received headers: every name, and seven values. Null when the body is not its shape. */
export function parseHttpbin(body: string): HttpbinFacts | null {
  let json: unknown;
  try {
    json = JSON.parse(body);
  } catch {
    return null;
  }
  if (!isRecord(json) || !isRecord(json.headers)) {
    return null;
  }
  const received = json.headers;
  const byLowerName = new Map<string, unknown>();
  for (const [name, value] of Object.entries(received)) {
    byLowerName.set(name.toLowerCase(), value);
  }
  const value = (name: string): string | null => {
    const found = byLowerName.get(name.toLowerCase());
    return typeof found === "string" ? found : null;
  };
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- fromEntries over HTTPBIN_VALUE_HEADERS has exactly the keys of `values`, which its index signature cannot say.
  const values = Object.fromEntries(
    HTTPBIN_VALUE_HEADERS.map((name) => [name, value(name)] as const),
  ) as HttpbinFacts["values"];
  const origin = typeof json.origin === "string" ? json.origin : null;
  return { headerNames: Object.keys(received).toSorted(), origin, values };
}

/** The report of one run of the where probe. */
export interface WhereReport {
  /** When the probe ran, ISO 8601 in UTC. */
  readonly fetchedAt: string;
  readonly incoming: Incoming;
  /** Cloudflare's trace of the Worker's outgoing request; null with `egressError` when unread. */
  readonly egress: Egress | null;
  readonly egressError: string | null;
  /** Akamai's view of the Worker's outgoing request; null with `akamaiError` when unread. */
  readonly akamai: AkamaiFacts | null;
  readonly akamaiError: string | null;
  /** Akamai's view when the request's `X-Forwarded-For` is deleted. */
  readonly akamaiWithoutXff: AkamaiFactsWithoutXff | null;
  readonly akamaiWithoutXffError: string | null;
  /** What httpbin says it received; null with `httpbinError` when unread. */
  readonly httpbin: HttpbinFacts | null;
  readonly httpbinError: string | null;
  readonly notes: readonly string[];
}

async function readTrace(
  deps: ProbeDeps,
): Promise<{ egress: Egress | null; error: string | null }> {
  const got = await getBody(deps, "trace", outgoing(TRACE_URL));
  return failed(got)
    ? { egress: null, error: got.error }
    : { egress: parseTrace(got.body), error: null };
}

async function readAkamai(
  deps: ProbeDeps,
  deleteXff: boolean,
): Promise<{ facts: AkamaiFacts | null; error: string | null }> {
  const what = deleteXff ? "Akamai request without X-Forwarded-For" : "Akamai request";
  const got = await getBody(deps, what, outgoing(AKAMAI_URL, deleteXff));
  return failed(got)
    ? { facts: null, error: got.error }
    : { facts: parseAkamai(got.body), error: null };
}

async function readHttpbin(
  deps: ProbeDeps,
): Promise<{ facts: HttpbinFacts | null; error: string | null }> {
  const got = await getBody(deps, "httpbin request", outgoing(HTTPBIN_URL));
  if (failed(got)) {
    return { facts: null, error: got.error };
  }
  const facts = parseHttpbin(got.body);
  return facts === null
    ? { facts: null, error: "The httpbin request answered 200 with a body that is not its JSON." }
    : { facts, error: null };
}

/** Runs the probe: four independent requests, each reporting its own error, and the incoming place. */
export async function probeWhere(request: Request, deps: ProbeDeps): Promise<WhereReport> {
  const fetchedAt = deps.now().toISOString();
  const incoming = incomingPlace(request.cf);
  const notes = [
    "The incoming place is where the request that reached this Worker entered Cloudflare's network.",
    "The egress, Akamai and httpbin entries are what each outside service says about this Worker's own outgoing request, so they name where an outgoing request appears to come from, which a cruise line may see differently.",
    "The second Akamai request deletes X-Forwarded-For from its own headers and sets no address header; the runtime may add one back, which xffArrived reports.",
  ];

  const [trace, akamai, noXff, httpbin] = await Promise.all([
    readTrace(deps),
    readAkamai(deps, false),
    readAkamai(deps, true),
    readHttpbin(deps),
  ]);

  return {
    fetchedAt,
    incoming,
    egress: trace.egress,
    egressError: trace.error,
    akamai: akamai.facts,
    akamaiError: akamai.error,
    akamaiWithoutXff:
      noXff.facts === null
        ? null
        : { ...noXff.facts, xffArrived: noXff.facts.xForwardedFor !== null },
    akamaiWithoutXffError: noXff.error,
    httpbin: httpbin.facts,
    httpbinError: httpbin.error,
    notes,
  };
}
