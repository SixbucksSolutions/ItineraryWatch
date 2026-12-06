// The watch's form, at `/watches/new` and, filled in, at `/watches/{id}/change` (E0.8-T03-S01, D2).
// RFC 2119 keywords; the capitals are load-bearing.
//
// - **A watch has a title and at most one search URL a line** (D2): the form has one URL field for
//   each line `watch-api.ts` names, each optional, and sends only the lines filled in, trimmed.
// - **A new watch is sent with `POST /watches`**, and the browser goes to its page on a 201; **a
//   change with `PATCH /watches/{id}`**, the title and the whole list of searches, and the browser
//   goes back to the watch's page on a 200.
// - **An empty title, one over 100 characters and no search at all are refused before anything is
//   sent**, in the words the API's own 400s get (`api.ts`' `WORDS`). The API checks the rest.
// - **Signed out, the page asks the user to sign in**, comes back here after, and calls nothing.
import { type Api, WORDS } from "./api.ts";
import { type Context, signIn } from "./context.ts";
import { watchHref } from "./home.ts";
import { resolve } from "./router.ts";
import { type CruiseLine, LINES, type Search, type Watch, type WatchInput } from "./watch-api.ts";

/** One line's search URL field. */
export interface UrlField {
  readonly cruiseLine: CruiseLine;
  /** The field's element id. */
  readonly id: string;
  readonly label: string;
  readonly url: string;
}

/** The form's state. */
export interface WatchFormView {
  /** Whether the session, or the watch to change, is still being read. */
  readonly loading: boolean;
  /** Whether "Sign in" is offered, with `prompt`. */
  readonly canSignIn: boolean;
  /** The sentence that asks a signed-out user to sign in, or `null`. */
  readonly prompt: string | null;
  /** Whether the watch to change was not found: the "Not found" page is shown. */
  readonly notFound: boolean;
  /** Whether the form is shown. */
  readonly ready: boolean;
  readonly heading: string;
  readonly submitLabel: string;
  /** Where "Cancel" goes: `/`, or the watch's own page. */
  readonly cancelHref: string;
  readonly title: string;
  readonly urls: readonly UrlField[];
  /** Whether the watch is being sent, so that the button waits. */
  readonly busy: boolean;
  /** The last failure, in words, or `null`. */
  readonly error: string | null;
}

/** The longest title the API takes, in characters (D99). */
export const MAX_TITLE = 100;

/** The fields, one for each line, each filled in from `watch`'s search of its line, if any. */
export function urlFields(watch?: Watch): readonly UrlField[] {
  return LINES.map(({ cruiseLine, name }) => ({
    cruiseLine,
    id: `url-${cruiseLine}`,
    label: `${name} search URL`,
    url: watch?.searches.find((search) => search.cruiseLine === cruiseLine)?.url ?? "",
  }));
}

/** The form's state before the session is known. */
export const LOADING: WatchFormView = {
  loading: true,
  canSignIn: false,
  prompt: null,
  notFound: false,
  ready: false,
  heading: "",
  submitLabel: "",
  cancelHref: "/",
  title: "",
  urls: urlFields(),
  busy: false,
  error: null,
};

/** What the form sends for `view`, or the words that refuse it before it is sent. */
export function inputOf(view: WatchFormView): WatchInput | string {
  const title = view.title.trim();
  if (title === "" || Array.from(title).length > MAX_TITLE || /\p{Cc}/u.test(title)) {
    return WORDS.invalidTitle;
  }
  const searches: Search[] = [];
  for (const field of view.urls) {
    const url = field.url.trim();
    if (url !== "") {
      searches.push({ cruiseLine: field.cruiseLine, url });
    }
  }
  return searches.length === 0 ? WORDS.noSearches : { title, searches };
}

/** The form: a new watch's, or, at `/watches/{id}/change`, that watch's, filled in. */
export class WatchForm {
  readonly #context: Context;
  readonly #show: (view: WatchFormView) => void;
  /** The watch being changed, or `undefined` for a new one. */
  readonly #id: string | undefined;
  #view: WatchFormView;
  #api: Api | undefined;

  public constructor(context: Context, show: (view: WatchFormView) => void) {
    this.#context = context;
    this.#show = show;
    const route = resolve(context.pathname);
    const { id } = route.params;
    this.#id = route.page === "watchChange" ? id : undefined;
    this.#view = LOADING;
  }

  #set(view: WatchFormView): void {
    this.#view = view;
    this.#show(view);
  }

  /** The state once the session is known, before the watch, if any, is read. */
  #done(): WatchFormView {
    const id = this.#id;
    return id === undefined
      ? { ...LOADING, loading: false, heading: "New watch", submitLabel: "Make the watch" }
      : {
          ...LOADING,
          loading: false,
          heading: "Change the watch",
          submitLabel: "Save the changes",
          cancelHref: watchHref(id),
        };
  }

  /** Finds the session and, to change a watch, reads it. */
  public async start(): Promise<void> {
    const session = await this.#context.session();
    const done = this.#done();
    if (session.kind === "unavailable") {
      this.#set({ ...done, error: session.error });
      return;
    }
    if (session.kind === "failed") {
      this.#set({ ...done, canSignIn: session.signIn, error: session.error });
      return;
    }
    if (session.kind === "signedOut") {
      const prompt =
        this.#id === undefined ? "Sign in to make a watch." : "Sign in to change this watch.";
      this.#set({ ...done, canSignIn: true, prompt });
      return;
    }
    this.#api = session.api;
    if (this.#id === undefined) {
      this.#set({ ...done, ready: true });
      return;
    }
    const watch = await session.api.watch(this.#id);
    if (!watch.ok) {
      const notFound = watch.error === WORDS.notFound;
      this.#set({
        ...done,
        notFound,
        canSignIn: watch.signIn,
        error: notFound ? null : watch.error,
      });
      return;
    }
    this.#set({ ...done, ready: true, title: watch.value.title, urls: urlFields(watch.value) });
  }

  /** Keeps the title as typed. */
  public readonly setTitle = (title: string): void => {
    this.#set({ ...this.#view, title });
  };

  /** Keeps `line`'s URL as typed. */
  public readonly setUrl = (line: CruiseLine, url: string): void => {
    const urls = this.#view.urls.map((field) =>
      field.cruiseLine === line ? { ...field, url } : field,
    );
    this.#set({ ...this.#view, urls });
  };

  /** Sends the watch, from the form's submission `event`, which goes no further. */
  public readonly submit = async (event: {
    readonly preventDefault: () => void;
  }): Promise<void> => {
    event.preventDefault();
    const api = this.#api;
    if (api === undefined || this.#view.busy) {
      return;
    }
    const input = inputOf(this.#view);
    if (typeof input === "string") {
      this.#set({ ...this.#view, error: input });
      return;
    }
    this.#set({ ...this.#view, busy: true, error: null });
    const id = this.#id;
    const sent = id === undefined ? await api.createWatch(input) : await api.changeWatch(id, input);
    if (!sent.ok) {
      this.#set({
        ...this.#view,
        busy: false,
        canSignIn: this.#view.canSignIn || sent.signIn,
        error: sent.error,
      });
      return;
    }
    // The page is left, so the button keeps waiting.
    this.#context.navigate(watchHref(sent.value.id));
  };

  /** Sends the browser to sign in, to come back here; shows the failure, if any. */
  public readonly signIn = async (): Promise<void> => {
    const error = await signIn(this.#context);
    if (error !== null) {
      this.#set({ ...this.#view, error });
    }
  };
}
