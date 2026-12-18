// The one "Not found" page's state (E0.8-T01-S01, E0.12-T03-S01): "There is no page here", and a
// way back to `/`, named as the mock names it for the visitor's session. RFC 2119 keywords; the
// capitals are load-bearing.
//
// - **Its button's words depend on the session**, "Go to your watches" for a user who is signed
//   in and "Go to the home page" for anyone else (the mock's `lost`), so **nothing is drawn until
//   the session is known** (the mock's ruling 7).
// - **A page that draws "Not found" itself** (Admin, a sailing, a watch and its change) gives it
//   its context, and the session it already knows is known at once; **drawn with no context, it
//   offers the home page**, since it cannot know whether anyone is signed in.
import type { Context } from "./context.ts";
import type { Session } from "./session.ts";

/** The words of the way back for a visitor who is signed in. */
export const TO_WATCHES = "Go to your watches";

/** The words of the way back for anyone else. */
export const TO_HOME = "Go to the home page";

/** "Not found"'s state: nothing until the session is known, then the words of its way back. */
export type NotFoundView =
  { readonly kind: "unknown" } | { readonly kind: "known"; readonly back: string };

/** The view before the session is known. */
export const UNKNOWN: NotFoundView = { kind: "unknown" };

/**
 * The way back's words for `session`: the user's watches for anyone signed in, a login that failed
 * for any reason but an ended sign-in included, since the header then shows their links.
 */
export function backOf(session: Session): string {
  const signedIn = session.kind === "signedIn" || (session.kind === "failed" && !session.signIn);
  return signedIn ? TO_WATCHES : TO_HOME;
}

/** The view to draw first: with no context, the page is known at once and offers the home page. */
export function firstView(context: Context | undefined): NotFoundView {
  return context === undefined ? { kind: "known", back: TO_HOME } : UNKNOWN;
}

/** Shows "Not found" for the session of `context`, once it is known; with none, nothing more. */
export async function startNotFound(
  context: Context | undefined,
  show: (view: NotFoundView) => void,
): Promise<void> {
  if (context !== undefined) {
    show({ kind: "known", back: backOf(await context.session()) });
  }
}
