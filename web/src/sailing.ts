// A sailing's page's state at `/sailings/{id}` (E0.8-T03-S02, E0.8-T06-S01, D120, D140), in the
// mock's design (E0.12-T03-S03, D209, D210, D213). RFC 2119 keywords; the capitals are load-bearing.
//
// - **The page's id is the router's** (`router.ts`), a UUIDv4 resolved from `context.pathname`
//   again (D137 3). **The API is called with `sailingHistoryPath`**, with `?user=` the id
//   `POST /login` returned (D125), which is never logged or shown. **The page reads nothing else**:
//   no round trip is added before its first data (D253). What it shows of the sailing is
//   `sailing-found.ts`'.
// - **A 404 is the one "Not found" page** (D113), the same as for a path the router does not know,
//   and so is a path whose id the router refused, which calls nothing. **Every other failure is
//   shown in words** (`api.ts`' `WORDS`), never as the API's JSON, with "Try again".
// - **Nothing drawn is replaced by other words** (the mock's ruling 7): until the session and the
//   sailing are known the page draws only loading shapes, which wait 250ms (`app.css`), and nothing
//   that depends on the session. **Signed out, the page asks the visitor to sign in**, comes back
//   here after, and calls nothing; "Sign in" is also offered when a call finds no one signed in.
import { WORDS } from "./api.ts";
import { type Context, signIn } from "./context.ts";
import { resolve } from "./router.ts";
import { type FoundView, historyView } from "./sailing-found.ts";
import type { Zones } from "./time.ts";

/** The sailing page's state. */
export type SailingView =
  | { readonly kind: "loading" }
  | { readonly kind: "notFound" }
  | { readonly kind: "signIn"; readonly error: string | null }
  | { readonly kind: "failed"; readonly error: string; readonly canSignIn: boolean }
  | FoundView;

/** The sailing page's state before the session and the sailing are known. */
export const LOADING: SailingView = { kind: "loading" };

/** The one "Not found" page. */
export const NOT_FOUND: SailingView = { kind: "notFound" };

/** The page's words that do not depend on the sailing (the mock's). */
export const SAILING_WORDS = {
  loading: "Loading this sailing",
  signIn: "Sign in to see this sailing",
  comeBack: "You will come straight back to this page.",
  failed: "This page could not be loaded",
  timesLocal: "Times are local to each port.",
  noTimes: "No times given",
  scenic: "Scenic cruising from the ship",
  lastOne: "The itinerary below is the last one ItineraryWatch read.",
  more: "More about this sailing",
  address: "Show the search's address",
} as const;

/** The sailing's id the page's path names, or `undefined` when it names no sailing. */
export function sailingId(pathname: string): string | undefined {
  const route = resolve(pathname);
  const { id } = route.params;
  return route.page === "sailing" ? id : undefined;
}

/** Today's UTC day, `YYYY-MM-DD`, from the browser's clock. */
export function utcToday(): string {
  return new Date().toISOString().slice(0, "YYYY-MM-DD".length);
}

/**
 * The sailing's view, or "an answer this page does not understand" when it cannot be drawn, such
 * as for a date the reader's pattern passes and no calendar holds (`2027-13-01`), so that the page
 * never stays on its loading shapes.
 */
function foundOrFailed(view: () => FoundView): SailingView {
  try {
    return view();
  } catch {
    return { kind: "failed", error: WORDS.unexpected, canSignIn: false };
  }
}

/** The sailing page. */
export class Sailing {
  readonly #context: Context;
  readonly #show: (view: SailingView) => void;
  readonly #today: () => string;
  #view: SailingView = LOADING;

  public constructor(
    context: Context,
    show: (view: SailingView) => void,
    today: () => string = utcToday,
  ) {
    this.#context = context;
    this.#show = show;
    this.#today = today;
  }

  #set(view: SailingView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Finds the session and, if a user is logged in, reads the sailing's history. */
  public async start(): Promise<void> {
    const id = sailingId(this.#context.pathname);
    if (id === undefined) {
      this.#set(NOT_FOUND);
      return;
    }
    const session = await this.#context.session();
    if (session.kind === "unavailable") {
      this.#set({ kind: "failed", error: session.error, canSignIn: false });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ kind: "failed", error: session.error, canSignIn: session.signIn });
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ kind: "signIn", error: null });
      return;
    }
    const history = await session.api.sailing(id, session.user.id);
    if (!history.ok) {
      // The API's one 404 is the one page (D113), told by its flag, never its words (D137 2).
      this.#set(
        history.notFound
          ? NOT_FOUND
          : { kind: "failed", error: history.error, canSignIn: history.signIn },
      );
      return;
    }
    const zones: Zones = {
      stored: session.user.timeZone,
      browser: this.#context.browserZone(),
    };
    this.#set(foundOrFailed(() => historyView(history.value, zones, this.#today())));
  }

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error === null) {
      return;
    }
    const view = this.#view;
    this.#set(view.kind === "failed" ? { ...view, error } : { kind: "signIn", error });
  };

  /** Loads the page again, as a full page load. */
  public readonly again = (): void => {
    this.#context.navigate(this.#context.pathname);
  };
}
