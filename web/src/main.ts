// The web app's entry: draws the page the address shows (E0.8-T01-S01).
import { mount } from "svelte";

import "./app.css";
import App from "./App.svelte";
import { pages } from "./pages.ts";
import { resolve } from "./router.ts";

const target = document.querySelector("#app");
if (target === null) {
  throw new Error("index.html has no #app element.");
}
const route = resolve(globalThis.location.pathname);
mount(App, { target, props: { page: pages[route.page] } });
