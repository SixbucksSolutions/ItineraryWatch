// Each page the look check checks, its session, and whether T03 has rebuilt it in the design yet
// (`look.ts`' `PageSpec`, D250, D257). RFC 2119 keywords; the capitals are load-bearing.
//
// **Each T03 story changes only its own block below**: it sets `rebuilt` on its pages, signed out
// and signed in, and adds its pages signed in, through the measuring tool's fakes and its own
// fixtures (`look-fixtures.ts`). The blocks are kept apart by their comments, so that stories
// running at once do not touch the same lines.
import type { PageSpec } from "./look.ts";
import { ACTING_PAGES, ENDED_PAGES } from "./look-acting.ts";
import type { StateName, StateSpec } from "./look-states.ts";

/** The header's navigation for a signed-in admin: three links, and no "Sign out" (D250). */
export const ADMIN_NAV: readonly string[] = ["Your watches", "Settings", "Admin"];

/** A page drawn signed out. */
const out = (path: string, rebuilt = false): PageSpec => ({
  path,
  signedIn: false,
  nav: [],
  rebuilt,
});

/** A page drawn for the signed-in admin. */
const admin = (path: string, rebuilt = false): PageSpec => ({
  path,
  signedIn: true,
  nav: ADMIN_NAV,
  rebuilt,
});

/** What a page draws when its read fails: its "Try again". */
const FAILED = "main button:text-is('Try again')";

/** What home draws for a user with no watches: its first watch's button. */
const EMPTY = "main a:text-is('Make your first watch')";

/** What a page draws when the login fails: `src/api.ts`' words for the API's 500. */
const LOGIN_FAILED = "text=ItineraryWatch could not answer just now";

/**
 * The header's navigation when the login fails: the user is not known, so neither is whether they
 * are an admin, and Admin is not offered.
 */
const FAILED_NAV: readonly string[] = ["Your watches", "Settings"];

/** What a page draws when Clerk is unavailable: `src/session.ts`' `UNAVAILABLE`. */
const UNAVAILABLE = "text=Signing in is not available just now";

/** A page drawn in `state`, measured once `ready` is there (`look-states.ts`). */
const inState = (
  page: PageSpec,
  state: StateName,
  ready: string,
  more: Partial<Pick<StateSpec, "press" | "notBeforeMs">> = {},
): StateSpec => ({ ...page, state, ready, press: null, notBeforeMs: 0, ...more });

/** Every page checked, signed out first, then signed in, in the order they are checked. */
export const PAGES: readonly PageSpec[] = [
  // E0.12-T03-S01: home and "Not found".
  out("/", true),
  out("/no-such-page", true),
  admin("/", true),

  // E0.12-T03-S02: a watch, and its form. The watch is `measure-world.ts`' `WATCH_ID`, written out
  // so that this block holds every line the story changes.
  out("/watches/new", true),
  out("/watches/example", true),
  admin("/watches/new", true),
  admin("/watches/a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d", true),
  admin("/watches/a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d/change", true),

  // E0.12-T03-S03: a sailing: the walk's (three versions, its changes weeks old), and the look
  // fixture's four (`look-fixture-sailing.ts`): a change yesterday and one older, one no longer
  // listed since yesterday, one changed once, weeks ago, and one both no longer listed and changed.
  out("/sailings/0b7e7f2c-3f0a-4d4b-9c1e-2a5f6d7e8f90", true),
  admin("/sailings/d4e5f6a7-b8c9-4d0e-9f2a-3b4c5d6e7f80", true),
  admin("/sailings/6f1d2c3b-4a5e-4f60-8172-93a4b5c6d7e8", true),
  admin("/sailings/7a2e3d4c-5b6f-4071-9283-a4b5c6d7e8f9", true),
  admin("/sailings/8b3f4e5d-6c70-4182-a394-b5c6d7e8f9a0", true),
  admin("/sailings/9c4a5f6e-7d81-4293-b4a5-c6d7e8f9a0b1", true),

  // E0.12-T03-S04: Settings, the privacy page and Admin.
  out("/privacy", true),
  out("/settings", true),
  out("/admin", true),
  admin("/privacy", true),
  admin("/settings", true),
  admin("/admin", true),

  // E0.12-T03-S05: acting as another user. `/admin`, S04's above, draws "Act as someone else"
  // from `look-fixture-acting.ts`; the pages drawn while acting are `look-acting.ts`'.
  ...ACTING_PAGES,
  ...ENDED_PAGES,

  // E0.12-T04-S02: the states a page draws besides its loaded one (`look-states.ts`), each from
  // its own fixture: loading, a failed read and a failed login, an empty home, the form's summary
  // of errors, and, signed out, Clerk unavailable and D262's 10-second fallback.
  ...[
    "/",
    "/watches/a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d",
    "/watches/a1b2c3d4-e5f6-4a7b-8c9d-0e1f2a3b4c5d/change",
    "/sailings/d4e5f6a7-b8c9-4d0e-9f2a-3b4c5d6e7f80",
    "/settings",
    "/admin",
  ].flatMap((path) => [
    inState(admin(path, true), "loading", "main .waiting"),
    inState(admin(path, true), "failed", FAILED),
  ]),
  ...["/", "/settings"].map((path) =>
    inState({ ...admin(path, true), nav: FAILED_NAV }, "login-failed", LOGIN_FAILED),
  ),
  inState(admin("/", true), "empty", EMPTY),
  inState(admin("/watches/new", true), "form-errors", "#problems", { press: "save" }),
  ...[
    "/",
    "/watches/new",
    "/watches/example",
    "/sailings/0b7e7f2c-3f0a-4d4b-9c1e-2a5f6d7e8f90",
    "/settings",
  ].map((path) => inState(out(path, true), "clerk-unavailable", UNAVAILABLE)),
  // Admin draws "Not found" to anyone it cannot know is an admin (`src/admin.ts`).
  inState(out("/admin", true), "clerk-unavailable", "text=There is no page here"),
  inState(out("/", true), "clerk-silent", UNAVAILABLE, { notBeforeMs: 10_000 }),
];
