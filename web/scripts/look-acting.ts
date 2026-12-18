// Acting as another user in the look check (E0.12-T03-S05, D257): the made-up people an admin can
// act as, and the pages drawn while acting. RFC 2119 keywords; the capitals are load-bearing.
//
// - **Every person is made up**: `example.com` and `example.org` addresses, and UUIDv4s that name
//   no one. `look-fixture-acting.ts` answers for them alone.
// - **A page drawn while acting needs the acted user in the tab's `sessionStorage` before it
//   loads** (`src/acting.ts`): `ActingSpec`'s `acting`, which `look-check.ts` sets from `storageOf`
//   (D264). `look-pages.ts` lists `ACTING_PAGES` and `ENDED_PAGES`. `look-rule-acting-bar.ts` reads
//   `acting` from a page's spec, and holds a page with none to having no bar.
// - **A page on which acting ends as it is drawn** (`ENDED_PAGES`, D264) is loaded acting as
//   `GONE`, whom the fixture reads at the login and then answers with the one 404: the bar goes,
//   and the note that says so takes its place. Its spec's `acting` is `null`, as it ends with none.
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

/** Someone the API stops finding after the login: the fixture lists them nowhere. */
export const GONE: Person = {
  id: "0d5e6f7a-8b9c-4d0e-a1f2-3a4b5c6d7e8f",
  email: "gone@example.org",
};

/** Someone with a long address the API stops finding after the login: D264's longest words. */
export const GONE_LONG: Person = {
  id: "1e6f7a8b-9c0d-4e1f-b2a3-4b5c6d7e8f9a",
  email: "bartholomew.and.henrietta.vanderhoeven-ashcombe.household@example.org",
};

/** The people the API stops finding after the login, whom the fixture lists nowhere. */
export const LOST: readonly Person[] = [GONE, GONE_LONG];

/** Everyone the fixture lists, by address, as `GET /admin/users` sorts them. */
export const PEOPLE: readonly Person[] = [ARNOLD, HAROLD, LONG];

/** The key acting is kept under in the tab's `sessionStorage`: `src/acting.ts`' `ACTING_KEY`. */
export const ACTING_KEY = "itinerarywatch.acting";

/** The header's navigation while acting: no Admin (D212). */
export const ACTING_NAV: readonly string[] = ["Your watches", "Settings"];

/** A page loaded acting as `lost`, on which acting ends as it is drawn, so that it has no bar. */
export interface EndedSpec extends ActingSpec {
  readonly acting: null;
  readonly lost: Person;
}

/** Whether `page` says whom it is drawn acting as. */
function isActing(page: PageSpec): page is ActingSpec {
  return "acting" in page;
}

/** Whom `page` is drawn acting as, or `null` when it names nobody. */
export function actingOf(page: PageSpec): Person | null {
  return isActing(page) ? page.acting : null;
}

/** Whether `page` is loaded acting as someone, though acting ends as it is drawn. */
export function isEnded(page: PageSpec): page is EndedSpec {
  return "lost" in page;
}

/** Whom `page` is loaded acting as, though acting ends as it is drawn; `null` for none. */
function lostOf(page: PageSpec): Person | null {
  return isEnded(page) ? page.lost : null;
}

/** The tab's `sessionStorage` before `page` loads: acting's one entry, or none. */
export function storageOf(page: PageSpec): Readonly<Record<string, string>> {
  const acting = actingOf(page) ?? lostOf(page);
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

/**
 * The pages on which acting ends as they are drawn (D264): home, whose own read is the 404, for a
 * short address and for a long one, which gives the phone D264's longest words.
 */
export const ENDED_PAGES: readonly EndedSpec[] = [
  { path: "/", signedIn: true, nav: ACTING_NAV, rebuilt: false, acting: null, lost: GONE },
  { path: "/", signedIn: true, nav: ACTING_NAV, rebuilt: false, acting: null, lost: GONE_LONG },
];
