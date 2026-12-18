// The watch's form, at `/watches/new` and, filled in, at `/watches/{id}/change`, with the change
// page's removal (E0.8-T03-S01, E0.12-T03-S02, D2, the mock's agreed 4, 9, 10 and 11). RFC 2119
// keywords; the capitals are load-bearing.
//
// - **A watch has a name and at most one search URL a line** (D2): the form has one field for each
//   line `watch-api.ts` names, each optional, and sends only the lines filled in, trimmed.
// - **A new watch is sent with `POST /watches`**, and the browser goes to its page on a 201; **a
//   change with `PATCH /watches/{id}`**, the name and the whole list of searches, and the browser
//   goes back to the watch's page on a 200.
// - **What the form can tell before sending is said in two places** (the mock's agreed 9): beside
//   each field, and in a summary of errors before the form, each error a link to its field. "At
//   least one search" is tied to the first line's field. Nothing is sent while any is wrong.
// - **A failure to save or to remove is said above the button that caused it, and stays** (the
//   mock's agreed 10), in the client's words (`api.ts`' `WORDS`), never the API's own message.
// - **Removal is on the change page alone, and removes nothing until it is confirmed**: the
//   confirmation's filled button, its default, is "No, keep it", and "Yes, remove it" is outlined
//   in the bad color (the mock's agreed 4). The browser goes to `/` on the 204.
// - **Signed out, the page asks the user to sign in**, comes back here after, and calls nothing.
//   **Nothing that depends on the session is drawn until the session is known** (the mock's
//   ruling 7), but **the heading, which does not, is drawn from the first and kept in every state**:
//   signed out and failed go under it, never in its place (D260).
import type { Api } from "./api.ts";
import { type Context, signIn } from "./context.ts";
import { watchHref } from "./home.ts";
import { resolve } from "./router.ts";
import {
  checked,
  type FieldKey,
  type FocusView,
  inputOf,
  problemsHeading,
  problemsOf,
  TITLE_FIELD,
  urlFields,
} from "./watch-fields.ts";
import {
  IDS,
  knownView,
  removalOf,
  SIGN_IN,
  UNKNOWN,
  type WatchFormView,
  YES,
} from "./watch-form-view.ts";
import { markSaved, type SavedStorage } from "./watch-saved.ts";

/** The form: a new watch's, or, at `/watches/{id}/change`, that watch's, filled in. */
export class WatchForm {
  readonly #context: Context;
  readonly #show: (view: WatchFormView) => void;
  /** The watch being changed, or `undefined` for a new one. */
  readonly #id: string | undefined;
  #view: WatchFormView = UNKNOWN;
  #api: Api | undefined;
  #focuses = 0;
  readonly #storage: () => SavedStorage | undefined;

  /**
   * `storage` gives `sessionStorage`, where a saved watch's note is left for its page
   * (`watch-saved.ts`); it MAY throw, or give `undefined`, when there is none.
   */
  public constructor(
    context: Context,
    show: (view: WatchFormView) => void,
    storage: () => SavedStorage | undefined = () => globalThis.sessionStorage,
  ) {
    this.#context = context;
    this.#show = show;
    this.#storage = storage;
    const route = resolve(context.pathname);
    this.#id = route.page === "watchChange" ? route.params["id"] : undefined;
    this.#view = knownView(this.#id);
  }

  /** What the page draws first, before the session is known: its heading, kept in every state. */
  public get view(): WatchFormView {
    return this.#view;
  }

