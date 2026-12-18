// The people "Act as someone else" lists on `/admin` (E0.12-T03-S05; D214, D264). RFC 2119 keywords;
// the capitals are load-bearing.
//
// - **They are read with Admin's other reads** (`admin.ts`), so the part adds no round trip; its
//   404 or an ended sign-in is the one "Not found" page, as theirs is.
// - **Any other failure keeps the part and its heading** (D264): in place of the field, a calm
//   note says the list could not be loaded, with "Try again", which reads `GET /admin/users` alone
//   again. A try that fails again keeps the note; **its 404 or an ended sign-in is the one "Not
//   found" page**, as the first read's is (`lost`).
import type { AdminUser } from "./admin-api.ts";
import type { Session } from "./session.ts";

/** The note's words when the list could not be loaded (D264), and its button's. */
export const PEOPLE_FAILED = "The list of people could not be loaded.";
export const TRY_AGAIN = "Try again";

/** The part's state: the people, or the note that they could not be read, and whether it tries. */
export type PeopleView =
  | { readonly phase: "ready"; readonly people: readonly AdminUser[] }
  | { readonly phase: "failed"; readonly trying: boolean };

/**
 * The people over the page's session, from Admin's first read, `null` when it failed; `lost` shows
 * the one "Not found" page in place of Admin's.
 */
export class People {
  readonly #session: () => Promise<Session>;
  readonly #show: (view: PeopleView) => void;
  readonly #lost: () => void;
  #view: PeopleView;

  public constructor(
    session: () => Promise<Session>,
    people: readonly AdminUser[] | null,
    show: (view: PeopleView) => void,
    lost: () => void,
  ) {
    this.#session = session;
    this.#show = show;
    this.#lost = lost;
    this.#view = people === null ? { phase: "failed", trying: false } : { phase: "ready", people };
  }

  /** The view now. */
  public get view(): PeopleView {
    return this.#view;
  }

  #set(view: PeopleView): void {
    this.#view = view;
    this.#show(view);
  }

  /** "Try again": reads the people again, once at a time. */
  public readonly tryAgain = async (): Promise<void> => {
    if (this.#view.phase !== "failed" || this.#view.trying) {
      return;
    }
    this.#set({ phase: "failed", trying: true });
    const session = await this.#session();
    if (session.kind !== "signedIn") {
      this.#lost();
      return;
    }
    const users = await session.api.adminUsers();
    if (!users.ok && (users.notFound || users.signIn)) {
      this.#lost();
      return;
    }
    this.#set(
      users.ok ? { phase: "ready", people: users.value } : { phase: "failed", trying: false },
    );
  };
}
