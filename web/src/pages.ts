// Each page's component, by the name `router.ts` gives it (E0.8-T01-S01, E0.8-T02-S01, E0.8-T03-S01,
// E0.9-T03-S01).
import type { Component } from "svelte";

import type { Context } from "./context.ts";
import Admin from "./pages/Admin.svelte";
import Home from "./pages/Home.svelte";
import NotFound from "./pages/NotFound.svelte";
import Privacy from "./pages/Privacy.svelte";
import Sailing from "./pages/Sailing.svelte";
import Settings from "./pages/Settings.svelte";
import Watch from "./pages/Watch.svelte";
import WatchForm from "./pages/WatchForm.svelte";
// import/max-dependencies is silenced for the next import only: this map is the one place that
// names every page's component, one import a page, so its imports grow with the pages.
// oxlint-disable-next-line import/max-dependencies -- One import a page, as above.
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
  admin: Admin,
  notFound: NotFound,
  // The watch pages (E0.8-T03-S01): the form serves a new watch and a change alike.
  watchNew: WatchForm,
  watch: Watch,
  watchChange: WatchForm,
};
