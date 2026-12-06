// Each page's component, by the name `router.ts` gives it (E0.8-T01-S01).
import type { Component } from "svelte";

import Home from "./pages/Home.svelte";
import NotFound from "./pages/NotFound.svelte";
import Privacy from "./pages/Privacy.svelte";
import type { PageName } from "./router.ts";

/** The component that draws each page. */
export const pages: Readonly<Record<PageName, Component>> = {
  home: Home,
  privacy: Privacy,
  notFound: NotFound,
};
