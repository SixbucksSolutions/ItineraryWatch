// The web app's entry: loads Clerk, logs the user in if they are signed in, and draws the page the
// address shows (E0.8-T01-S01, E0.8-T02-S01). Wiring only: each step is a tested module's.
import { mount } from "svelte";

import { apiClient } from "./api.ts";
import "./app.css";
import App from "./App.svelte";
import { loadClerk } from "./auth.ts";
import { type Context, intlZone, tabActing } from "./context.ts";
import { instance } from "./configured.ts";
import { pages } from "./pages.ts";
import { resolve } from "./router.ts";
import { boundedSession, startSession } from "./session.ts";
import { waitsForSession } from "./shell.ts";

const target = document.querySelector("#app");
if (target === null) {
  throw new Error("index.html has no #app element.");
}
const send = globalThis.fetch.bind(globalThis);
const acting = tabActing();
// A page waits at most 10 seconds for the session, then is drawn as when Clerk is unavailable (D262).
const session = boundedSession(
  startSession(
    () => loadClerk(instance),
    (auth) => apiClient(instance.apiOrigin, auth.token, send, acting),
    acting,
  ),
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
mount(App, {
  target,
  props: { page: pages[route.page], context, waits: waitsForSession(route.page) },
});
