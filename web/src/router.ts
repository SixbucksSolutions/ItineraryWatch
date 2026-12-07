// The web app's router: a path to the page that shows it (E0.8-T01-S01).
// RFC 2119 keywords; the capitals are load-bearing.
//
// A page is named here, and `pages.ts` maps each name to its component, so that this module holds
// no Svelte and its tests need none. Each later page adds its name and its pattern, and a pattern's
// parameters, if any, reach the page as `params`. A path no pattern matches is the "Not found"
// page: the Worker serves `index.html` for every path it does not hold (D40), so this router, and
// not the Worker, decides what is not found.

import { UUID_V4_SOURCE } from "./uuid.ts";

/** The name of each page the app has. */
export type PageName =
  "home" | "settings" | "privacy" | "sailing" | "admin" | "notFound" | WatchPageName;

/** The watch pages' names (E0.8-T03-S01): `/watches/new`, `/watches/{id}` and its change. */
export type WatchPageName = "watchNew" | "watch" | "watchChange";

/** The page a path shows, with the path's parameters. */
export interface Route {
  readonly page: PageName;
  readonly params: Readonly<Record<string, string>>;
}

interface Pattern {
  readonly page: Exclude<PageName, "notFound">;
  readonly path: RegExp;
}

// Each page's path, matched whole. A later page with parameters names them as groups, such as
// `^/watches/(?<id>[^/]+)$`, and each group reaches the page decoded.
const PATTERNS: readonly Pattern[] = [
  { page: "home", path: /^\/$/u },
  { page: "settings", path: /^\/settings$/u },
  { page: "privacy", path: /^\/privacy$/u },
  // The watch pages (E0.8-T03-S01). **`new` MUST NOT be taken for a watch's id**: it is matched
  // first, and `/watches/new/change` is no page.
  { page: "watchNew", path: /^\/watches\/new$/u },
  { page: "watch", path: /^\/watches\/(?<id>[^/]+)$/u },
  { page: "watchChange", path: /^\/watches\/(?!new\/)(?<id>[^/]+)\/change$/u },
  // A sailing's history (E0.8-T03-S02, E0.8-T06-S01, D140): `{id}` the sailing's UUIDv4, in
  // lowercase with hyphens, checked strictly by `uuid.ts`' one pattern. **Any other id is "Not
  // found", and so is D124's old path, `/sailings/{line}/{ship}/{date}`**, with no redirect (D140,
  // 3): the page calls nothing for either.
  { page: "sailing", path: new RegExp(`^/sailings/(?<id>${UUID_V4_SOURCE})$`, "u") },
  // The admin page (E0.9-T03-S01): `/admin` alone. **To anyone but an admin it is the one "Not
  // found" page** (D147, 1), which the page itself draws once the session is known.
  { page: "admin", path: /^\/admin$/u },
];

const NOT_FOUND: Route = { page: "notFound", params: {} };

function decoded(
  groups: Readonly<Record<string, string | undefined>> | undefined,
): Record<string, string> {
  const params: Record<string, string> = {};
  for (const [name, value] of Object.entries(groups ?? {})) {
    if (value !== undefined) {
      params[name] = decodeURIComponent(value);
    }
  }
  return params;
}

/**
 * Return the page `pathname` shows, such as `location.pathname`.
 *
 * The pathname MUST be the URL's path alone, with no query or fragment. A path that matches no
 * page, or one whose parameter is not valid percent-encoding, is the "Not found" page.
 */
export function resolve(pathname: string): Route {
  for (const { page, path } of PATTERNS) {
    const match = path.exec(pathname);
    if (match !== null) {
      try {
        return { page, params: decoded(match.groups) };
      } catch {
        return NOT_FOUND;
      }
    }
  }
  return NOT_FOUND;
}
