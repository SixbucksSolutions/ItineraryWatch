// The pages `measure.ts` measures and the walk between them (E0.12-T02-S01, D246). RFC 2119
// keywords; the capitals are load-bearing.
//
// **A page is measured from the start of its load until a link to the next page is clicked**, so
// that a shift during the visit or on leaving counts. **Pages are full loads.** A `Trail` is one
// browser context's walk: its first step is a direct load with an empty cache (cold), and each
// later step is reached by a click on a link, in the same context (warm by link). **A step's
// `record` is false for a page the walk only passes through** on its way to the next, so that each
// cell's runs are one a run.
//
// Every link is found by its `href`, so that the walk survives T03's rebuilt pages: a page MUST
// keep these links, and a missing one fails the run.
import { SAILING_ID, WATCH_ID } from "./measure-world.ts";

/** A page of the walk. */
export type PageId =
  "home" | "watch" | "sailing" | "new" | "change" | "settings" | "admin" | "privacy" | "notFound";

/** Each page's path. */
export const PATHS: Readonly<Record<PageId, string>> = {
  home: "/",
  watch: `/watches/${WATCH_ID}`,
  sailing: `/sailings/${SAILING_ID}`,
  new: "/watches/new",
  change: `/watches/${WATCH_ID}/change`,
  settings: "/settings",
  admin: "/admin",
  privacy: "/privacy",
  notFound: "/no-such-page",
};

/** Each page as the record names it. */
export const LABELS: Readonly<Record<PageId, string>> = {
  home: "`/`",
  watch: "`/watches/{id}`",
  sailing: "`/sailings/{id}`",
  new: "`/watches/new`",
  change: "`/watches/{id}/change`",
  settings: "`/settings`",
  admin: "`/admin`",
  privacy: "`/privacy`",
  notFound: "`/no-such-page`",
};

/** The viewport widths measured, and the height each is given. */
export const VIEWPORTS: readonly { readonly width: number; readonly height: number }[] = [
  { width: 390, height: 844 },
  { width: 1280, height: 800 },
  { width: 2560, height: 1440 },
];

/** One step of a walk. */
export interface Step {
  readonly page: PageId;
  /** Whether the step's numbers are a cell's sample. */
  readonly record: boolean;
  /** The page's path to go to by a link, which the next step's page, or `exit`, has. */
  readonly leaveTo: string;
}

/** One walk, in one browser context. */
export interface Trail {
  readonly steps: readonly Step[];
  /** Where the last step's link goes, whose page is loaded and not measured. */
  readonly exit: string;
}

/** The selector of the link to `path`; its first match is clicked. */
export function linkTo(path: string): string {
  return `a[href="${path}"]`;
}

function step(page: PageId, leaveTo: PageId, record = true): Step {
  return { page, record, leaveTo: PATHS[leaveTo] };
}

/** A cold trail: `page` loaded with an empty cache, and left by a link to `to`. */
function cold(page: PageId, to: PageId): Trail {
  return { steps: [step(page, to)], exit: PATHS[to] };
}

/**
 * The signed-in trails: home to a watch to a sailing and back, then to Settings, Admin, a new
 * watch, a watch's change, the privacy policy and a path that is no page, each from home and back,
 * as one warm walk; and each other page loaded cold and left by one link. The first load of home
 * in the warm walk is home's cold sample.
 */
export function signedInTrails(): readonly Trail[] {
  const walk: Trail = {
    steps: [
      step("home", "watch"),
      step("watch", "sailing"),
      step("sailing", "home"),
      step("home", "settings"),
      step("settings", "home"),
      step("home", "admin", false),
      step("admin", "home"),
      step("home", "new", false),
      step("new", "home"),
      step("home", "watch", false),
      step("watch", "change", false),
      step("change", "home"),
      step("home", "privacy", false),
      step("privacy", "home"),
      step("home", "notFound", false),
      step("notFound", "home"),
    ],
    exit: PATHS.home,
  };
  return [
    walk,
    cold("watch", "sailing"),
    cold("sailing", "home"),
    cold("settings", "home"),
    cold("admin", "home"),
    cold("new", "home"),
    cold("change", "home"),
    cold("privacy", "home"),
    cold("notFound", "home"),
  ];
}

/** Whether `name` is one of the walk's pages. */
export function isPageId(name: string): name is PageId {
  return Object.hasOwn(PATHS, name);
}

/**
 * `trails` measuring `pages` alone (`--pages`, E0.12-T04-S02): a cold trail of another page is
 * dropped, and a step on another page is still walked, unrecorded, so that **each warm visit comes
 * after the same pages as in the whole walk**, and its numbers are comparable with the whole walk's.
 */
export function onlyPages(trails: readonly Trail[], pages: readonly PageId[]): readonly Trail[] {
  return trails
    .map((trail): Trail => ({
      ...trail,
      steps: trail.steps.map((one) => ({
        ...one,
        record: one.record && pages.includes(one.page),
      })),
    }))
    .filter((trail) => trail.steps.some(({ record }) => record));
}

/** The signed-out trails of the live site: home, the privacy policy and a path that is no page. */
export function signedOutTrails(): readonly Trail[] {
  const walk: Trail = {
    steps: [
      step("home", "privacy"),
      step("privacy", "home"),
      step("home", "notFound"),
      step("notFound", "home"),
    ],
    exit: PATHS.home,
  };
  return [walk, cold("privacy", "home"), cold("notFound", "home")];
}

/** Whether `step`'s link is added to the page by the tool, since no page links to it. */
export function isInjected(leaveTo: string): boolean {
  return leaveTo === PATHS.notFound;
}
