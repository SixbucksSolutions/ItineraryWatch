// Applies a build's `_headers` file to a path, as Cloudflare's static assets do (E0.12-T02-S01,
// D246). RFC 2119 keywords; the capitals are load-bearing. `measure.ts`' static server uses it, so
// that the local build is served with the cache rules and security headers it would have live.
//
// Cloudflare's rules: every rule whose pattern matches the path applies, in file order; a header
// named twice is joined with a comma; and a line `! Name` detaches the header an earlier rule gave
// (<https://developers.cloudflare.com/workers/static-assets/headers/>). **Only the two patterns
// `src/headers.ts` writes are read**: `/*` for every path, and an exact path.

/** One rule: a pattern and its lines, each `! Name` (a detach) or `Name: value`. */
export interface Rule {
  readonly pattern: string;
  readonly lines: readonly string[];
}

/** The rules in `text`, a `_headers` file. */
export function parseRules(text: string): readonly Rule[] {
  const rules: Rule[] = [];
  for (const line of text.split("\n")) {
    if (line.trim() === "" || line.startsWith("#")) {
      continue;
    }
    if (/^\s/u.test(line)) {
      const last = rules.at(-1);
      if (last === undefined) {
        throw new Error("`_headers` has a header line before any pattern.");
      }
      rules[rules.length - 1] = { pattern: last.pattern, lines: [...last.lines, line.trim()] };
    } else {
      rules.push({ pattern: line.trim(), lines: [] });
    }
  }
  return rules;
}

function matches(pattern: string, path: string): boolean {
  if (pattern === "/*") {
    return true;
  }
  if (pattern.includes("*") || pattern.includes(":")) {
    throw new Error(`\`_headers\` pattern ${pattern} is not one this module reads.`);
  }
  return pattern === path;
}

/** The headers `path` gets from `rules`, by lower-case name. */
export function headersFor(rules: readonly Rule[], path: string): ReadonlyMap<string, string> {
  const headers = new Map<string, string>();
  for (const rule of rules.filter(({ pattern }) => matches(pattern, path))) {
    for (const line of rule.lines) {
      if (line.startsWith("!")) {
        headers.delete(line.slice(1).trim().toLowerCase());
        continue;
      }
      const colon = line.indexOf(":");
      const name = line.slice(0, colon).trim().toLowerCase();
      const value = line.slice(colon + 1).trim();
      const before = headers.get(name);
      headers.set(name, before === undefined ? value : `${before}, ${value}`);
    }
  }
  return headers;
}
