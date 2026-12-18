// The settings page's state at `/settings` (E0.8-T02-S01, D120 6; the design, E0.12-T03-S04): the
// caller's time zone from `GET /users/{id}`, set or cleared with `PATCH /users/{id}`, and "Sign
// out", which is here and nowhere else (D250, the mock's ruling 8). RFC 2119 keywords; the capitals
// are load-bearing.
//
// - **The time zone is one of two choices, as the mock has it**: "The same as the device I am
//   using", which clears the stored zone, so that times follow the browser's, and "Always the same
//   place", which stores the zone chosen from the list. Choosing a place chooses the second.
// - **The API checks a zone against the IANA database** (D111); this page sends a zone from the
//   browser's own list of them, and shows the API's refusal in words.
// - **Signed out, the page asks the user to sign in**, and comes back here after. **"Sign in" MUST
//   also be offered when a call finds no one signed in any more**, mid-page.
// - **The heading is "Settings" in every state** (D260: a heading that does not depend on the
//   session is drawn early and kept): a signed-out visitor's "Sign in to see your settings" and a
//   failed page's note go under it.
// - **A failed read is the mock's note "This page could not be loaded"**, with the failure's words,
//   and "Try again", which loads the page again; or "Sign in", when no one is signed in any more.
// - **A user whose login or read failed MUST still be able to sign out**: the words of their
//   failure tell them to ("Sign out, then sign in again", `api.ts`), so the part is drawn then too.
import type { Api, Result, User } from "./api.ts";
import { type Context, signIn, signOut } from "./context.ts";

/** One place in the list a person chooses from: the zone the API stores, and its name. */
export interface ZoneChoice {
  readonly value: string;
  readonly label: string;
}

/** A region's places, as one group of the list. */
export interface ZoneGroup {
  readonly region: string;
  readonly zones: readonly ZoneChoice[];
}

/** What the page's one setting says it did, beside its button. */
export interface Said {
  readonly ok: boolean;
  /** The words of a saved setting, or why it was not. */
  readonly words: string;
}

/** Which part of its life the page is in. */
export type SettingsPhase = "loading" | "signedOut" | "failed" | "ready";

/** The settings page's state. */
export interface SettingsView {
  readonly phase: SettingsPhase;
  /** The failure of a `failed` page, in words, or `null`. */
  readonly error: string | null;
  /** Whether "Sign in" is offered instead of "Try again" on a `failed` page, or beside a save. */
  readonly canSignIn: boolean;
  /** Whether a `failed` page still draws "Sign out": someone is signed in at Clerk. */
  readonly canSignOut: boolean;
  /** Which choice is made, not yet stored if it differs from the stored one. */
  readonly kind: "device" | "fixed";
  /** The place chosen in the list, which is stored when `kind` is `fixed`. */
  readonly zone: string;
  /** What the first choice says about the device. */
  readonly device: string;
  readonly groups: readonly ZoneGroup[];
  /** Whether the time zone is being sent, so that its button waits. */
  readonly busy: boolean;
  /** What the last save did, or `null`. */
  readonly said: Said | null;
  /** Why "Sign out" failed, in words, or `null`. */
  readonly signOutError: string | null;
}

/** The lead of a signed-out visitor's page, under "Settings" (the mock's "Sign in to see ..."). */
export const SIGNED_OUT_HEADING = "Sign in to see your settings";

/** The sentence under it. */
export const SIGNED_OUT_LEAD = "You will come straight back to this page.";

/** The title of the note of a page that could not be loaded (the mock's heading). */
export const FAILED_TITLE = "This page could not be loaded";

/** The words of a page that is loading, for a screen reader alone (D260): only shapes are drawn. */
export const LOADING_WORDS = "Loading your settings";

/** The zone the list offers first when none is stored: the mock's. */
export const DEFAULT_ZONE = "America/New_York";

/** The title of a note that a setting was not saved. */
export const NOT_SAVED = "That was not saved";

/** The title of a note that "Sign out" did not work. */
export const NOT_SIGNED_OUT = "You were not signed out";

/** The words of a place: `America/Argentina/Buenos_Aires` is "Buenos Aires, Argentina". */
export function placeName(zone: string): string {
  const parts = zone.split("/");
  return (parts.length > 1 ? parts.slice(1).toReversed().join(", ") : zone).replaceAll("_", " ");
}

/** What the first choice says about the device whose zone is `browser`. */
export function deviceSentence(browser?: string): string {
  return `This one is on ${placeName(browser ?? "UTC")} time.`;
}

/** The words that say what was stored. */
export function savedWords(zone: string | null): string {
  return zone === null
    ? "Saved. Times now follow the device you are using."
    : `Saved. Times are now shown for ${placeName(zone)}.`;
}

/**
 * `zones`, each with a region, as the list's groups, in the order of their names: a zone with no
 * region, such as `UTC`, only when it is one of `keep`, the zones a person has stored or chosen,
 * so that the list always holds them. `extra` zones are added to `zones`.
 */
