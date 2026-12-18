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
// - **While the session or the routes are being read, nothing is shown that names or hints at an
//   admin page**: the loading shapes are the mock's generic ones, which say only "Loading".
// - **The page calls no admin route for a caller whose login did not say `admin: true`**, and
//   reads them at once for one that did, with `GET /watches` for whether checks stopped (D247).
// - **A change of either setting MUST be one `PATCH /admin/settings` of the whole item**, built
//   from the settings the page last read or stored, and the page then shows what the answer says
//   was stored. The last write wins (the epic): no version is checked. A 400 is shown in words.
// - **A sign-in that ends after the page was shown offers "Sign in"**, as on every page; the page
//   then shows what it last read, with the failure in words.
// - **The page opens with one sentence on its state** (the mock's tie 7), **failing searches
//   first**, and says first where checks have stopped; under them, whom to act as (D214, `people`).
import type { AdminLines, AdminSearch, AdminSettings, AdminUser } from "./admin-api.ts";
import {
  leadSentence,
  noFailing,
  pausedWords,
  reminderSaved,
  type Said,
  stoppedTag,
  useWords,
} from "./admin-lead.ts";
import {
  type AdminLineView,
  type AdminSearchView,
  choiceOf,
  lineView,
  NO_SEARCHES,
  type Piece,
  REMINDER_CHOICES,
  type ReminderChoice,
  reminderOf,
  searchView,
  withPaused,
} from "./admin-view.ts";
import type { Api } from "./api.ts";
import type { ChecksFacts } from "./checks-facts.ts";
import { type Context, signIn } from "./context.ts";
import type { Zones } from "./time.ts";
import type { CruiseLine } from "./watch-api.ts";

/** Which part of its life the page is in. */
export type AdminPhase = "loading" | "notFound" | "failed" | "ready";

/** The admin page's state. */
export interface AdminView {
  readonly phase: AdminPhase;
  /** Where checks have stopped, the tag that says so and when the last was; else `null`. */
  readonly stopped: readonly Piece[] | null;
  /** The one sentence the page opens with. */
  readonly lead: string;
  /** The searches failing now, first as the API orders them. */
  readonly failing: readonly AdminSearchView[];
  /** What the failing searches' part says when none is failing. */
  readonly noFailing: readonly Piece[];
  /** Every other search. */
  readonly others: readonly AdminSearchView[];
  /** The sentence for an instance whose watches hold no search, or `null`. */
  readonly emptySearches: string | null;
  /** The words above the lines' use: the UTC day it is counted for (D152). */
  readonly use: readonly Piece[];
  readonly lines: readonly AdminLineView[];
  /** The reminder select's value: the stored setting's, or the one chosen and not yet stored. */
  readonly reminderChoice: string;
  readonly reminderChoices: readonly ReminderChoice[];
  /** What is being sent, a cruise line or `reminder`, so that its button waits; or `null`. */
  readonly busy: string | null;
  /** What the last change did, beside its button, or `null`. */
  readonly said: Said | null;
  /** Whether "Sign in" is offered: the sign-in ended after the page was shown. */
  readonly canSignIn: boolean;
  /** Why the page could not be loaded, or why the sign-in ended, in words; else `null`. */
  readonly error: string | null;
  /** Whom to act as, `GET /admin/users`', or `null` when it failed but for a 404 or a sign-in. */
  readonly people: readonly AdminUser[] | null;
}

/** The sentence for a reminder choice the select does not offer. */
export const CHOOSE_A_REMINDER = "Choose how often to remind the admins.";

/** The title of the note of a page that could not be loaded (the mock's heading). */
export const FAILED_TITLE = "This page could not be loaded";

/** The words of a page that is loading, which name nothing: shown after 250ms. */
export const LOADING_WORDS = "Loading";

/** The admin page's state before the session is known: only the mock's generic shapes. */
export const LOADING: AdminView = {
  phase: "loading",
  stopped: null,
  lead: "",
  failing: [],
  noFailing: [],
  others: [],
  emptySearches: null,
  use: [],
  lines: [],
  reminderChoice: "",
  reminderChoices: REMINDER_CHOICES,
  busy: null,
  said: null,
  canSignIn: false,
  error: null,
  people: null,
};

/** The one "Not found" page. */
export const NOT_FOUND: AdminView = { ...LOADING, phase: "notFound" };

/** What the page last read: the searches, the lines, the checks' facts and the zones. */
interface Read {
  readonly searches: readonly AdminSearch[];
  readonly lines: AdminLines;
  readonly facts: ChecksFacts;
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
  #people: readonly AdminUser[] | null = null;

  public constructor(context: Context, show: (view: AdminView) => void) {
    this.#context = context;
    this.#show = show;
  }

