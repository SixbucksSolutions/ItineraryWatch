// The instance's frontend configuration, read from the instance's values and checked (E0.8-T01-S01,
// E0.9-T01-S01). RFC 2119 keywords; the capitals are load-bearing.
//
// The instance's values are one JSON object, the repository variable `ITINERARYWATCH_INSTANCE`,
// which `deploy.yml` gives the build in its environment, and which the AWS deploy reads too (D147,
// 6). The build reads it in `vite.config.ts` and writes the part the app needs into the bundle;
// `instance.example.json`, at the repository's root, is an example that CI builds with. Every
// value the app takes from it is public (D3, D106): its domain, the API's domain, Clerk's
// publishable key and its Frontend API's origin. No secret MAY be put in it: the part the app
// needs is built into the page and served to every visitor.

/** The variable the build reads the instance's values from. */
export const INSTANCE_VARIABLE = "ITINERARYWATCH_INSTANCE";

/**
 * Every key the instance's values hold, as `infra/itinerarywatch_infra/config.py` lists them. The
 * build refuses any other, so that a misspelt key or a secret put in by mistake stops it.
 */
export const INSTANCE_KEYS = [
  "domain",
  "apiDomainName",
  "webOrigin",
  "clerkIssuer",
  "clerkPublicKey",
  "clerkPublishableKey",
  "clerkFrontendApiOrigin",
  "emailDomain",
  "emailSender",
  "awsRegion",
  "checkerScheduleTime",
  "apiCertificateId",
  "cloudflareZoneId",
  "githubRepository",
  "githubOwnerId",
  "githubRepositoryId",
  "bootstrapQualifier",
] as const;

type InstanceKey = (typeof INSTANCE_KEYS)[number];

/** The instance's frontend configuration, checked. */
export interface Instance {
  /** The domain the web app is served at, its Worker's custom domain, such as `example.com`. */
  readonly domain: string;
  /** The API's origin, `https://` and the API's domain, such as `https://api.example.com`. */
  readonly apiOrigin: string;
  /** Clerk's publishable key, `pk_live_` or `pk_test_` and the base64 of its Frontend API's host. */
  readonly clerkPublishableKey: string;
  /** Clerk's Frontend API's origin, such as `https://clerk.example.com`. */
  readonly clerkFrontendApiOrigin: string;
}

// A host as `infra/` and `crates/api-lambda` accept one: labels of `a-z`, `0-9` and inner hyphens,
// in lowercase, two or more of them; an origin is `https://` and such a host, with no path, port or
// trailing slash.
const LABEL = "[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?";
const HOST = `${LABEL}(?:\\.${LABEL})+`;
const DOMAIN = new RegExp(`^${HOST}$`, "u");
const ORIGIN = new RegExp(`^https://${HOST}$`, "u");
// Clerk's publishable key: its kind, then the base64 of its Frontend API's host and a `$`.
const PUBLISHABLE_KEY = /^pk_(?:live|test)_(?<encoded>[A-Za-z0-9+/]+={0,2})$/u;

/** Why the instance's values were refused, naming the variable or the value at fault. */
export class InstanceError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = "InstanceError";
  }
}

function invalid(key: InstanceKey, why: string): InstanceError {
  return new InstanceError(`${INSTANCE_VARIABLE}'s ${key} is not valid: ${why}`);
}

function text(record: Readonly<Record<string, unknown>>, key: InstanceKey): string {
  if (!(key in record)) {
    throw new InstanceError(`${INSTANCE_VARIABLE}'s ${key} is missing.`);
  }
  const value = record[key];
  if (typeof value !== "string") {
    throw invalid(key, "it MUST be a string.");
  }
  return value;
}

function domain(record: Readonly<Record<string, unknown>>, key: InstanceKey): string {
  const value = text(record, key);
  if (value.length > 253 || !DOMAIN.test(value)) {
    throw invalid(key, "it MUST be a lowercase domain name of two or more labels.");
  }
  return value;
}

function origin(record: Readonly<Record<string, unknown>>, key: InstanceKey): string {
  const value = text(record, key);
  if (!ORIGIN.test(value)) {
    throw invalid(key, "it MUST be `https://` and a lowercase host, with no path or port.");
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
 * Check `value` as the instance's values and return the app's part of them, typed.
 *
 * It MUST be an object holding only known keys. The app's values are checked here, each refusal
 * naming its key: the domain and the API's domain lowercase domain names, the Frontend API's
 * origin `https://` and a lowercase host, and the publishable key `pk_live_` or `pk_test_` and
 * base64 whose decoded host is the Frontend API's, so that a key from another Clerk instance is
 * refused before it is deployed. The AWS deploy checks every other value, the same way.
 */
export function parseInstance(value: unknown): Instance {
  if (!isRecord(value)) {
    throw new InstanceError(`${INSTANCE_VARIABLE} is not a JSON object.`);
  }
  const unknownKeys = Object.keys(value).filter(
    (key) => !(INSTANCE_KEYS as readonly string[]).includes(key),
  );
  if (unknownKeys.length > 0) {
    throw new InstanceError(
      `${INSTANCE_VARIABLE} holds keys that are not known: ${unknownKeys.join(", ")}.`,
    );
  }
  const webDomain = domain(value, "domain");
  const apiOrigin = `https://${domain(value, "apiDomainName")}`;
  const clerkFrontendApiOrigin = origin(value, "clerkFrontendApiOrigin");
  const clerkPublishableKey = text(value, "clerkPublishableKey");
  const host = decodedHost(clerkPublishableKey);
  if (host === undefined) {
    throw invalid(
      "clerkPublishableKey",
      "it MUST be `pk_live_` or `pk_test_` and the base64 of a host and `$`.",
    );
  }
  if (`https://${host}` !== clerkFrontendApiOrigin) {
    throw invalid(
      "clerkPublishableKey",
      "it names another Frontend API than clerkFrontendApiOrigin.",
    );
  }
  return { domain: webDomain, apiOrigin, clerkPublishableKey, clerkFrontendApiOrigin };
}

/**
 * Read the instance's values from `variable`, the variable's value, and return the app's part.
 *
 * A variable that is not set, or is empty, stops the build naming the variable, as one that is
 * not JSON does.
 */
export function readInstance(variable: string | undefined): Instance {
  if (variable === undefined || variable.trim() === "") {
    throw new InstanceError(
      `${INSTANCE_VARIABLE} is not set: it MUST hold the instance's values as a JSON object, as instance.example.json does.`,
    );
  }
  let value: unknown;
  try {
    value = JSON.parse(variable);
  } catch {
    throw new InstanceError(`${INSTANCE_VARIABLE} is not JSON.`);
  }
  return parseInstance(value);
}
