// The admin page's state at `/admin` (E0.9-T03-S01; D113, D147, D152, D155): every search the
// instance checks, failing first; each cruise line's use today with its pause switch; and the
// reminder setting. RFC 2119 keywords; the capitals are load-bearing.
//
// - **Anyone but an admin MUST get the one "Not found" page** (D147 1, D113), exactly what an
//   unknown path shows: a signed-out visitor, Clerk unavailable, a failed login, a user whose
//   login's `admin` is not `true`, a sign-in that ends before the page is shown, and any admin
//   route's 404. **The page tells a 404 by `notFound`, never by its words** (D137 2). **Unlike
//   `/settings`, it offers no "Sign in"** to a visitor it has not shown itself to, since that would
//   tell them it exists.
// - **While the session or the routes are being read, nothing is shown**, so that nothing names
//   or hints at an admin page before the caller is known to be an admin.
// - **The page calls no admin route for a caller whose login did not say `admin: true`**, and
//   reads the three routes at once for one that did.
// - **A change of either setting MUST be one `PATCH /admin/settings` of the whole item**, built
//   from the settings the page last read or stored, and the page then shows what the answer says
//   was stored. The last write wins (the epic): no version is checked. A 400 is shown in words.
// - **A sign-in that ends after the page was shown offers "Sign in"**, as on every page; the page
//   then shows what it last read, with the failure in words.
import type { AdminLines, AdminSearch, AdminSettings } from "./admin-api.ts";
import {
  type AdminLineView,
  type AdminSearchView,
  choiceOf,
  lineView,
  NO_SEARCHES,
  REMINDER_CHOICES,
  type ReminderChoice,
  reminderOf,
  reminderText,
  searchView,
  storedNotice,
  withPaused,
} from "./admin-view.ts";
import type { Api } from "./api.ts";
import { type Context, signIn } from "./context.ts";
import type { Zones } from "./time.ts";
import type { CruiseLine } from "./watch-api.ts";

/** The admin page's state. */
export interface AdminView {
  /** Whether the session or the routes are still being read: nothing is shown. */
  readonly loading: boolean;
  /** Whether the page is the one "Not found" page. */
  readonly notFound: boolean;
  /** Whether the routes were read: the searches, the lines and the setting are shown. */
  readonly ready: boolean;
  /** The UTC day the lines' use is counted for (D152), `YYYY-MM-DD`. */
  readonly day: string;
  readonly searches: readonly AdminSearchView[];
  /** The sentence for an instance whose watches hold no search, or `null`. */
  readonly emptySearches: string | null;
  readonly lines: readonly AdminLineView[];
  /** The reminder setting as stored, in words. */
  readonly reminder: string;
  /** The reminder select's value: the stored setting's, or the one chosen and not yet stored. */
  readonly reminderChoice: string;
  readonly reminderChoices: readonly ReminderChoice[];
  /** Whether a change is being sent, so that the controls wait. */
  readonly busy: boolean;
  /** Whether "Sign in" is offered: the sign-in ended after the page was shown. */
  readonly canSignIn: boolean;
  /** What the last change stored, in words, or `null`. */
  readonly notice: string | null;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The sentence for a reminder choice the select does not offer. */
export const CHOOSE_A_REMINDER = "Choose how often to remind the admins.";

/** The admin page's state before the session is known: nothing is shown. */
export const LOADING: AdminView = {
  loading: true,
  notFound: false,
  ready: false,
  day: "",
  searches: [],
  emptySearches: null,
  lines: [],
  reminder: "",
  reminderChoice: "",
  reminderChoices: REMINDER_CHOICES,
  busy: false,
  canSignIn: false,
  notice: null,
  error: null,
};

/** The one "Not found" page. */
export const NOT_FOUND: AdminView = { ...LOADING, loading: false, notFound: true };

/** What the page last read: the searches, the lines and the zones its times are shown in. */
interface Read {
  readonly searches: readonly AdminSearch[];
  readonly lines: AdminLines;
  readonly zones: Zones;
}

/** The admin page. */
export class Admin {
  readonly #context: Context;
  readonly #show: (view: AdminView) => void;
  #view: AdminView = LOADING;
  #api: Api | undefined;
  #read: Read | undefined;
  /** The settings last read or stored, which a change is built from. */
  #settings: AdminSettings | undefined;