export function zoneGroups(
  zones: readonly string[],
  extra: readonly string[],
  keep: readonly string[],
): readonly ZoneGroup[] {
  const regions = new Map<string, Set<string>>();
  for (const zone of [...zones, ...extra, ...keep]) {
    const region = zone.includes("/") ? (zone.split("/")[0] ?? zone) : "Other";
    if (zone.includes("/") || keep.includes(zone)) {
      regions.set(region, (regions.get(region) ?? new Set()).add(zone));
    }
  }
  return [...regions.keys()].toSorted().map((region) => ({
    region,
    zones: [...(regions.get(region) ?? [])]
      .toSorted()
      .map((value) => ({ value, label: value.includes("/") ? placeName(value) : value })),
  }));
}

/** The zones this browser names, or none when it cannot list them. */
export function supportedZones(): readonly string[] {
  return typeof Intl.supportedValuesOf === "function" ? Intl.supportedValuesOf("timeZone") : [];
}

/** The page's state before the session is known. */
export const LOADING: SettingsView = {
  phase: "loading",
  error: null,
  canSignIn: false,
  canSignOut: false,
  kind: "device",
  zone: DEFAULT_ZONE,
  device: "",
  groups: [],
  busy: false,
  said: null,
  signOutError: null,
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

  /**
   * The state that shows `user`'s time zone, with what the last save `said`. `keep` is the place
   * last chosen in the list, which stays the place shown, and in the list, while none is stored.
   */
  #ready(user: User, said: Said | null, keep: string | null = null): SettingsView {
    const browser = this.#context.browserZone();
    const own = user.timeZone ?? keep ?? DEFAULT_ZONE;
    return {
      ...LOADING,
      phase: "ready",
      kind: user.timeZone === null ? "device" : "fixed",
      zone: own,
      device: deviceSentence(browser),
      groups: zoneGroups(
        supportedZones(),
        [DEFAULT_ZONE, ...(browser === undefined ? [] : [browser])],
        [own, ...(keep === null ? [] : [keep])],
      ),
      said,
    };
  }

  /** Finds the session and, if a user is logged in, reads their time zone. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    const done = { ...LOADING, phase: "failed" } as const;
    if (session.kind === "unavailable") {
      this.#set({ ...done, error: session.error });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ ...done, canSignIn: session.signIn, canSignOut: true, error: session.error });
      return;
    }
    if (session.kind === "signedOut") {
      this.#set({ ...LOADING, phase: "signedOut" });
      return;
    }
    this.#api = session.api;
    const user = await session.api.user(session.user.id);
    if (!user.ok) {
      this.#set({ ...done, canSignIn: user.signIn, canSignOut: true, error: user.error });
      return;
    }
    this.#user = user.value;
    this.#set(this.#ready(user.value, null));
  }

  /** Chooses between the device's time and a place, not yet stored. */
  public readonly chooseKind = (kind: "device" | "fixed"): void => {
    this.#set({ ...this.#view, kind, said: null });
  };

  /** Chooses `zone` from the list, which chooses "Always the same place" too. */
  public readonly chooseZone = (zone: string): void => {
    this.#set({ ...this.#view, kind: "fixed", zone, said: null });
  };

  /** Stores the choice made, from the form's submission `event`, which goes no further. */
  public readonly submit = async (event: {
    readonly preventDefault: () => void;
  }): Promise<void> => {
    event.preventDefault();
    const api = this.#api;
    const user = this.#user;
    if (api === undefined || user === undefined || this.#view.busy) {
      return;
    }
    const { kind, zone } = this.#view;
    const stored = kind === "device" ? null : zone;
    this.#set({ ...this.#view, busy: true, said: null });
    const changed: Result<User> = await api.setTimeZone(user.id, stored);
    if (!changed.ok) {
      this.#set({
        ...this.#view,
        busy: false,
        canSignIn: this.#view.canSignIn || changed.signIn,
        said: { ok: false, words: changed.error },
      });
      return;
    }
    this.#user = changed.value;
    // What the person chose while this was being sent is kept, not the choice that was sent.
    const now = this.#view;
    const next = this.#ready(
      changed.value,
      { ok: true, words: savedWords(changed.value.timeZone) },
      now.zone,
    );
    this.#set(
      now.kind === kind && now.zone === zone ? next : { ...next, kind: now.kind, zone: now.zone },
    );
  };

  /** Signs out, which sends the browser to the signed-out home page; shows why not, if it fails. */
  public readonly signOut = async (): Promise<void> => {
    const error = await signOut(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, signOutError: error });
    }
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error, phase: "failed" });
    }
  };

  /** Loads the page again, after it could not be loaded. */
  public readonly tryAgain = (): void => {
    this.#context.navigate(this.#context.pathname);
  };
}
