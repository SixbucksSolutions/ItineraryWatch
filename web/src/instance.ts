// The instance's frontend configuration, read from `web/instance.json` and checked (E0.8-T01-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// Every value in it is public (D3, D106): the API's origin, Clerk's publishable key and its
// Frontend API's origin. A self-hoster edits `instance.json`, as `infra/cdk.json`'s context. No
// secret MAY be put in it: it is committed, built into the page and served to every visitor.
import raw from "../instance.json" with { type: "json" };

/** The instance's frontend configuration, checked. */
export interface Instance {
  /** The API's origin, `https://` and a lowercase host, such as `https://api.itinerarywatch.com`. */
  readonly apiOrigin: string;
  /** Clerk's publishable key, `pk_live_` or `pk_test_` and the base64 of its Frontend API's host. */
  readonly clerkPublishableKey: string;
  /** Clerk's Frontend API's origin, such as `https://clerk.itinerarywatch.com`. */
  readonly clerkFrontendApiOrigin: string;
}

const KEYS = ["apiOrigin", "clerkPublishableKey", "clerkFrontendApiOrigin"] as const;

// An origin as `infra/` and `crates/api-lambda` accept one: `https://` and a host in lowercase, of
// labels of `a-z`, `0-9` and inner hyphens, with no path, port or trailing slash.
const LABEL = "[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?";
const ORIGIN = new RegExp(`^https://${LABEL}(?:\\.${LABEL})+$`, "u");
// Clerk's publishable key: its kind, then the base64 of its Frontend API's host and a `$`.
const PUBLISHABLE_KEY = /^pk_(?:live|test)_(?<encoded>[A-Za-z0-9+/]+={0,2})$/u;

/** Why `instance.json` was refused, naming the key at fault. */
export class InstanceError extends Error {
  public constructor(key: string, why: string) {
    super(`instance.json's ${key} is not valid: ${why}`);
    this.name = "InstanceError";
  }
}

function text(record: Readonly<Record<string, unknown>>, key: (typeof KEYS)[number]): string {
  const value = record[key];
  if (typeof value !== "string") {
    throw new InstanceError(key, "it MUST be a string.");
  }
  return value;
}

function origin(record: Readonly<Record<string, unknown>>, key: (typeof KEYS)[number]): string {
  const value = text(record, key);
  if (!ORIGIN.test(value)) {
    throw new InstanceError(
      key,
      "it MUST be `https://` and a lowercase host, with no path or port.",
    );
  }
  return value;
}

function decodedHost(key: string): string | undefined {
  const { encoded } = PUBLISHABLE_KEY.exec(key)?.groups ?? {};
  if (encoded === undefined) {
    return undefined;
  }
  let decoded: string;
  try {
    decoded = atob(encoded);
  } catch {
    return undefined;
  }
  return decoded.endsWith("$") ? decoded.slice(0, -1) : undefined;
}

function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * Check `value` as `instance.json`'s content and return it typed.
 *
 * It MUST be an object with exactly the three keys; each origin `https://` and a lowercase host;
 * and the publishable key `pk_live_` or `pk_test_` and base64 whose decoded host is the Frontend
 * API's, so that a key from another Clerk instance is refused before it is deployed.
 */
export function parseInstance(value: unknown): Instance {
  if (!isRecord(value)) {
    throw new InstanceError("content", "it MUST be a JSON object.");
  }
  const record = value;
  const unknownKeys = Object.keys(record).filter(
    (key) => !(KEYS as readonly string[]).includes(key),
  );
  if (unknownKeys.length > 0) {
    throw new InstanceError(unknownKeys.join(", "), "it is not a known key.");
  }
  const apiOrigin = origin(record, "apiOrigin");
  const clerkFrontendApiOrigin = origin(record, "clerkFrontendApiOrigin");
  const clerkPublishableKey = text(record, "clerkPublishableKey");
  const host = decodedHost(clerkPublishableKey);
  if (host === undefined) {
    throw new InstanceError(
      "clerkPublishableKey",
      "it MUST be `pk_live_` or `pk_test_` and the base64 of a host and `$`.",
    );
  }
  if (`https://${host}` !== clerkFrontendApiOrigin) {
    throw new InstanceError(
      "clerkPublishableKey",
      "it names another Frontend API than clerkFrontendApiOrigin.",
    );
  }
  return { apiOrigin, clerkPublishableKey, clerkFrontendApiOrigin };
}

/** This instance's configuration: `instance.json`, checked when the module is loaded. */
export const instance: Instance = parseInstance(raw);
