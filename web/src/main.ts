// The web app's entry: loads Clerk, logs the user in if they are signed in, and draws the page the
// address shows (E0.8-T01-S01, E0.8-T02-S01). Wiring only: each step is a tested module's.
import { mount } from "svelte";

import { actingStoreOf, type PageShow, reloadIfRestored, type StorageLike } from "./acting.ts";
import { apiClient } from "./api.ts";
import "./app.css";
import App from "./App.svelte";
import { loadClerk } from "./auth.ts";
import { type Context, intlZone } from "./context.ts";
import { instance } from "./configured.ts";
import { pages } from "./pages.ts";
import { resolve } from "./router.ts";
import { startSession } from "./session.ts";

const target = document.querySelector("#app");
if (target === null) {
  throw new Error("index.html has no #app element.");
}
/** The tab's `sessionStorage`, or `undefined` when the browser refuses it (E0.12-T03-S05). */
function tabStorage(): StorageLike | undefined {
  try {
    return globalThis.sessionStorage;
  } catch {
    return undefined;
  }
}
const send = globalThis.fetch.bind(globalThis);
const reload = (): void => {
  globalThis.location.reload();
};
// A page restored from the back-forward cache, or left behind by acting's change, is loaded again.
globalThis.addEventListener("pageshow", (event: PageShow) => {
  reloadIfRestored(event, reload);
});
const acting = actingStoreOf(tabStorage(), reload);
const session = startSession(
  () => loadClerk(instance),
  (auth) => apiClient(instance.apiOrigin, auth.token, send, acting),
  acting,
);
const context: Context = {
  session: () => session,
  origin: globalThis.location.origin,
  pathname: globalThis.location.pathname,
  browserZone: intlZone,
  navigate: (path) => {
    globalThis.location.assign(path);
  },
  acting,
};
const route = resolve(context.pathname);
mount(App, { target, props: { page: pages[route.page], context } });
