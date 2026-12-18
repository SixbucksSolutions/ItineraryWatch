// Acting as another user in the look check (E0.12-T03-S05, D257): the made-up people an admin can
// act as, and the pages drawn while acting. RFC 2119 keywords; the capitals are load-bearing.
//
// - **Every person is made up**: `example.com` and `example.org` addresses, and UUIDv4s that name
//   no one. `look-fixture-acting.ts` answers for them alone.
// - **A page drawn while acting needs the acted user in the tab's `sessionStorage` before it
//   loads** (`src/acting.ts`): `ActingSpec`'s `acting`. `look-check.ts` does not set it yet, so
//   `ACTING_PAGES` are kept here, out of `look-pages.ts`, until it does (the story's report
//   proposes how). `look-rule-acting-bar.ts` reads `acting` from a page's spec, and holds a page
//   with none to having no bar.
import type { PageSpec } from "./look.ts";
import { SAILING_ID, WATCH_ID } from "./measure-world.ts";

/** A person an admin can act as: their id, and their address. */
export interface Person {
  readonly id: string;
  readonly email: string;
}

/** A page, and whom the admin acts as while it is drawn, or `null` for nobody. */
export interface ActingSpec extends PageSpec {
  readonly acting: Person | null;
}

/** Someone with a short address, as the mock's Harold. */
export const HAROLD: Person = {
  id: "6f1c2d3e-4a5b-4c6d-8e7f-9a0b1c2d3e4f",
  email: "harold@example.com",
};

/** Someone with no watches yet, whose address shares a match with Harold's. */
export const ARNOLD: Person = {
  id: "7a2b3c4d-5e6f-4a7b-9c8d-0e1f2a3b4c5d",
  email: "arnold@example.org",
};

/** Someone with a long address, which the bar breaks only where it may part. */
export const LONG: Person = {
  id: "8b3c4d5e-6f7a-4b8c-a9d0-1e2f3a4b5c6d",
  email: "margaret.and.theodore.ellsworth-whitcombe.family@example.org",
};

/** Everyone the fixture lists, by address, as `GET /admin/users` sorts them. */
export const PEOPLE: readonly Person[] = [ARNOLD, HAROLD, LONG];

/** The key acting is kept under in the tab's `sessionStorage`: `src/acting.ts`' `ACTING_KEY`. */
export const ACTING_KEY = "itinerarywatch.acting";

/** The header's navigation while acting: no Admin (D212). */
export const ACTING_NAV: readonly string[] = ["Your watches", "Settings"];

/** Whether `page` says whom it is drawn acting as. */
function isActing(page: PageSpec): page is ActingSpec {
  return "acting" in page;
}

/** Whom `page` is drawn acting as, or `null` when it names nobody. */
export function actingOf(page: PageSpec): Person | null {
  return isActing(page) ? page.acting : null;
}

/** The tab's `sessionStorage` before `page` loads: acting's one entry, or none. */
export function storageOf(page: PageSpec): Readonly<Record<string, string>> {
  const acting = actingOf(page);
  return acting === null ? {} : { [ACTING_KEY]: JSON.stringify(acting) };
}

/** A page drawn while the admin acts as `person`, rebuilt in the design if `rebuilt`. */
const as = (person: Person, path: string, rebuilt = false): ActingSpec => ({
  path,
  signedIn: true,
  nav: ACTING_NAV,
  rebuilt,
  acting: person,
});

/**
 * The pages drawn while acting (the mock's `*-as*` shots): home for each person, a watch, a sailing,
 * a new watch, Settings, and `/admin`, which is the one "Not found" page while acting. A page is
 * `rebuilt` as its own story leaves it: E0.12-T03-S04's Settings is.
 */
export const ACTING_PAGES: readonly ActingSpec[] = [
  as(HAROLD, "/"),
  as(ARNOLD, "/"),
  as(LONG, "/"),
  as(HAROLD, `/watches/${WATCH_ID}`),
  as(HAROLD, `/sailings/${SAILING_ID}`),
  as(HAROLD, "/watches/new"),
  as(HAROLD, "/settings", true),
  as(LONG, "/settings", true),
  as(HAROLD, "/admin"),
];
