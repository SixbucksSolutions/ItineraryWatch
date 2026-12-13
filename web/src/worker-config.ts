// The Worker's configuration, written by the build from `wrangler.jsonc` and the instance's domain
// (E0.9-T01-S01). RFC 2119 keywords; the capitals are load-bearing.
//
// `wrangler.jsonc` is committed and holds everything but the Worker's one route, the custom
// domain, which is the instance's `domain` (D147, 6), and the Worker's name, which is the
// instance's `webWorkerName` when it gives one (E0.10-T01-S03, D169). `vite.config.ts` writes
// `WORKER_CONFIG`, the committed configuration with that route added and its `name` set, beside it
// in `web/`; `npm run check:worker` and `npm run deploy` each give it to wrangler with `--config`,
// so a pull request's dry run checks the route built from `instance.example.json`, and the deploy
// the one built from the variable.
//
// - It MUST NOT be written into `dist/`, the Worker's assets directory, which is uploaded whole.
// - It MUST NOT be named `wrangler.json`, `wrangler.jsonc` or `wrangler.toml`: wrangler looks for
//   those itself, and a written one would take over silently. It is not committed (.gitignore).
// - It sits beside `wrangler.jsonc`, so that its relative paths, `assets.directory` among them,
//   resolve from the same directory and need no change.

/** The written configuration's path, from `web/`, which wrangler is given with `--config`. */
export const WORKER_CONFIG = "wrangler.generated.json";

/** The committed configuration's path, from `web/`. */
export const BASE_CONFIG = "wrangler.jsonc";

/** A Worker's route on a custom domain: Cloudflare makes its DNS record and its certificate. */
export interface CustomDomainRoute {
  readonly pattern: string;
  readonly custom_domain: true;
}

/** The Worker's routes for an instance: exactly one, its domain as a custom domain. */
export function routesFor(domain: string): readonly CustomDomainRoute[] {
  return [{ pattern: domain, custom_domain: true }];
}

// The index of the next character in `text` from `from` that is not whitespace or a comment.
function skipTrivia(text: string, from: number): number {
  let index = from;
  for (;;) {
    while (/\s/u.test(text.charAt(index))) {
      index += 1;
    }
    if (text.startsWith("//", index)) {
      const end = text.indexOf("\n", index);
      index = end === -1 ? text.length : end;
    } else if (text.startsWith("/*", index)) {
      const end = text.indexOf("*/", index + 2);
      if (end === -1) {
        throw new SyntaxError("A block comment is not closed.");
      }
      index = end + 2;
    } else {
      return index;
    }
  }
}

// The index just after the string that opens at `from`, a `"`, with its escapes.
function stringEnd(text: string, from: number): number {
  let index = from + 1;
  while (index < text.length && text.charAt(index) !== '"') {
    index += text.charAt(index) === "\\" ? 2 : 1;
  }
  if (index >= text.length) {
    throw new SyntaxError("A string is not closed.");
  }
  return index + 1;
}

/**
 * Parse JSON with comments and trailing commas, as wrangler reads `wrangler.jsonc`.
 *
 * `//` and block comments outside strings are dropped, and so is a comma before `}` or `]`; the
 * rest MUST be JSON, or `JSON.parse` refuses it. A `//` inside a string is kept.
 */
export function parseJsonc(text: string): unknown {
  let json = "";
  let index = skipTrivia(text, 0);
  while (index < text.length) {
    const character = text.charAt(index);
    if (character === '"') {
      const end = stringEnd(text, index);
      json += text.slice(index, end);
      index = end;
    } else if (character === ",") {
      const next = skipTrivia(text, index + 1);
      if (text.charAt(next) !== "}" && text.charAt(next) !== "]") {
        json += character;
      }
      index = next;
    } else {
      json += character;
      index = skipTrivia(text, index + 1);
    }
  }
  return JSON.parse(json);
}

function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * The Worker's configuration for an instance: `base`, the committed configuration's text, with
 * the one route for `domain` added after `assets` and `name` as the Worker's name, as JSON text.
 *
 * `base` MUST be an object and MUST NOT hold `routes`: the route is the instance's alone. `name`
 * replaces the base's `name` where it stands, so that the default, the name the base holds, writes
 * the configuration the base alone gave before the name was a value; a base with no `name` gets it
 * first.
 */
export function workerConfig(base: string, domain: string, name: string): string {
  const parsed = parseJsonc(base);
  if (!isRecord(parsed)) {
    throw new Error(`${BASE_CONFIG} is not a JSON object.`);
  }
  if ("routes" in parsed) {
    throw new Error(
      `${BASE_CONFIG} MUST NOT hold routes: the custom domain is the instance's domain.`,
    );
  }
  const entries: [string, unknown][] = "name" in parsed ? [] : [["name", name]];
  for (const [key, value] of Object.entries(parsed)) {
    entries.push([key, key === "name" ? name : value]);
    if (key === "assets") {
      entries.push(["routes", routesFor(domain)]);
    }
  }
  if (!("assets" in parsed)) {
    entries.push(["routes", routesFor(domain)]);
  }
  return `${JSON.stringify(Object.fromEntries(entries), null, 2)}\n`;
}