  public constructor(context: Context, show: (view: AdminView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: AdminView): void {
    this.#view = view;
    this.#show(view);
  }

  /** The page showing `read` with `settings`, and `notice`. */
  #ready(read: Read, settings: AdminSettings, notice: string | null): AdminView {
    const searches = read.searches.map((search) => searchView(search, settings, read.zones));
    return {
      ...LOADING,
      loading: false,
      ready: true,
      day: read.lines.day,
      searches,
      emptySearches: searches.length === 0 ? NO_SEARCHES : null,
      lines: read.lines.lines.map((line) => lineView(line, settings)),
      reminder: reminderText(settings.reminderDays),
      reminderChoice: choiceOf(settings.reminderDays),
      notice,
    };
  }

  /** Finds the session and, for an admin, reads the searches, the lines and the settings. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    if (session.kind !== "signedIn" || !session.user.admin) {
      this.#set(NOT_FOUND);
      return;
    }
    const { api } = session;
    const [searches, lines, settings] = await Promise.all([
      api.adminSearches(),
      api.adminLines(),
      api.adminSettings(),
    ]);
    if (!searches.ok || !lines.ok || !settings.ok) {
      // **A 404 or an ended sign-in on any of the three reads is the one "Not found" page**, even
      // when another read failed first in some other way, so that a caller the API no longer takes
      // for an admin is never shown the page's heading.
      const failures = [searches, lines, settings].flatMap((result) => (result.ok ? [] : [result]));
      const [first] = failures;
      if (
        first === undefined ||
        failures.some(({ notFound, signIn: ended }) => notFound || ended)
      ) {
        this.#set(NOT_FOUND);
        return;
      }
      this.#set({ ...LOADING, loading: false, error: first.error });
      return;
    }
    this.#api = api;
    const zones = { stored: session.user.timeZone, browser: this.#context.browserZone() };
    this.#read = { searches: searches.value, lines: lines.value, zones };
    this.#settings = settings.value;
    this.#set(this.#ready(this.#read, settings.value, null));
  }

  /** Sends `next`, the whole settings item, and shows what was stored. */
  async #store(next: AdminSettings): Promise<void> {
    const api = this.#api;
    const read = this.#read;
    if (api === undefined || read === undefined || this.#view.busy) {
      return;
    }
    this.#set({ ...this.#view, busy: true, notice: null, error: null });
    const stored = await api.changeAdminSettings(next);
    if (!stored.ok) {
      if (stored.notFound) {
        this.#set(NOT_FOUND);
        return;
      }
      this.#set({
        ...this.#view,
        busy: false,
        canSignIn: this.#view.canSignIn || stored.signIn,
        error: stored.error,
      });
      return;
    }
    this.#settings = stored.value;
    this.#set(this.#ready(read, stored.value, storedNotice(stored.value)));
  }

  /** Pauses `line` if the page's settings have it running, or resumes it if they have it paused. */
  public readonly togglePause = async (line: CruiseLine): Promise<void> => {
    const settings = this.#settings;
    if (settings !== undefined) {
      await this.#store(withPaused(settings, line, !settings.pausedLines.includes(line)));
    }
  };

  /** Chooses the reminder setting `value`, a select's value, to be stored by `saveReminder`. */
  public readonly chooseReminder = (value: string): void => {
    this.#set({ ...this.#view, reminderChoice: value });
  };

  /** Stores the chosen reminder setting, from the form's submission `event`, which goes no further. */
  public readonly saveReminder = async (event: {
    readonly preventDefault: () => void;
  }): Promise<void> => {
    event.preventDefault();
    const settings = this.#settings;
    if (settings === undefined) {
      return;
    }
    const days = reminderOf(this.#view.reminderChoice);
    if (days === undefined) {
      this.#set({ ...this.#view, notice: null, error: CHOOSE_A_REMINDER });
      return;
    }
    await this.#store({ ...settings, reminderDays: days });
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
