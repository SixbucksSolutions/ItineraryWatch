// What the shell needs to know of each page (E0.12-T03-S01, D260, D262). RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **A page that does not depend on the session MUST be drawn at once**, before the session is
//   known: the privacy policy, and "Not found", whose words are the same for anyone but its way
//   back, which it draws once the session is known in a space it holds for it.
// - **Every other page waits for the session**: the shell lays out neither it nor the footer until
//   the session is known (`App.svelte`'s `.app.unknown`), so that nothing it draws is drawn twice.
// - **The header holds its signed-in height from the start**, the links' row included, so that
//   their arrival moves nothing on a page drawn at once (`app.css`, `.site`).
import type { PageName } from "./router.ts";

/** The pages drawn before the session is known. */
const DRAWN_AT_ONCE: ReadonlySet<PageName> = new Set<PageName>(["privacy", "notFound"]);

/** Whether `page` waits for the session before it is laid out. */
export function waitsForSession(page: PageName): boolean {
  return !DRAWN_AT_ONCE.has(page);
}
