// The settings page's state at `/settings` (E0.8-T02-S01, D120 6): the caller's stored time zone
// from `GET /users/{id}`, set or cleared with `PATCH /users/{id}`, and the browser's own zone
// offered to be stored. RFC 2119 keywords; the capitals are load-bearing.
//
// - **The API checks a zone against the IANA database** (D111); this page sends what was typed,
//   trimmed, and shows the API's refusal in words. An empty entry is not sent.
// - **Signed out, the page asks the user to sign in**, and comes back here after. **"Sign in" MUST
//   also be offered when a call finds no one signed in any more**, mid-page.
import type { Api, Result, User } from "./api.ts";
import { type Context, signIn } from "./context.ts";

/** The settings page's state. */
export interface SettingsView {
  /** Whether the session or the user is still being read. */
  readonly loading: boolean;
  /** Whether "Sign in" is offered, with `prompt`. */
  readonly canSignIn: boolean;
  /** The sentence that asks a signed-out user to sign in, or `null`. */
  readonly prompt: string | null;
  /** Whether the time zone's form is shown. */
  readonly ready: boolean;
  /** The sentence that says the stored time zone, or that none is. */
  readonly stored: string;
  /** Whether "Clear" is offered: a zone is stored. */
  readonly canClear: boolean;
  /** The browser's own zone, offered to be stored, or `null` when it names none or is stored. */
  readonly browserZone: string | null;
  /** Whether a change is being sent, so that the buttons wait. */
  readonly busy: boolean;
  /** What the last change did, or `null`. */
  readonly notice: string | null;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The sentence that asks a signed-out user to sign in. */
export const SIGN_IN_PROMPT = "Sign in to see and set your time zone.";

/** The sentence for an empty entry. */
export const ENTER_A_ZONE = "Enter a time zone, such as Europe/Lisbon.";

/** The sentence that says the stored time zone, or that none is (D120 6). */
export function storedSentence(zone: string | null): string {
  return zone === null
    ? "No time zone is stored. Times are shown in your browser's time zone."
    : `Your time zone is ${zone}.`;
}

/** The settings page's state before the session is known. */
export const LOADING: SettingsView = {
  loading: true,
  canSignIn: false,
  prompt: null,
  ready: false,
  stored: "",
  canClear: false,
  browserZone: null,
  busy: false,
  notice: null,
  error: null,
};

/** The settings page. */
export class Settings {
  readonly #context: Context;
  readonly #show: (view: SettingsView) => void;
  #view: SettingsView = LOADING;
  #api: Api | undefined;
  #user: User | undefined;

  public constructor(context: Context, show: (view: SettingsView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: SettingsView): void {
    this.#view = view;
    this.#show(view);
  }

  /** The state that shows `user`'s time zone, with `notice`. */
  #ready(user: User, notice: string | null): SettingsView {
    const browser = this.#context.browserZone() ?? null;
    return {
      ...LOADING,
      loading: false,
      ready: true,
      stored: storedSentence(user.timeZone),
      canClear: user.timeZone !== null,
      browserZone: browser === user.timeZone ? null : browser,
      notice,
    };
  }

  /** Finds the session and, if a user is logged in, reads their time zone. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    const done = { ...LOADING, loading: false };
    if (session.kind === "unavailable") {
      this.#set({ ...done, error: session.error });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ ...done, canSignIn: session.signIn, error: session.error });
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ ...done, canSignIn: true, prompt: SIGN_IN_PROMPT });
      return;
    }
    this.#api = session.api;
    const user = await session.api.user(session.user.id);
    if (!user.ok) {
      this.#set({ ...done, canSignIn: user.signIn, error: user.error });
      return;
    }
    this.#user = user.value;
    this.#set(this.#ready(user.value, null));
  }

  /** Sends one change, and shows its outcome. */
  async #change(zone: string | null): Promise<void> {
    const api = this.#api;
    const user = this.#user;
    if (api === undefined || user === undefined || this.#view.busy) {
      return;
    }
    this.#set({ ...this.#view, busy: true, notice: null, error: null });
    const changed: Result<User> = await api.setTimeZone(user.id, zone);
    if (!changed.ok) {
      this.#set({
        ...this.#view,
        busy: false,
        canSignIn: this.#view.canSignIn || changed.signIn,
        error: changed.error,
      });
      return;
    }
    this.#user = changed.value;
    const notice =
      changed.value.timeZone === null
        ? "Your time zone is cleared."
        : `Your time zone is now ${changed.value.timeZone}.`;
    this.#set(this.#ready(changed.value, notice));
  }

  /** Stores the zone typed in `entry`, from the form's submission `event`, which goes no further. */
  public readonly submit = async (
    event: { readonly preventDefault: () => void },
    entry: string,
  ): Promise<void> => {
    event.preventDefault();
    const zone = entry.trim();
    if (zone === "") {
      this.#set({ ...this.#view, notice: null, error: ENTER_A_ZONE });
      return;
    }
    await this.#change(zone);
  };

  /** Clears the stored zone. */
  public readonly clear = async (): Promise<void> => {
    await this.#change(null);
  };

  /** Stores the browser's own zone. */
  public readonly useBrowserZone = async (): Promise<void> => {
    const zone = this.#view.browserZone;
    if (zone !== null) {
      await this.#change(zone);
    }
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