  #set(view: AdminView): void {
    this.#view = view;
    this.#show(view);
  }

  /** Shows the one "Not found" page, as for a 404 to a read of `act-as-people.ts`' "Try again". */
  public readonly lost = (): void => {
    this.#set(NOT_FOUND);
  };

  /** The page showing `read` with `settings`, and what the last change `said`. */
  #ready(read: Read, settings: AdminSettings, said: Said | null, choice: string): AdminView {
    const views = read.searches.map((search) => searchView(search, settings, read.zones));
    const failing = views.filter((view) => view.failing !== null);
    const others = views.filter((view) => view.failing === null);
    const { checksStopped, lastCheckDay } = read.facts;
    const stoppedDay = checksStopped ? lastCheckDay : null;
    return {
      ...LOADING,
      phase: "ready",
      stopped: checksStopped ? stoppedTag(lastCheckDay) : null,
      lead: leadSentence(failing.length, settings.pausedLines, checksStopped),
      failing,
      noFailing: noFailing(stoppedDay),
      others,
      emptySearches: views.length === 0 ? NO_SEARCHES : null,
      use: useWords(read.lines.day),
      lines: read.lines.lines.map((line) => lineView(line, settings, stoppedDay)),
      reminderChoice: choice,
      said,
      people: this.#people,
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
    const [searches, lines, settings, watches, users] = await Promise.all([
      api.adminSearches(),
      api.adminLines(),
      api.adminSettings(),
      api.watches(),
      api.adminUsers(),
    ]);
    this.#people = users.ok ? users.value : null;
    // **A 404 or an ended sign-in on any read is the one "Not found" page**, so a caller the API no
    // longer takes for an admin never sees the heading; the people failing otherwise keep the page.
    const failures = [searches, lines, settings, users].filter((result) => !result.ok);
    if (failures.some(({ notFound, signIn: ended }) => notFound || ended)) {
      this.lost();
      return;
    }
    if (!searches.ok || !lines.ok || !settings.ok) {
      this.#set({ ...LOADING, phase: "failed", error: failures[0]?.error ?? null });
      return;
    }
    this.#api = api;
    const zones = { stored: session.user.timeZone, browser: this.#context.browserZone() };
    // **A failed `GET /watches` drops the "Checks have stopped" tag alone** (D260): the page is
    // still drawn from its own three reads.
    const facts = watches.ok
      ? { lastCheckDay: watches.value.lastCheckDay, checksStopped: watches.value.checksStopped }
      : { lastCheckDay: null, checksStopped: false };
    this.#read = { searches: searches.value, lines: lines.value, facts, zones };
    this.#settings = settings.value;
    this.#set(this.#ready(this.#read, settings.value, null, choiceOf(settings.value.reminderDays)));
  }

  /** Sends `next`, the whole settings item, for `key`, and shows what was stored. */
  async #store(
    key: string,
    next: AdminSettings,
    said: (stored: AdminSettings) => string,
  ): Promise<void> {
    const [api, read] = [this.#api, this.#read];
    if (api === undefined || read === undefined || this.#view.busy !== null) {
      return;
    }
    this.#set({ ...this.#view, busy: key, said: null, error: null });
    const stored = await api.changeAdminSettings(next);
    if (!stored.ok) {
      if (stored.notFound) {
        this.lost();
        return;
      }
      this.#set({
        ...this.#view,
        busy: null,
        canSignIn: this.#view.canSignIn || stored.signIn,
        said: { key, ok: false, words: stored.error },
        error: stored.signIn ? stored.error : null,
      });
      return;
    }
    // A pause keeps a reminder the person chose and has not stored; the reminder's own change, and
    // a choice never made, show what was stored.
    const chosen = this.#view.reminderChoice;
    const kept = key !== "reminder" && chosen !== choiceOf(this.#settings?.reminderDays ?? null);
    const choice = kept ? chosen : choiceOf(stored.value.reminderDays);
    this.#settings = stored.value;
    this.#set(
      this.#ready(read, stored.value, { key, ok: true, words: said(stored.value) }, choice),
    );
  }

  /** Pauses `line` if the page's settings have it running, or resumes it if they have it paused. */
  public readonly togglePause = async (line: CruiseLine): Promise<void> => {
    const settings = this.#settings;
    if (settings !== undefined) {
      const pause = !settings.pausedLines.includes(line);
      await this.#store(line, withPaused(settings, line, pause), (stored) =>
        pausedWords(line, stored.pausedLines.includes(line)),
      );
    }
  };

  /** Chooses the reminder setting `value`, a select's value, to be stored by `saveReminder`. */
  public readonly chooseReminder = (value: string): void => {
    this.#set({ ...this.#view, reminderChoice: value, said: null });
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
      this.#set({ ...this.#view, said: { key: "reminder", ok: false, words: CHOOSE_A_REMINDER } });
      return;
    }
    await this.#store("reminder", { ...settings, reminderDays: days }, (stored) =>
      reminderSaved(stored.reminderDays),
    );
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };

  /** Loads the page again, after it could not be loaded. */
  public readonly tryAgain = (): void => {
    this.#context.navigate(this.#context.pathname);
  };
}
