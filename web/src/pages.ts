// Each page's component, by the name `router.ts` gives it (E0.8-T01-S01, E0.8-T02-S01).
import type { Component } from "svelte";

import type { Context } from "./context.ts";
import Home from "./pages/Home.svelte";
import NotFound from "./pages/NotFound.svelte";
import Privacy from "./pages/Privacy.svelte";
import Sailing from "./pages/Sailing.svelte";
import Settings from "./pages/Settings.svelte";
import type { PageName } from "./router.ts";

/** What every page is given. */
export interface PageProps {
  readonly context: Context;
}

/** The component that draws each page. */
export const pages: Readonly<Record<PageName, Component<PageProps>>> = {
  home: Home,
  settings: Settings,
  privacy: Privacy,
  sailing: Sailing,
  notFound: NotFound,
};