  #set(view: WatchFormView): void {
    this.#view = view;
    this.#show(view);
  }

  /** The focus moved to the element `id`. */
  #focus(id: string): FocusView {
    this.#focuses += 1;
    return { id, n: this.#focuses };
  }

  /** Finds the session and, to change a watch, reads it. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    const known = knownView(this.#id);
    const prompt = this.#id === undefined ? SIGN_IN.make : SIGN_IN.change;
    if (session.kind === "unavailable") {
      this.#set({ ...known, phase: "failed", error: session.error });
      return;
    }
    if (session.kind === "signedOut" || (session.kind === "failed" && session.signIn)) {
      const error = session.kind === "failed" ? session.error : null;
      this.#set({ ...known, phase: "signedOut", prompt, canSignIn: true, error });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ ...known, phase: "failed", error: session.error });
      return;
    }
    this.#api = session.api;
    if (this.#id === undefined) {
      this.#set({ ...known, phase: "ready" });
      return;
    }
    this.#set({ ...known, phase: "loading" });
    const watch = await session.api.watch(this.#id);
    if (!watch.ok) {
      const { notFound, signIn: offer } = watch;
      this.#set({
        ...known,
        phase: notFound ? "notFound" : offer ? "signedOut" : "failed",
        prompt: offer ? prompt : "",
        canSignIn: offer,
        error: notFound ? null : watch.error,
      });
      return;
    }
    this.#set({
      ...known,
      phase: "ready",
      back: { href: watchHref(this.#id), text: watch.value.title },
      title: { ...TITLE_FIELD, value: watch.value.title },
      urls: urlFields(watch.value),
      removal: removalOf(watch.value.title),
    });
  }

  /** Keeps the field `key` as typed. */
  public readonly setField = (key: FieldKey, value: string): void => {
    if (key === "title") {
      this.#set({ ...this.#view, title: { ...this.#view.title, value } });
      return;
    }
    const urls = this.#view.urls.map((url) => (url.key === key ? { ...url, value } : url));
    this.#set({ ...this.#view, urls });
  };

  /** Sends the watch, from the form's submission `event`, which goes no further. */
  public readonly submit = async (event: {
    readonly preventDefault: () => void;
  }): Promise<void> => {
    event.preventDefault();
    const api = this.#api;
    if (api === undefined || this.#view.saving || this.#view.phase !== "ready") {
      return;
    }
    const fields = checked(this.#view);
    const problems = problemsOf([fields.title, ...fields.urls]);
    if (problems.length > 0) {
      this.#set({
        ...this.#view,
        ...fields,
        problems,
        problemsHeading: problemsHeading(problems.length),
        notSaved: null,
        focus: this.#focus(IDS.problems),
      });
      return;
    }
    this.#set({
      ...this.#view,
      ...fields,
      problems: [],
      problemsHeading: "",
      saving: true,
      saveText: "Saving",
      notSaved: null,
    });
    const id = this.#id;
    const input = inputOf(fields);
    const sent = id === undefined ? await api.createWatch(input) : await api.changeWatch(id, input);
    if (!sent.ok) {
      this.#set({
        ...this.#view,
        saving: false,
        saveText: this.#view.submitLabel,
        canSignIn: this.#view.canSignIn || sent.signIn,
        notSaved: sent.error,
        focus: this.#focus(IDS.submit),
      });
      return;
    }
    // The page is left, so the button keeps waiting, and the watch's page says it was saved.
    markSaved(this.#storage, sent.value.id, id === undefined ? "new" : "changed");
    this.#context.navigate(watchHref(sent.value.id));
  };

  /** Shows the removal's confirmation. */
  public readonly askToRemove = (): void => {
    const { removal } = this.#view;
    if (removal !== null) {
      this.#set({
        ...this.#view,
        removal: { ...removal, asking: true, failed: null },
        focus: this.#focus(IDS.question),
      });
    }
  };

  /** Hides the removal's confirmation, removing nothing. */
  public readonly keep = (): void => {
    const { removal } = this.#view;
    if (removal !== null && !removal.busy) {
      this.#set({
        ...this.#view,
        removal: { ...removal, asking: false, failed: null },
        focus: this.#focus(IDS.ask),
      });
    }
  };

  /** Removes the watch, once confirmed, and sends the browser to `/`. */
  public readonly remove = async (): Promise<void> => {
    const api = this.#api;
    const id = this.#id;
    const { removal } = this.#view;
    if (api === undefined || id === undefined || removal?.asking !== true || removal.busy) {
      return;
    }
    this.#set({
      ...this.#view,
      removal: { ...removal, busy: true, yesText: "Removing", failed: null },
    });
    const removed = await api.removeWatch(id);
    if (!removed.ok) {
      this.#set({
        ...this.#view,
        canSignIn: this.#view.canSignIn || removed.signIn,
        removal: { ...removal, busy: false, yesText: YES, failed: removed.error },
        focus: this.#focus(IDS.remove),
      });
      return;
    }
    // The page is left, so the buttons keep waiting.
    this.#context.navigate("/");
  };

  /** Loads the page again, as "Try again" does. */
  public readonly again = (): void => {
    this.#context.navigate(this.#context.pathname);
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
