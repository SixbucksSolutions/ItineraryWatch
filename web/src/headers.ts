// Cloudflare's `_headers` file for the Worker's static assets, built from the instance's values at
// build time (E0.8-T01-S01, D40, D120 8). RFC 2119 keywords; the capitals are load-bearing.
//
// `vite.config.ts` writes it into the build output, beside `index.html`, so that the Content
// Security Policy's API origin follows the instance's values and is never written twice.
//
// - **Every response is `no-cache`**: `index.html`, which the Worker also serves for every path it
//   does not hold, MUST be revalidated on each load, so that a deploy reaches every browser at once.
// - **Each hashed script and style the build wrote under `/assets/` is `public, max-age=31536000,
//   immutable`**: Vite names each by its content's hash, so a changed file is a new name. Each is
//   named in a rule of its own, never matched by `/assets/*`: the Worker answers a path it does not
//   hold, such as an old build's script, with `index.html`, which MUST NOT be cached for a year
//   under a name a later build MAY serve again. The `/*` rule's `Cache-Control` is detached first,
//   since Cloudflare joins two values of one header with a comma.
// - **Each font under `/fonts/` is immutable too** (E0.12-T02-S02): it is copied from `public/`, which
//   Vite does not hash, so its name MUST carry its own hash, the first 16 hexadecimal digits of its
//   SHA-256, as `InterVariable-693b77d4f32ee9b8.woff2` does. `fontNameHolds` checks the name against
//   the file, in `npm run check:headers` and in the unit tests, so a changed font is a new name.
// - **The Content Security Policy allows only the app's own scripts, styles, images and fonts;
//   connections to the API's origin and Clerk's Frontend API's origin, both from the instance's
//   values; and workers from `blob:` URLs, which Clerk's package makes for its session's timers**
//   (E0.8-T02-S01, `web/README.md`). Nothing that only Clerk's UI components, its CAPTCHA or its
//   sign-in forms need is allowed: the Account Portal hosts those. No inline script or style MAY
//   be allowed.
import type { Instance } from "./instance.ts";

/** The folder under which Vite writes the hashed scripts and styles (`build.assetsDir`). */
export const ASSETS_DIR = "assets";

/** The folder under `public/`, and so under the build output, that holds the fonts. */
export const FONTS_DIR = "fonts";

// A font's name: a stem, a hyphen, the first 16 hexadecimal digits of its SHA-256, then `.woff2`.
const FONT_NAME = /^[A-Za-z0-9]+-(?<hash>[0-9a-f]{16})\.woff2$/u;

/** A year, in seconds: the hashed assets' lifetime. */
const YEAR_SECONDS = 31_536_000;

/** Cloudflare's limit on the rules in one `_headers` file. */
export const MAX_RULES = 100;

/** The `Cache-Control` a hashed file's rule gives it. */
const IMMUTABLE = `Cache-Control: public, max-age=${YEAR_SECONDS}, immutable`;

// A hashed file's path in the build output: `ASSETS_DIR` or `FONTS_DIR`, then one plain file name,
// which MUST NOT start with a dot, so that `.` and `..` are refused, and holds no `*` or `:`, which a
// rule's pattern would read as a wildcard or a placeholder.
const HASHED_PATH = new RegExp(
  `^(?:${ASSETS_DIR}|${FONTS_DIR})/[A-Za-z0-9_-][A-Za-z0-9_.-]*$`,
  "u",
);

/** Whether `name` is a font's name (`FONT_NAME`) whose hash is the start of `sha256`, in hex. */
export function fontNameHolds(name: string, sha256: string): boolean {
  const hash = FONT_NAME.exec(name)?.groups?.["hash"];
  return hash !== undefined && sha256.toLowerCase().startsWith(hash);
}

/** The paths in the build output of the fonts among `names`, the file names in `FONTS_DIR`. */
export function fontPaths(names: readonly string[]): readonly string[] {
  return names.filter((name) => name.endsWith(".woff2")).map((name) => `${FONTS_DIR}/${name}`);
}

/** Return the Content Security Policy for `instance`. */
export function contentSecurityPolicy(instance: Instance): string {
  return [
    "default-src 'none'",
    "script-src 'self'",
    "style-src 'self'",
    "img-src 'self'",
    "font-src 'self'",
    `connect-src ${instance.apiOrigin} ${instance.clerkFrontendApiOrigin}`,
    "worker-src blob:",
    "manifest-src 'self'",
    "base-uri 'none'",
    "form-action 'none'",
    "frame-ancestors 'none'",
  ].join("; ");
}

/** Return the headers every response carries, as name and value. */
export function securityHeaders(instance: Instance): readonly (readonly [string, string])[] {
  return [
    ["Content-Security-Policy", contentSecurityPolicy(instance)],
    ["X-Content-Type-Options", "nosniff"],
    ["X-Frame-Options", "DENY"],
    ["Referrer-Policy", "no-referrer"],
    ["Cross-Origin-Opener-Policy", "same-origin"],
    ["Cross-Origin-Resource-Policy", "same-origin"],
    ["Permissions-Policy", "camera=(), microphone=(), geolocation=(), payment=(), usb=()"],
    ["Strict-Transport-Security", `max-age=${YEAR_SECONDS}`],
  ];
}

function rule(pattern: string, lines: readonly string[]): string {
  return [pattern, ...lines.map((line) => `  ${line}`)].join("\n");
}

/**
 * Return the text of `_headers` for `instance`, with `hashed` the build's files under
 * `ASSETS_DIR` and its fonts under `FONTS_DIR`, each as its path in the build output, such as
 * `assets/index-D4lHNyBQ.js`.
 *
 * It refuses a path outside `ASSETS_DIR` or one a rule's pattern would read as a wildcard or a
 * placeholder, and more files than Cloudflare's rules allow.
 */
export function headersFile(instance: Instance, hashed: readonly string[]): string {
  if (hashed.length + 1 > MAX_RULES) {
    throw new Error(
      `The build has ${hashed.length} hashed files, past _headers' ${MAX_RULES} rules.`,
    );
  }
  const every = rule("/*", [
    "Cache-Control: no-cache",
    ...securityHeaders(instance).map(([name, value]) => `${name}: ${value}`),
  ]);
  const immutable = hashed.toSorted().map((path) => {
    if (!HASHED_PATH.test(path)) {
      throw new Error(`${path} is not a plain file name under ${ASSETS_DIR}/ or ${FONTS_DIR}/.`);
    }
    return rule(`/${path}`, ["! Cache-Control", IMMUTABLE]);
  });
  return [
    "# Written by vite.config.ts from ITINERARYWATCH_INSTANCE (web/README.md). Do not edit the built copy.",
    every,
    ...immutable,
    "",
  ].join("\n");
}

/**
 * Return each of `files`, the build's hashed files as paths in the build output, that
 * `headers`, the built `_headers` text, gives no rule of its own with the immutable
 * `Cache-Control`. An empty list means every hashed file is cached as it MUST be.
 */
export function filesNotImmutable(headers: string, files: readonly string[]): readonly string[] {
  const blocks = new Map<string, readonly string[]>();
  for (const block of headers.split(/\n(?=\S)/u)) {
    const [pattern = "", ...lines] = block.split("\n");
    blocks.set(
      pattern,
      lines.map((line) => line.trim()),
    );
  }
  return files.filter((path) => {
    const lines = blocks.get(`/${path}`) ?? [];
    return !(lines.includes("! Cache-Control") && lines.includes(IMMUTABLE));
  });
}
