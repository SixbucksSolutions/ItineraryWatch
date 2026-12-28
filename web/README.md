# ItineraryWatch web app

RFC 2119 keywords; the capitals are load-bearing.

This is ItineraryWatch's web app (D13, D40): Svelte 5 on Vite, in TypeScript, built as static files
and served by Cloudflare Workers static assets at the instance's domain. It talks to the instance's
API and Clerk's Frontend API only (D13, D120 4), each named by the instance's values ([The
instance's values](#the-instances-values)). E0.8-T01-S01 made it, with the signed-out home page at
`/`, which says what ItineraryWatch is. E0.8-T02-S01 added signing in through Clerk's Account
Portal, the signed-in `/` with the caller's watches, and `/settings`, the caller's time zone
([Signing in](#signing-in)). E0.8-T02-S02 added the privacy policy at `/privacy`, linked from every
page. E0.8-T03-S01 added the watch pages: a new watch, a watch, and its change ([The watch
pages](#the-watch-pages)). E0.8-T03-S02 added a sailing's history page, and E0.8-T06-S01 moved it to
`/sailings/{id}`, the sailing's UUIDv4 (D140) ([A sailing's history](#a-sailings-history)).
E0.9-T03-S01 added `/admin`, which an admin uses to see and run the instance, and which is the one
"Not found" page to anyone else ([The admin page](#the-admin-page)). E0.12-T02-S02 added the
design system: the mock's look in one stylesheet, Inter served by the app, and the shell every page
is drawn in ([The design system](#the-design-system)), with the check that measures it ([The look
check](#the-look-check)).

## Its pages

| Path | Page | Component | Made by |
| --- | --- | --- | --- |
| `/` | `home` | `src/pages/Home.svelte`: signed out, what ItineraryWatch is, an example of a change, how it works and "Sign in"; signed in, the caller's watches, each with its news of the last 7 days or its latest check, drawn whole once every watch's sailings are read (D259) | E0.8-T01-S01, E0.8-T02-S01, E0.12-T03-S01 |
| `/settings` | `settings` | `src/pages/Settings.svelte`: the caller's time zone, as the device's own or a place chosen from a list, and "Sign out", alone (E0.12-T03-S04, D250) | E0.8-T02-S01 |
| `/privacy` | `privacy` | `src/pages/Privacy.svelte`: the instance's privacy policy, signed in or out, and the privacy policy of its Google OAuth app (D120 10) | E0.8-T02-S02 |
| `/watches/new` | `watchNew` | `src/pages/WatchForm.svelte`: a new watch's form, a name and one search's address a line | E0.8-T03-S01, E0.12-T03-S02 |
| `/watches/{id}` | `watch` | `src/pages/Watch.svelte`: the watch, opened on what changed in the last 7 days, then each line in one short block, and "Change or remove this watch" | E0.8-T03-S01, E0.12-T03-S02 |
| `/watches/{id}/change` | `watchChange` | `src/pages/WatchForm.svelte`: the form, filled in from the watch, and its removal | E0.8-T03-S01, E0.12-T03-S02 |
| `/sailings/{id}` | `sailing` | `src/pages/Sailing.svelte`: whether a sailing is listed now, its latest change as "Was" and "Now", its days, and its earlier changes and searches folded; a 404 is `NotFound.svelte` itself | E0.8-T03-S02, E0.8-T06-S01, E0.12-T03-S03 |
| `/admin` | `admin` | `src/pages/Admin.svelte`: for an admin, one sentence on the instance's state, then the failing searches, the other searches, each cruise line's use with its pause switch, and the reminder setting; to anyone else, `NotFound.svelte` itself | E0.9-T03-S01 |
| Any other path | `notFound` | `src/pages/NotFound.svelte`: the one "Not found" page, with the mock's button back to the caller's watches or to the home page, as the session gives it (D262); a link inside one of its sentences would still be held by D256's rule in `scripts/look.ts`, which every page shares | E0.8-T01-S01, E0.12-T03-S01 |

- **Every page MUST link to `/privacy`**, from the footer in `src/App.svelte`, signed in or out:
  Google asks that an OAuth app's privacy policy be prominent in its interface (E0.8-T02-S02).
- **The privacy policy is Terry's instance's, and MUST be true of it**: each statement in it is
  checked against this repository, and its text MUST NOT change without Terry's approval (D120 10,
  D132). Its contact is `privacy@itinerarywatch.com`, which Terry approved with the text (D134).

## What is here

| Path | Holds |
| --- | --- |
| `package.json`, `package-lock.json` | The web app's own dependencies, each pinned to an exact version (D77), and its npm scripts. The root `package.json` holds the Markdown checks only |
| `index.html` | The one HTML page, which Vite builds with the hashed script and stylesheet, and which preloads the font |
| `public/fonts/` | Inter's variable font, named by its hash, and its licence, which Vite copies into `dist/fonts/` as they are ([The font](#the-font)) |
| `src/main.ts` | The entry: it starts loading Clerk and the session, asks the router for the address's page and mounts it |
| `src/router.ts` | The router: a path to the name of its page |
| `src/pages.ts` | Each page's name to its Svelte component |
| `src/shell.ts` | Which pages wait for the session, and which are drawn at once (D262) |
| `src/instance.ts` | Reads the instance's values from `ITINERARYWATCH_INSTANCE` and checks the app's part ("The instance's values") |
| `src/configured.ts` | The app's part of the instance's values, which the build writes into the bundle |
| `src/auth.ts` | The sign-in, `Auth`, behind a small interface over Clerk's package: whether a user is signed in, the session's token, sign-in and sign-out |
| `src/api.ts`, `src/api-send.ts` | The API's client: a fresh token before each call, `X-Act-As` while acting, and every failure mapped to words |
| `src/session.ts` | The page load's session: Clerk loaded, then `POST /login` when a user is signed in |
| `src/context.ts` | What every page is given, the sign-in every page offers, the sign-out that only `/settings` draws, and the header's state and links |
| `src/home.ts`, `src/home-rows.ts`, `src/settings.ts`, `src/not-found.ts` | The state of `/` and its rows, of `/settings`, its places by region and its words, and of "Not found" |
| `src/watch-api.ts`, `src/watch-changes.ts` | The client's watch routes and `GET /sailings?watch={id}`, the supported lines and their names, and the readers that check each answer's shape; and the reader of a listed sailing's days of change and its `changes` (E0.12-T04-S01, D269) |
| `src/checks-facts.ts` | The readers of the checks' two facts, `lastCheckDay` and `checksStopped`, and of a day and a list of days, which `src/api.ts` and `src/watch-api.ts` use (E0.12-T02-S03, D247) |
| `src/watch-form.ts`, `src/watch-form-view.ts`, `src/watch-fields.ts` | The watch's form, new or changed, and its removal: its state, its words, and its fields with what the form can tell of them before sending |
| `src/watch-page.ts`, `src/watch-lines.ts`, `src/watch-news.ts`, `src/watch-folds.ts` | A watch's page: its state and reads; each line's words and "What changed" when nothing is news; the news, grouped by day, each change's kind and lines from its sailing's `changes` (D269); and the folds left open, kept for the tab |
| `src/watch-words.ts`, `src/Pieces.svelte` | A sentence in its pieces, its dates and times apart, and the component that draws one |
| `src/sailing.ts` | The state of a sailing's page: loading, not found, sign in, a failure, or the sailing read |
| `src/sailing-found.ts` | A sailing that was read, as its page shows it: whether it is listed now, the latest change, its days, its earlier changes and its searches |
| `src/sailing-parts.ts` | The pieces a sailing's page is drawn from: a sentence's words and dates, a day of an itinerary, and a change as "Was" and "Now" |
| `src/sailing-changes.ts` | What differs between two versions of a sailing, as "Was" and "Now", and which days are news |
| `src/sailing-history.ts` | A sailing's path, `/sailings/{id}`, on the web app and the API, the API's query, and the reader that checks its answer whole |
| `src/admin-api.ts` | The client's admin routes (`/admin/searches`, `/admin/lines`, `/admin/settings` and `/admin/users`), and the readers that check each answer whole |
| `src/acting.ts`, `src/acting-ended.ts`, `src/acting-dom.ts` | Acting as another user: whom the tab acts as, kept in its `sessionStorage`, the bar's words, the note when the API's 404 ended it, and the bar's height and the list's place, measured in the page ([Acting as another user](#acting-as-another-user)) |
| `src/act-as.ts`, `src/act-as-words.ts`, `src/act-as-place.ts`, `src/act-as-people.ts` | "Act as someone else" on `/admin`: the field and its list, their words, where the list goes, and the people, or the note that they could not be loaded |
| `src/admin-view.ts`, `src/admin-lead.ts`, `src/admin.ts` | The admin page's words for a search, a line's use, a time taken and the reminder setting; its opening sentence, where checks have stopped and what a change said; and its state |
| `src/uuid.ts` | The one check of a sailing's id, a UUIDv4 in lowercase with hyphens (D140) |
| `src/time.ts` | The dates and times a person reads (D67, D120 6) |
| `src/testing.ts`, `src/fake-clerk.ts` | The tests' fakes: a `fetch` that records each request, and a Clerk whose every token is new |
| `src/admin-fixtures.ts` | The admin routes' answers, made up, for the admin page's tests |
| `src/headers.ts` | Cloudflare's `_headers` file: the cache rules and the security headers, and the check of a font's name against its hash |
| `src/tokens.ts` | The design's color tokens, read from `app.css`, the pairs they are drawn in, and WCAG's contrast ratio ([The design system](#the-design-system)) |
| `src/icons.ts`, `src/Icon.svelte` | The design's icons, and the component that draws one |
| `src/App.svelte`, `src/pages/*.svelte`, `src/*.svelte` | The components: markup and wiring only. `App.svelte` is the shell: the skip link, the acting bar (`ActingBar.svelte`), the header, the note that acting ended (`ActingEnded.svelte`) and the footer |
| `src/svelte-ambient.d.ts` | The `*.svelte` module's type for plain `tsc` and oxlint's type-aware rules, since svelte-check 4.8.1 removes Svelte's own from `node_modules` on every run; `tsconfig.svelte.json` leaves it out |
| `src/app.css` | The one stylesheet, which is the design system |
| `src/*.test.ts` | Vitest's unit tests of the `.ts` modules |
| `scripts/check-headers.ts` | The build's check that `dist/_headers` gives every hashed file and every font its immutable rule, and that each font's name carries its hash |
| `scripts/look-check.ts`, `scripts/look.ts`, `scripts/look-measure.ts`, `scripts/look-plant.ts`, `scripts/look-signed-in.ts` | The look check, run on the host and not in CI: the runner, its rules, its measuring in the page, its planted faults, and its signed-in admin through the measuring tool's fakes ([The look check](#the-look-check)) |
| `scripts/look-pages.ts`, `scripts/look-rule.ts`, `scripts/look-rules.ts`, `scripts/look-rule-*.ts`, `scripts/look-fixtures.ts`, `scripts/look-fixture-*.ts` | The look check's pages, a block a T03 story; what a rule of its own module is, the registered rules and each rule; and the registered fixtures, each a page's own fake data (D257) |
| `scripts/look-acting.ts` | The look check's made-up people to act as, the pages drawn while acting, and the tab's `sessionStorage` each page is loaded with |
| `scripts/deploy.ts`, `scripts/redact.ts` | `npm run deploy`: `wrangler deploy --config wrangler.generated.json`, each line it prints redacted, its exit status kept |
| `scripts/measure.ts`, `scripts/measure-*.ts` | `npm run measure`, the page-load measuring tool ("Measuring page loads"): `measure.ts` is its command line, and the modules it runs are `measure-session.ts` (the browser and the runs), `measure-run.ts`, `measure-plan.ts` (the walk), `measure-page.ts` (the recorder in the page), `measure-intercept.ts`, `measure-fakes.ts`, `measure-clerk.ts` and `measure-world.ts` (the fakes of the API and of Clerk, and their made-up data), `measure-build.ts` and `measure-server.ts` (the local build and its server), `measure-headers.ts`, `measure-network.ts`, `measure-origins.ts`, `measure-text.ts`, `measure-stats.ts`, `measure-throttle.ts` and `measure-report.ts` |
| `scripts/*.test.ts`, `scripts/tsconfig.json` | The scripts' tests, and their type check, with Node's types and the browser's, which the look check's measuring needs |
| `vite.config.ts` | Vite's and Vitest's configuration, and the plugin that writes `_headers` |
| `wrangler.jsonc` | The Worker's configuration, but for its one route |
| `src/worker-config.ts` | Writes `wrangler.generated.json`, not committed: `wrangler.jsonc` with the instance's domain as its one route and its `webWorkerName` as the Worker's name |
| `tsconfig.json`, `tsconfig.svelte.json`, `.oxlintrc.json`, `biome.jsonc`, `.prettierrc.json`, `.prettierignore` | The checks' configuration |

## The rules for its code

- **No `.js`, `.mjs` or `.cjs` file MAY be written in `web/`** (v0.8's rules): its configuration
  files are TypeScript, or JSON and JSONC where the tool reads them. No `svelte.config.*` file is
  kept, since the Svelte plugin's defaults serve.
- **A `.svelte` component MUST hold only markup and the wiring of its state to `.ts` modules**
  (D120 11): anything with a branch, a format or a call to the API MUST live in a `.ts` module,
  which is type-checked and unit-tested. `svelte-check` now type-checks each component's script
  too (`npm run check:svelte`), so the rule is no longer there for want of a check: it stays
  because it is good design.
- **A page is added in two places**: its name and its path's pattern in `src/router.ts`, with a
  test in `src/router.test.ts`, and its component in `src/pages.ts`. A path no pattern matches is
  the one "Not found" page.
- **No secret MAY be put anywhere in `web/`**: everything in it is built into the page and served
  to every visitor.

## Its checks

**Run them from `web/`, after `npm ci --ignore-scripts`, with the Node in the root's `.nvmrc`.**
CI runs the same on every pull request and every push to `main` (`.github/workflows/web.yml`), and
a finding in any of them MUST fail it (D30).

| Command | Runs |
| --- | --- |
| `npm run typecheck` | TypeScript 7.1's native compiler, `tsc` in the `typescript` package, with `--noEmit`: `tsconfig.json` for the `.ts` modules, their tests and `vite.config.ts`, then `scripts/tsconfig.json` for the scripts |
| `npm run check:svelte` | `svelte-check --tsconfig ./tsconfig.svelte.json --fail-on-warnings`: type-checks each component's script and markup, with the same strictness as `tsconfig.json`, and fails on a Svelte compiler warning such as an a11y one. It needs `ITINERARYWATCH_INSTANCE`, as the build does, since svelte-check loads `vite.config.ts` as its Svelte config |
| `npm run lint:oxlint` | `oxlint` with its correctness, suspicious, perf and pedantic categories and its type-aware rules, from `oxlint-tsgolint` (D29, D30) |
| `npm run lint:biome` | Biome's linter with its recommended rules; its formatter is off (D30) |
| `npm run lint` | Both linters |
| `npm run format:check` | Prettier, with its Svelte plugin, on every file but Markdown, the lockfile and the build |
| `npm run test` | Vitest's unit tests, once |
| `npm run build` | Vite's build, into `dist/` |
| `npm run check:headers` | `node scripts/check-headers.ts`, run by Node's own type stripping: fails unless `dist/_headers` gives every file in `dist/assets/` and every font in `dist/fonts/` its immutable rule, and each font's name starts with its own SHA-256 |
| `npm run check:worker` | `wrangler deploy --dry-run --config wrangler.generated.json`: reads the configuration the build wrote and `dist/`, and stops before any call to Cloudflare's account |
| `npm run check` | All of the above, in that order |

- **TypeScript 7 support in svelte-check is labelled experimental upstream**, and its results can
  differ from TypeScript 5's and 6's. It checks `.svelte` files through a content mapper,
  `@sveltejs/ts-content-mapper`, which is why `tsconfig.svelte.json` exists: `contentMappers` in
  `tsconfig.json` makes plain `tsc` fail with TS18068, since it wants `--runExternalCode`.
  `tsconfig.svelte.json` extends `tsconfig.json`, adds the components and the mapper, and so keeps
  every file `tsconfig.json` checks but `src/svelte-ambient.d.ts`. The scripts are `tsc`'s alone,
  through `scripts/tsconfig.json`.
- **`src/svelte-ambient.d.ts` exists because svelte-check 4.8.1 blanks Svelte's own `*.svelte`
  declaration in `node_modules` on every run** (`removeSvelteAmbientDeclarations`, so that a missing
  component is an error). Without the file, `tsc` and oxlint would fail on every `.svelte` import
  after any `check:svelte` run; with it, the checks MAY run in any order. `tsconfig.svelte.json`
  excludes it, so that svelte-check still refuses an import of a component that does not exist.
- **`npm ci --ignore-scripts` is enough**: the lifecycle scripts in the tree are esbuild's and
  workerd's, which only check the platform binaries npm installs from their optional dependencies;
  `fsevents`', an optional dependency for macOS that npm does not install on Linux; and two that
  came with Clerk's package, `core-js`' and `browser-tabs-lock`'s `postinstall`, which only print a
  message. None is needed.
- **Each rule turned off or changed is listed in its linter's configuration with a one-line
  reason** (D30), and a rule MAY be silenced in one place only with an inline comment that names
  it and gives the reason.
- **Markdown in `web/` is the root's**: this README passes `npm run lint:md` at the repository's
  root, and Prettier leaves it alone.

## Measuring page loads

**`scripts/measure.ts` measures how each page loads** (E0.12-T02-S01, D246): Largest Contentful
Paint, Cumulative Layout Shift at load and on going to another page, text drawn and then replaced by
other words, the fonts Chrome drew the text in and whether any swapped (E0.12-T04-S02), and bytes
loaded by the app's, the API's and Clerk's origins, each page at 390, 1280
and 2560 pixels wide, cold (a new browser context, an empty cache) and warm (reached by a link in
the same context). Each cell is run 5 times and written as `median [min–max]`. RFC 2119 keywords,
and the capitals are load-bearing. **The method, the throttling's values and where they come from,
and the baseline's numbers are in
[`docs/runs/v0.12-beautification.md`](../docs/runs/v0.12-beautification.md).**

```sh
node scripts/measure.ts local --out <file> [--runs 5] [--widths 390,1280,2560] [--tools <dir>]
node scripts/measure.ts live <origin> --out <file> [--runs 5] [--widths 390,1280,2560] [--tools <dir>]
node scripts/measure.ts table <file>
node scripts/measure.ts compare <first file> <second file>
```

`npm run measure -- <arguments>` is the same.

- **`local` builds the app, serves it and fakes what it calls.** It runs `vite build` into a folder
  of its own under the system's temporary folder, with `instance.example.json`'s values and a
  `pk_live_` key made at run time from its Frontend API, so that Clerk's library loads from that
  origin as it does on the live site, and **nothing new is committed**. A small Node server serves
  that build, applies `dist/_headers`, and answers a page's address that no file holds with
  `index.html`, as the Worker does. The signed-in pages are measured against fakes of Clerk's
  Frontend API and of the API, on `https://clerk.example.com` and `https://api.example.com`
  (`measure-clerk.ts`, `measure-fakes.ts`). **A request to either origin that no fake answers stops
  the run.** **The fake answers the walk's sailing's history alone** (E0.12-T04-S01, D269): a
  watch's page reads no history, each sailing's changes being in `GET /sailings?watch=`'s answer,
  which the fake gives with its `changes`, so a page that asked for another sailing's history
  would stop the run. The folder is removed when the run ends.
- **`live` measures the live site's signed-out pages**, `/`, `/privacy` and `/no-such-page`, and
  only reads them: the API's and Clerk's origins are read from the live page's Content Security
  Policy, a `GET` to Clerk's origin is let through, and any other request to either origin is
  refused and stops the run. **It MUST NOT be given an origin that is not the instance's own.**
- **Every run is throttled the same way, cold and warm**: 150ms of latency, 9,216 Kbps each way and
  no CPU slowdown (`measure-throttle.ts`, and the record, for Lighthouse's values it comes from).
  Chrome's emulation does not reach a request the tool answers itself, so each fake's answer is held
  back by the same latency and the time its bytes take.
- **What the host needs**: Node from the root's `.nvmrc`; the Chromium headless shell that
  `playwright-core` 1.66.0 expects, under `~/.cache/ms-playwright`; and the mock's tools folder
  (`--tools`, `/home/ubuntu/.cache/itinerarywatch-mock/tools` by default), which holds the
  `fonts.conf` and the libraries the shell needs, and which the tool reads and never changes.
  **No browser is in the repository or in CI**, and the CI runs the tool's unit tests only.
- **The one dependency is `playwright-core`, pinned to `1.66.0`** like every other (D77), with
  Playwright's driver and none of its browsers. A newer version expects another Chromium revision,
  so its pin and the host's browser MUST be moved together.
- **A font swap is read from the fonts Chrome drew the text in, not from CSS** (E0.12-T04-S02,
  D253): the computed `font-family` stays the same when a face arrives late, so it cannot show a
  swap. `scripts/measure-font-reader.ts` asks the Chrome DevTools Protocol's
  `CSS.getPlatformFontsForNode` for every text node Chrome laid out and shows, less `.hidden-text`
  (D262), when Chrome reports the page's first contentful paint, every 100ms after it, and once
  more at rest, and **a text whose words stay the same while its fonts change is a swap**
  (`scripts/measure-fonts.ts`). `table` writes a second table of each cell's swaps, how many runs
  drew in a web font at the first reading and at rest, and how long after the first paint the
  first reading was. **The target is also not met when a run read no font at rest, or when a
  run's first reading held no web font and its reading at rest held one.** **Its blind spots**:
  a text node replaced by another with the same words in another font (caught only by that
  whole-page rule); a form control's value and placeholder, a pseudo-element's text, and text in a
  shadow root or an iframe; a fallback drawn for less than about one interval (100ms plus the
  reading's own time); and the first reading's lag after the first paint, from 2ms before to 16ms
  after it in the after's runs. In all 360 samples of the after each run's fonts at the first
  reading were its fonts at rest. **It MUST NOT be trusted for a face with `font-display: block` or
  `auto`**:
  Chrome lays out text in the fallback while it hides it in the block period, so the reading
  takes a hidden fallback for a drawn one and reports a swap that nobody saw. Inter is preloaded
  and `optional`, for which Chrome holds the first paint until the font is there or its 100ms
  have passed, so no reading of the app's pages falls in a block period. The record's
  "The font-swap reading" holds the planted probe that shows both.
- **Two runs of one build agree within the noise**: `compare` lists each cell and metric whose
  ranges do not overlap and whose medians differ by more than 100ms of LCP, 0.005 of CLS or 2% of
  bytes, and each count of replaced texts whose ranges do not overlap and whose medians differ.
- **The pure parts have unit tests** (`scripts/measure-*.test.ts`): the throttle, the statistics,
  the `_headers` rules, the text analysis, the fonts' readings and swaps, the build's instance, the
  report, and both fakes, which the app's own readers MUST accept, or the tests fail.

## How it builds

**`npm run build` writes `dist/`**, which the Worker serves whole:

- **`dist/index.html`**, the one page, which loads the hashed script and stylesheet.
- **`dist/assets/`**, the hashed scripts and styles: Vite names each by its content's hash, so a
  changed file is a new name. No asset is inlined, and no source map is published.
- **`dist/fonts/`**, copied as it is from `public/fonts/`: the font, which Vite does not rename, so
  its own name carries its hash ([The font](#the-font)), and its licence.
- **`dist/_headers`**, Cloudflare's headers file, written by `vite.config.ts` from the instance's
  values and the build's own file names (`src/headers.ts`, D120 8):
  - **Every response is `Cache-Control: no-cache`**, so a browser revalidates `index.html`, which
    the Worker also serves for every path it does not hold, on every load.
  - **Each hashed file the build wrote, and each font in `public/fonts/`, is `public,
    max-age=31536000, immutable`**, in a rule of its own. **A wildcard such as `/assets/*` MUST
    NOT be used**: the Worker answers a path it does not hold, such as an old build's script,
    with `index.html`, which would then be cached for a year under a name a later build MAY serve
    again.
  - **The Content Security Policy** allows the app's own scripts, styles, images and fonts only,
    connections to the API's origin and Clerk's Frontend API's origin, both from the instance's values,
    and workers from `blob:` URLs, with `default-src 'none'`, no inline script or style,
    `base-uri`, `form-action` and `frame-ancestors` all `'none'`. [Its sources](#the-content-security-policy)
    gives the reason for each.
  - **The hardening headers**: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
    `Referrer-Policy: no-referrer`, `Cross-Origin-Opener-Policy` and
    `Cross-Origin-Resource-Policy` `same-origin`, a `Permissions-Policy` that refuses the camera,
    the microphone, the location, payment and USB, and `Strict-Transport-Security` for a year,
    without `includeSubDomains`, so that no other name in the zone is bound by it.

## The design system

**`src/app.css` is the mock's look, written again for the app** (E0.12-T02-S02, D208, D213): the
mock in `/home/ubuntu/.cache/itinerarywatch-mock/final/` on the host is the reference, and its
`notes.md` holds the specification. The epic's rules hold every page to it
([docs/epics/v0.12.md](../docs/epics/v0.12.md), "Rules for every story").

- **The tokens are custom properties on `:root`**, light, and dark under
  `prefers-color-scheme: dark`, with the mock's values: the page and a quiet panel, ink and soft
  ink, the link (also the focus ring), the text on a main button, the mark (a tag of news) and a
  marked panel, bad, good, acting, and a field's edge, with a hairline's color and the link under
  the pointer. **Yellow MUST mean "news from the last 7 days" and nothing else**, and the acting
  color MUST be used for the acting bar alone.
- **Every pair MUST keep WCAG AAA contrast in light and in dark**: 7:1 for text, 4.5:1 for large
  text, and 3:1 for an edge or the focus ring. `src/tokens.test.ts` reads `app.css` itself, refuses
  any pair in `src/tokens.ts`' `PAIRS` under its ratio, and checks each token against the mock's
  table, with the lowest ratio the mock measured for each.
- **The type is Inter, in rem, so the root's size is the design's scale**: the reader's own size up
  to 2275 pixels of width, then growing with the window, `calc(100% + clamp(0px, 0.7031vw - 16px,
  11.2px))`. Body text is 20px on a phone (small 18, lead 24, h3 22, h2 28, h1 32 and up), 22px
  from 60rem of room (19, 26, 24, 30, and h1 up to 52), 24.75px at 2560 pixels, where nothing is
  under 21px (D210), and 37px at 3840. The wide sizes are set on `.app`'s children by a container
  query on `.app`, so that 200% text gets the narrow layout by itself.
- **Space** is 4, 8, 12, 20, 32, 40, 64 and 112px; a phone's edge is 24px and a wide page's 56px.
  **Radii** are 8px for a tag, 12px for a control and 20px for a panel. **A button or a field is
  56px tall, and a link 48px.**
- **Motion is only for a reader who has not asked for less** (`prefers-reduced-motion:
  no-preference`): pages cross-fade in 220ms with CSS's own `@view-transition { navigation: auto }`
  under a header that stays still (`view-transition-name: site`), a fold opens in 240ms, and
  loading shapes wait 250ms. **Pages stay full page loads, and the app has no client-side router**
  (the epic): a browser without cross-document view transitions changes page with no fade.

**The shell is `src/App.svelte`**: the skip link to `main`, the header with the wordmark and, once a
user is signed in, its links, "Your watches", "Settings" and, for an admin alone, "Admin", the link
to the page shown marked `aria-current` (`src/context.ts`' `navLinks`), then the page, then the
footer with the privacy policy's link. **The header holds no "Sign out"**: it moved to `/settings`,
alone there (E0.12-T03-S04, D250, the mock's ruling 8). The header draws its links only once the
session is known, so nothing in it is drawn twice. **The header holds its signed-in height from the
start** (E0.12-T03-S01, D260, D262): under its links, in the same cell, it draws an admin's three
links from one snippet with them, `inert`, hidden, unseen and going nowhere (`.reserve`,
`src/context.ts`' `reservedLinks`), so it is as tall as an admin's header at every width and text
size, before the session is known, signed out and for any user. So the links arrive without moving
a page already drawn. **A page that does not depend on the session is drawn at once** (the privacy
policy and "Not found"); **every other page waits**: until the session is known the shell lays out
neither it nor the footer (`src/shell.ts`' `waitsForSession`, `src/context.ts`' `HeaderView.known`,
the `.app.unknown` class).

**The shared pieces are CSS classes**, each to be used by T03's pages and by none yet but the shell:
`.button` (outlined), `.button.main` (filled) and `.button.danger` (removal); `.link`, a link
standing alone as a 48px target; `.panel` and `.panel.news`, which reach past the column by their
own padding; a fold, `details` with its `summary`; `.tag`, `.tag.old` and `.tag.plain`, the marks;
`.note`, `.note.good`, `.note.calm` and `.note.bad`, the messages; `.head`, `.part` and `.stack`, a
page's layout; `.soft`, `.small`, `.lead`, `.figures` and `.hidden-text`. E0.12-T03-S01 added, in
its own block of `app.css`: `.rows`, a list whose whole row is one link (`.over`), parted by
hairlines, with its `.name` and `.facts`, and `.rows.watches`; `.changes` and `.wasnow`, a change's
Was and Now; `.times` and `.chunk`, labelled times that never break inside; `.wd`, a weekday with
its date; `time`, a date; `.steps`, numbered steps; `.hero`; `.head.split` with `.tight`, a heading
beside its button; `.note.stopped`, the checks-stopped message; and `.bones` and `.bone`, the
loading shapes, in a `.waiting` element. **A page that waits for its session or its data MUST hold a
`.pending` element meanwhile**: the footer is not drawn while it does, so that nothing drawn moves
when the page arrives. **A page's loading state, `main`'s child `.waiting` or `.loading`, holds the
first screen's height by one shared rule**, `.app > main:has(> .waiting, > .loading)` at
`min-height: 100svh` (D260, D265; svh on every page), which every page relies on and none repeats.
**A page that says a check failed MUST mark that line `.failed-check`**: the look check's
`nothing-changed` rule reads it there. `src/Icon.svelte` draws an icon of `src/icons.ts` in the
text's color, hidden from a screen reader.

**A page T03 has not rebuilt is drawn unstyled but sound**: its elements carry no class, so they
get the type, the colors, the links, and the button's and field's look and size, and plain flow
between them, and nothing of the layout.

### The font

**Inter 4.1's variable font, `web/InterVariable.woff2` of `Inter-4.1.zip`, from Inter's newest
release on GitHub, [rsms/inter v4.1](https://github.com/rsms/inter/releases/tag/v4.1)** (published
2024-11-16), is served from `public/fonts/` as `InterVariable-693b77d4f32ee9b8.woff2`, 352,240
bytes, with the release's `LICENSE.txt`, the SIL Open Font License 1.1, beside it as
`Inter-LICENSE.txt`.

| File | SHA-256 |
| --- | --- |
| `InterVariable-693b77d4f32ee9b8.woff2` | `693b77d4f32ee9b8bfc995589b5fad5e99adf2832738661f5402f9978429a8e3` |
| `Inter-LICENSE.txt` | `262481e844521b326f5ecd053e59b98c8b2da78c8ee1bdbb6e8174305e54935a` |

- **It is served by the app itself** (D207): the Content Security Policy's `font-src 'self'` is
  unchanged.
- **It is preloaded by `index.html`** (`<link rel="preload" as="font" type="font/woff2"
  crossorigin>`), and drawn with **`font-display: optional`**, so that a page is drawn once, in one
  font: Inter when it is there in time, and the system's sans-serif when it is not, never swapped.
- **It is cached for a year, immutable, like every hashed file, and its name is its hash**: the
  first 16 hexadecimal digits of its SHA-256. Vite copies `public/` as it is and does not hash it,
  so the name is given by hand, and `npm run check:headers` and `src/font.test.ts` refuse a font
  whose name does not start its own SHA-256. A changed font is so a new name, as a changed script
  is, and an old name is never served with other bytes. `no-cache` was not chosen: every page load
  would then revalidate the font before using it, a round trip that `font-display: optional` could
  lose, drawing the page in the system's font.
- **The whole variable font is served, not a subset** (D250). **E0.12-T04-S02 measured its cost**:
  a throttled cold first visit draws its first page in the system's font, since Inter arrives
  after the first paint, and every later page in Inter, with no swap on any page.
  `docs/runs/v0.12-beautification.md`, "Inter's cost", holds the numbers: 353 kB never drawn on
  that first page, about 138ms to the scripts, and 52 to 56ms to the first paint. **The architect
  ruled to keep the whole font, with no subset in v0.12** (D270). **Dropping the preload is noted
  as a later option, and nothing more in v0.12**: it would likely remove the first-paint and
  script costs, at the price of Inter on a fast first visit.
- **A new version MUST be taken from Inter's own release**, its name, `index.html`'s preload,
  `app.css`' `@font-face`, `src/font.test.ts`' hash and this section changed together.

## The look check

**`scripts/look-check.ts` measures the built app as the mock's `check.mjs` measured the mock**
(E0.12-T02-S02), with the epic's thresholds (`scripts/look.ts`): WCAG AAA contrast for every text
in light and in dark; the body text's size at each width, and nothing under 18px, or 21px at 2560
pixels; a button or a field at least 56px tall and a link or a fold 48px, in proportion to the
root's size, at least 47.5px wide, in one piece, and not covered; no overflow and no word broken
across lines; every line starting with a capital; one `h1`; the header's links as the
page's session gives them, never "Sign out"; the wordmark, the footer's link and the header's last
item on the column's edges; the skip link shown when it has the focus; and no breach
of the Content Security Policy and no error thrown. It measures at 390 pixels, 390 at 200% text,
1280 and 2560. **A link inside a sentence of body text is exempt from the target's size alone**
(D256, WCAG 2.5.5's exception), on every page by one rule and never by a page's flag: a link drawn
inline, with another word of its block on one of its lines (`inSentence`). A link that stands alone,
a button and a field are never exempt, and the `lone-link` and `link-pair` faults show that one
under 48px, or a pair with only a dot between them, is still found: a word of another link, a
button, a label, a field, `.hidden-text` or what is `aria-hidden` or `inert` is not a sentence's
word. **The `sentence-link` fault is the one that MUST pass**: a link inside a real sentence, under
48px, which shows the exemption at work in the browser. "Not found" has the mock's one button back
(D262), and a link inside one of its sentences would be held by the same rule. **E0.12-T03-S01
ported the mock's `column-edges`, `date-whole`, `fill-padding`, `fill-reach`, `nothing-changed` and
`type-scale` rules** (listed below), `column-edges` with a back link's arrow (`.back svg`) held to
its ink, as the mock holds it. **The mock's rules for pieces that no page draws yet are not
ported**: the acting bar. **It opens every fold before it measures** (E0.12-T03-S03), as the mock's
check opens them, so what a fold holds is measured too. "Nothing changed" is doubted on a page that
holds `.note.stopped`, or beside a line marked `.failed-check` in the same row's `.facts`, or
anywhere on a page whose answer is not in rows.

**It runs on the agentspace host only, never in CI** (the epic), from `web/`, after the build:

```bash
ITINERARYWATCH_INSTANCE="$(< ../instance.example.json)" npm run build
npm run look-check
```

- **It serves `dist/` with Vite's preview on `127.0.0.1`**, every response with the headers
  `dist/_headers` gives every path, so the Content Security Policy is the one Cloudflare serves.
- **The browser is the host's Chromium headless shell, revision 1259**, in `~/.cache/ms-playwright`,
  driven by `playwright-core`, pinned to 1.66.0 (D77), the version that names that revision. It is
  launched with the fonts and libraries the mock's tools unpacked in
  `/home/ubuntu/.cache/itinerarywatch-mock/tools/`, read-only. No browser is downloaded, and
  `playwright-core` has no install script.
- **Signed out, every request to another origin is answered 503**, so nothing leaves the host.
  Clerk's package then loads with no session, as when its Frontend API is down, and each page is
  drawn signed out: **it checks the shell and today's signed-out pages**, eight paths.
- **Signed in, it checks the shell on an admin's home page** (D250), through the measuring tool's
  fakes ([Measuring page loads](#measuring-page-loads)) and each page's own fixtures
  (`scripts/look-signed-in.ts`, D257): a build with a made-up `pk_live_` key, made in a folder of
  its own and removed by its exact path, served by `scripts/measure-server.ts`, and the API's and Clerk's
  requests answered through the Chrome DevTools Protocol's Fetch domain, unthrottled. So the
  header's three links and the header's last item on the column's right edge are measured. A
  request no fake answers is refused and is a finding.
- **It draws these states besides each page's loaded one, and no others** (E0.12-T04-S02,
  `scripts/look-states.ts`), each at all four sizes, light and dark, from its own fixture:
  - **Loading**, signed in, on home, a watch, its change form, a sailing, Settings and Admin: every
    `GET` to the API is held and never answered (`look-fixture-loading.ts`), and the page is
    measured once its loading shapes are there and 400ms more, past the stylesheet's 250ms.
  - **A failed read**, signed in, on the same six pages: every `GET` is the API's 500
    (`look-fixture-failed.ts`), so each page draws its own failure and its "Try again".
  - **A failed login**, signed in, on home and Settings: `POST /login` is the API's 500, and the
    header offers no Admin, since the user is not known.
  - **An empty home**, signed in: `GET /watches` holds no watches (`look-fixture-empty.ts`).
  - **The watch form's summary of errors**, signed in, on `/watches/new`: the form is saved empty
    (`press`), and the page is measured once `#problems` is there.
  - **Clerk unavailable**, signed out, on home, the new watch's form, a watch, a sailing, Settings
    and Admin, which draws "Not found" to anyone it cannot know is an admin: the app's file of
    Clerk's package is failed, so Clerk cannot load.
  - **D262's 10-second fallback**, signed out, on home: Clerk's Frontend API is never answered, and
    the unavailable page MUST NOT be drawn sooner than 10 seconds after the page starts loading.

  **A state MUST be seen before its page is measured**: each names a CSS selector only it draws
  (`ready`), and a state not drawn, or drawn too soon, is a finding. It does not draw a write that
  fails (a watch saved or removed, Settings or Admin saved), a sign-out that fails, a watch or a
  sailing that is not found, a failed read of only one of a page's calls, or any state while acting
  but `scripts/look-acting.ts`'.
- **A page T03 has not rebuilt** (`rebuilt: false` in its list) has its own targets and its own
  broken words listed as not counted, by size, since its markup decides both (D250); the shell's
  always count, and every other rule holds on every page. **T03 rebuilt every page** (D267), so
  every page in `scripts/look-pages.ts` and `scripts/look-acting.ts` is `rebuilt` and nothing is
  left uncounted (E0.12-T04-S02). WCAG 2.5.5's exception for a link inside a sentence is one rule
  (D256), and the privacy policy's long addresses MUST be settled in CSS, never by changing its
  words (D250); the check finds nothing on it at 200% text.
- **`--plant <fault>` plants one fault of a kind in every page before it is measured** (contrast,
  size, body, link, control, covered, overflow, broken, capital, h1, edge, skip, csp, lone-link,
  link-pair, sentence-link, which MUST pass, and, in the signed-in header, nav-link and nav-edge;
  `scripts/look-plant.ts`), `--page <path>` checks one path, `--session signed-in` or `--session
  signed-out` one session, and `--state <state>` the pages drawn in one state; a registered
  rule's own faults are planted by their names too. **A pass MUST NOT be believed until each kind
  but `sentence-link` has been seen to fail**, nor a state's pages until a fault has failed on
  them.
- **It exits 1 on any finding, and 0 when there is none.**

**T03 grows the check in modules of their own** (D257), so that stories running at once add their
own files and touch a shared list in one line:

- **The pages are in `scripts/look-pages.ts`**, in one block a story. A story MUST change only its
  own block: it sets `rebuilt` on its pages and adds them signed in.
- **Each rule the mock's `check.mjs` holds and `look.ts` does not is ported into a module of its
  own**, `scripts/look-rule-<name>.ts`, by the story whose pages draw it, with its test beside it.
  Its `measure` runs in the page and MUST be self-contained, its `judge` is pure and tested, and its
  `plants` are its own faults, at least one, which `--plant` takes by name (`scripts/look-rule.ts`).
  **It is registered by one line in `scripts/look-rules.ts`**, in the order of the names. They are
  listed below. **`acting-bar` reads whom a page acts as from the page's spec**
  (`scripts/look-acting.ts`' `actingOf`), and holds a page that names nobody to having no bar.
- **A page drawn while acting gets its state from its spec** (D264): `scripts/look-acting.ts`'
  `ACTING_PAGES`, listed in S05's block of `scripts/look-pages.ts`, each name whom it acts as, and
  the runner puts that user in the tab's `sessionStorage` before the page's own scripts run, through
  the Chrome DevTools Protocol's `Page.addScriptToEvaluateOnNewDocument`, on the app's origin
  alone, removed once the page has loaded (`scripts/look-check.ts`' `load`). **Every other
  page gets the tab's `sessionStorage` empty**, since the pages of a session share one tab.
  `ENDED_PAGES` are loaded acting as one of `LOST`, a short address and a long one, whom
  `scripts/look-fixture-acting.ts` reads at the login and then answers with the one 404, so that
  acting ends as the page is drawn and the note that says so takes the bar's place. The
  `acting-bar` rule judges that note as it does the bar for staying in view, the 30% cap and
  covering nothing (`judgeHeld`), and its `acting-scrolls` fault plants it too. A flag seeded in
  the storage could not show that place: a flag there when a page loads is shown at its top.
- **A page that needs data the measuring tool's world does not hold gets a fixture of its own**,
  `scripts/look-fixture-<name>.ts`, registered by one line in `scripts/look-fixtures.ts` and asked
  before the world, for the signed-in look check alone. **`scripts/measure-world.ts` MUST NOT
  change for the look check**: it is the baseline's fixture, and T04 measures with it.
- **`scripts/look-rules.test.ts` refuses a rule or a fixture module that is not registered**, two
  rules of one name, a rule with no fault, and a fault's name that another already holds.
- **The rules E0.12-T03-S03 ported**: `day-heading`, each day's heading in "Day by day" on
  one line, but at 200% text; and `first-now`, the first change's "Now" ending within the first
  screen at 390 pixels (844px) and at 2560 (1300px), the mock's numbers, on a sailing's page, or,
  on a sailing no longer listed, its "No longer listed" part starting within it. The
  fixture `scripts/look-fixture-sailing.ts` adds four sailings, its dates counted from the day it
  runs: one changed yesterday and earlier; one last listed the day before yesterday, so no longer
  listed since yesterday; one changed once, weeks ago; and one changed yesterday and no longer
  listed since today, whose "No longer listed" part comes first and so is the one `first-now`
  checks (D265).

The rules ported so far:

| Rule | Story | What it finds | Its fault |
| --- | --- | --- | --- |
| `acting-bar` | E0.12-T03-S05 | A bar where nobody is acted as, or none where someone is; one that does not name them, with Admin in the navigation, its words or Stop off the column's edges, or on two lines at 2560; and a bar, or the note in its place, that leaves the view or takes over 30% of the screen once scrolled, or covers the focus, the skip link or its target | `acting-scrolls`, `acting-covers` |
| `button-edge` | E0.12-T03-S02 | A button in `main` that ends between 0.6px and 24px short of the column's right edge: it MUST end on the edge or well short of it | `button-near-miss` |
| `column-edges` | E0.12-T03-S01 | A heading, a lead, a part, a row's content or a back link's arrow (to its ink) off the column's edge it MUST meet | `column-edge` |
| `date-whole` | E0.12-T03-S01 | A date, a time or a `.nb` chunk broken where its line could hold it whole | `date-broken` |
| `day-heading` | E0.12-T03-S03 | A day's heading in "Day by day" on more than one line, but at 200% text | `day-heading` |
| `fill-padding` | E0.12-T03-S01 | A line of words in a panel, a changed day or a message that reaches into its fill's right padding | `fill-padding` |
| `fill-reach` | E0.12-T03-S01 | A fill, a panel or a changed day, that does not reach past its column by one amount on both sides, the same for every fill on the page | `fill-reach` |
| `first-now` | E0.12-T03-S03 | A sailing's first "Now", or its "No longer listed" part, not within the first screen | `first-now` |
| `nothing-changed` | E0.12-T03-S01 | "Nothing changed" with no date, or beside a stopped or a failed check (`.note.stopped`, `.failed-check`) | `nothing-changed`, `nothing-doubted` |
| `select-text` | E0.12-T03-S04 | A `select`'s chosen text cut off | `select-cut` |
| `type-scale` | E0.12-T03-S01 | A text not the size its class is meant to be at its width; an address inside a sentence (`.address.inline`) keeps the sentence's size | `type-scale` |

## Signing in

**Sign-in goes through Clerk's Account Portal, at the `accounts` subdomain of the instance's
domain, such as `accounts.example.com`** (D120 4). The app
uses Clerk's official JavaScript package for the session and its token only, and draws no sign-in
form of its own.

- **The package is `@clerk/clerk-js`, pinned to 6.50.1 (D77), in its `no-rhc` build**
  (`@clerk/clerk-js/no-rhc`), which `src/auth.ts` imports only when the page loads Clerk. Clerk
  calls it its JavaScript SDK, and its quickstart's npm route uses it with Vite
  (<https://clerk.com/docs/js-frontend/getting-started/quickstart>). Since version 6 its UI is a
  separate bundle, `@clerk/ui`, which is loaded only when it is given to `load()`; the app gives
  none, so no UI, and none of Clerk's styles, is loaded.
  - **Why `no-rhc`**: the package's `exports` offer two builds for a browser, the default and
    `no-rhc` ("no remotely hosted code", made for Clerk's browser extension SDK). Read for this
    story, the default build's code can add a `<script>` from another host: Cloudflare's
    Turnstile CAPTCHA (`challenges.cloudflare.com`), Stripe's (`js.stripe.com`) and Coinbase's
    wallet code, each for a sign-in form or billing that this app does not use. The `no-rhc`
    build holds none of it, its Web3 wallets' modules are stubbed, and it is about 840KB against
    the default's 1.5MB. **Clerk's documentation does not describe `no-rhc`**: it is in the
    package's `exports`, and its contents are from reading the package.
  - **Its size is accepted.** About 456KB of the built 836KB chunk is two word lists of zxcvbn,
    the password-strength estimator, its common passwords and a diceware list, measured for this
    story; zxcvbn's own matching code adds more. They are inlined as string literals in
    `clerk.no-rhc.mjs`, which is already bundled, so Vite cannot tree-shake them, and they serve
    only Clerk's password UI, which this app never loads.
  - **Every upgrade of `@clerk/clerk-js` MUST re-check, before it merges, that the `no-rhc` build
    still exists and that a real sign-in still works** (D135), since Clerk does not document
    `no-rhc` for a web app. The build's check SHOULD also confirm that its code still adds no
    script, style, image or frame from another host.
  - **Its telemetry runs on a development instance only** (its code checks the instance type), so
    nothing is sent to `clerk-telemetry.com` from this production instance.
- **"Sign in"** calls Clerk's `redirectToSignIn` with `redirectUrl` the page's own path on the app's
  origin (`src/auth.ts`' `returnUrl`). With no `signInUrl` given, Clerk's sign-in URL is the
  instance's own, its Account Portal, which comes back to `redirect_url`
  (<https://clerk.com/docs/guides/account-portal/direct-links>).
- **`POST /login` is called once on each page load on which Clerk reports a signed-in user**
  (`src/session.ts`, D104): its answer holds the user's id, which `/users/{id}` and `?user=`
  (D125) need, so a page's own calls follow it. **While an admin acts as another user,
  `GET /users/{id}` for that user is sent at once with it, not after it** (D264), since the acted
  id is already in the tab ([Acting as another user](#acting-as-another-user)). The app keeps
  nothing of its own between page loads, so each load logs in again; the Account Portal's return
  is a page load, so each sign-in is followed by a login.
- **The known cost**: each full page load loads Clerk, gets a token and sends `POST /login` before
  the page's own call, since the app stores nothing of its own.
- **Each API call fetches the session's token from Clerk's `getToken()` just before it is sent**,
  as `Authorization: Bearer`, since a token lives 60 seconds (D106). **The app MUST NOT keep,
  log, show or store a token**; Clerk's package keeps its own, in the browser.
- **A token Clerk does not give is a sign-in that has ended, and the page MUST offer "Sign in"**:
  `getToken()` giving `null`, or rejecting, is not a network failure, and its failure carries
  `signIn` (`src/api.ts`' `Result`), so that `/` and `/settings` show "Sign in" when the session
  ends mid-page.
- **Every failure is shown in words, never as the API's JSON** (`src/api.ts`' `WORDS`): a refused
  token, a record not found, an unknown time zone, a caller with no user yet, API Gateway's
  throttling (429), a server error, API Gateway's own 5xx, a network failure, a sign-in that has
  ended and an answer of the wrong shape each have a sentence.
- **A page MUST tell the API's one 404 by its failure's `notFound` flag, never by its words** (D137
  2): `src/api.ts`' `Result` sets `notFound` on a 404 alone, so that changing a sentence can never
  change what a page does. The watch's page, its change and a sailing's history each draw the one
  "Not found" page from it.
- **"Sign out"** is on `/settings` alone (E0.12-T03-S04, D250), and calls Clerk's `signOut` with
  `redirectUrl` the app's `/`, the signed-out home page. A failed sign-out is said in words there.
- **What a page shows**: the signed-in `/` lists the caller's watches from `GET /watches`, each by
  its title and linked to `/watches/{id}`, with "New watch" (`/watches/new`) and "Settings", and
  "Admin" (`/admin`) for an admin only.
  `/settings` shows the stored time zone from `GET /users/{id}` as one of two choices: the device's
  own time (the browser's `Intl.DateTimeFormat().resolvedOptions().timeZone`), which stores none, or
  a place chosen from the browser's list of zones (`Intl.supportedValuesOf("timeZone")`, grouped by
  region), stored with `PATCH /users/{id}`, a `null` for the device's (D120 6). The API's refusal of
  a zone is shown in words beside the button. Then "Sign out", alone in its own part. A signed-out
  visit to `/settings` asks the visitor to sign in, and comes back to it. A user's address is not
  shown. **Its heading is "Settings" in every state** (D260): a signed-out visitor's "Sign in to see
  your settings", and a failed page's note ("This page could not be loaded" and the API's words,
  with "Try again" or, when the sign-in ended, "Sign in") go under it, and **a failed session
  still gets "Sign out"**. While it loads it draws the mock's shapes after 250ms and says
  "Loading your settings" to a screen reader alone.
- **The tests use a fake Clerk and a fake `fetch`** (`src/fake-clerk.ts`, `src/testing.ts`): no
  test loads Clerk's package or makes a request.

### The Content Security Policy

**Clerk documents the sources its SDKs need on "Configure Clerk Content-Security-Policy headers"**
(<https://clerk.com/docs/guides/secure/best-practices/csp-headers>, read on 2026-12-06). The policy
allows only those this app's build of Clerk loads:

| Directive | Sources | Why |
| --- | --- | --- |
| `default-src` | `'none'` | Nothing is allowed that a directive below does not name |
| `script-src`, `style-src`, `img-src`, `font-src`, `manifest-src` | `'self'` | The app's own hashed files only, with nothing inline |
| `connect-src` | The API's origin and Clerk's Frontend API's origin, both from the instance's values | The API's calls, and Clerk's calls to its Frontend API, which Clerk's page lists under `connect-src` |
| `worker-src` | `blob:` | Clerk's package runs its session's timers, which refresh the token, in a worker it makes from a `blob:` URL; its code warns "Consider adding worker-src blob: to your CSP" when the worker is refused. Clerk's page lists `'self' blob:`; the app has no worker of its own, so `'self'` is left out |
| `base-uri`, `form-action`, `frame-ancestors` | `'none'` | No base, no form sent by the browser, and no framing |

**Left out, since only Clerk's UI components, its CAPTCHA or its sign-in forms need them, and the
Account Portal hosts those:** `script-src` and `frame-src` `https://challenges.cloudflare.com`
(Cloudflare's bot protection) and `https://*.protect.clerk.com`, with `connect-src`
`https://*.protect.clerk.com:*` (Clerk's fraud protection); `img-src` `https://img.clerk.com`; and
`style-src` `'unsafe-inline'`, which Clerk's page needs "due to Clerk's usage of runtime CSS-in-JS
for styling", in its UI. The `no-rhc` build's code names none of those hosts and injects no style.

## The watch pages

**E0.8-T03-S01's three pages manage a user's watches** over the API's watch routes and
`GET /sailings?watch={id}` (`crates/README.md`, `api-lambda`), and **E0.12-T03-S02 rebuilt them in
the design**, as the mock draws them. Each page asks a signed-out visitor to sign in, comes back to
the page after, and calls no API; a sign-in that ends mid-page offers "Sign in", as on `/` and
`/settings`. **Nothing that depends on the session is drawn until the session is known**, and the
loading shapes appear only after 250ms (the mock's ruling 7). **A loading state's words are for a
screen reader alone**, visually hidden with `role="status"`, and it holds the first screen's height,
so that nothing drawn moves or is replaced (D260); the footer and main's padding are the shell's
(D262). **The form's heading,
"Make a new watch" or "Change this watch", is drawn from the first and kept in every state**, the
sign-in's words or the failure's note under it; a watch's page, whose heading is the watch's name,
draws a shape in its place until the watch is read (D260).

- **A watch's page, at `/watches/{id}`, opens on its news** (`src/watch-page.ts`). It reads
  `GET /watches/{id}` and `GET /sailings?watch={id}` at once, **and draws the page once** (D259).
  **It MUST NOT read any sailing's history** (`GET /sailings/{id}`): each sailing's `changes` in the
  second answer say what each change was (E0.12-T04-S01, D266, D269), which took away D259's
  second round of reads, a history and its preflight for each changed sailing. A test holds that
  the page sends no request for a history.
- **Checks that have stopped are said first**, "ItineraryWatch has not checked since …" (D247).
  **"What changed in the last 7 days" groups the changes under each day, newest first**, on the
  news's yellow panel, each row told by its word and icon, "New", "Changed" or "No longer listed",
  with the API's words of the change or a new sailing's itinerary, a period added unless it ends in
  one, `!` or `?` (`src/watch-news.ts`). **Each change's kind and words are its sailing's
  `changes`'**, the API's `removed` being "No longer listed", and a row in a line's list is tagged
  with its newest change's kind. A sailing whose `id` is `null` has no link, and its kind and words
  all the same. **With no news, "What changed" says what is known**: "Nothing
  changed on …", always with its date, "No sailings found on …", or, where checks have stopped, "Last
  checked on …", with the day of the last change.
- **A search that could not be read says so, calm and uncolored**, with the day it was last read,
  and the page MUST NOT say "Nothing changed" for it (`src/watch-lines.ts`). A failed check's
  reason is a sentence, never its code, and **each sentence of a failed check is marked
  `.failed-check`**, which the look check's "Nothing changed" rule reads.
- **Each cruise line is one short block**: its name, one sentence on its last check and count, and
  a fold, always folded at first, holding its sailings, those no longer listed, the link to the
  search on the line's site and "Show the search's address" (the mock's tie 4). **The folds a person
  leaves open are kept in the tab's `sessionStorage`, by the watch** (`src/watch-folds.ts`); a value
  that does not parse is ignored, and storage that is refused leaves every fold closed.
- **A row is one link, the whole row** (the mock's agreed 8), to `/sailings/{id}`
  (`src/sailing-history.ts`' `sailingPath`, D140). **A sailing whose `id` is `null` MUST be shown
  with no link** (D143 6), and its row says "Its page is not ready yet." An answer holding an `id`
  that is neither a UUIDv4 nor `null` is refused whole (`src/watch-api.ts`' `listedSailingOf`).
- **"Change or remove this watch" is one outlined button at the page's foot** (the mock's tie 1).
- **The form, at `/watches/new`**, has a name and one search's address for each line
  `src/watch-api.ts` names, Celebrity Cruises and Norwegian Cruise Line, each optional: a watch
  holds at most one search a line (D2). It sends `POST /watches` with the name and the lines filled
  in, each trimmed, and the browser goes to the new watch's page on the 201. **That page says "Your
  new watch is saved." once**, or "Your changes are saved." after a change, from a one-shot flag in
  the tab's `sessionStorage` keyed by the watch, cleared as the page reads it (`src/watch-saved.ts`,
  D263); a flag that is not one of the two, or storage that is refused, shows nothing. "How do I
  find a search's address?" is a fold under the searches' heading (the mock's agreed 11).
- **The same form, at `/watches/{id}/change`**, is filled in from `GET /watches/{id}`, and sends
  `PATCH /watches/{id}` with the name and the whole list of searches, so an emptied field removes
  its line's search. The browser goes back to the watch's page on the 200.
- **What the form can tell before sending is said beside each field and in a summary before the
  form**, each line of it a link that brings its whole field into view and focuses its input, and
  the focus moves to the summary once, never again as the person types
  (`src/watch-fields.ts`, the mock's agreed 9): an empty name, one over 100 characters, one holding
  a control character, an address that is not a whole `https` address, one from another line's
  site, and no search at all, which is tied to the first line's field. Nothing is sent while any is
  wrong.
- **A failure to save or to remove is said above the button that caused it, and stays** (the
  mock's agreed 10): "The watch was not saved" or "The watch was not removed", with the client's
  words. **Each of the API's 400s for a watch's body is a sentence a person can act on**
  (`src/api.ts`' `WORDS`): `invalid_body`, `invalid_title`, `no_searches`,
  `two_searches_for_one_line`, `unsupported_cruise_line` and `invalid_search`; a 409 `no_user` keeps
  its words. The API's own message MUST NOT be shown. A search's URL MUST be `https://` to be read
  from an answer (`searchOf`), since the page puts it in a link.
- **Removal is at the foot of the change page, and removes nothing until it is confirmed**:
  "Remove “…”?", the watch's name in its quotes, with "No, keep it" filled, the default, and "Yes,
  remove it" outlined in the bad color (the mock's agreed 4). It sends `DELETE /watches/{id}`, and
  the browser goes to `/` on the 204.
- **The readers MUST refuse an answer that lacks the checks' facts** (E0.12-T02-S03, D247). `GET
  /watches` and `GET /sailings?watch={id}` each answer `lastCheckDay` (a `YYYY-MM-DD` day, or
  `null` before any check) and `checksStopped` (a boolean); `GET /sailings?watch={id}` also answers
  each search's `lastReadDay` (a day or `null`) and each sailing's `changeDays` (days, each once,
  newest first), `lastChangeDay` (a day or `null`) and, since E0.12-T04-S01 (D269), `changes` (a
  list of `{day, kind, words}`, each `day` a day, `kind` `new`, `changed` or `removed`, `words` a
  list of text; any other key of an entry is ignored, and their days are not checked against
  `changeDays`). **An answer without any of them, or with one of another shape, is the client's
  "unexpected" failure**
  (`src/checks-facts.ts`, `src/api.ts`' `watchesOf` and `src/watch-api.ts`' `watchSailingsOf`).
  **The reader before `changes` read an answer holding it as one without it**, which a test held
  before the reader changed, so a page already open when the API gained the field kept working.
- **Every time a person reads MUST be `src/time.ts`' `instant`**, in the user's stored zone, or
  the browser's labelled with its abbreviation (D120 6), or with its offset from GMT, such as
  `GMT+9`, for a zone `Intl` names no abbreviation for. A date stays `YYYY-MM-DD` (D67), with its
  weekday where the mock gives one, and MUST NOT break inside where its line could hold it.
- **A watch that is not found shows the one "Not found" page**, on the watch's page and its change
  alike. When the watch is read and its sailings are not, the page shows the watch, each line's
  link and address, "Change or remove this watch", and the failure in words.
- **Going to another page is a full page load**: a page calls `Context`'s `navigate`, which is
  `location.assign` in `src/main.ts` and records the path in the tests. Every module but `main.ts`
  MUST NOT touch `location`.
- **No page shows a user's address, or a watch's id but in a link's path.**

## A sailing's history

**`/sailings/{id}` shows one sailing's history** (E0.8-T03-S02, E0.8-T06-S01, D120, D140), from
the API's `GET /sailings/{id}?user={userId}` (`crates/README.md`, `api-lambda`). `{id}` is the
sailing's UUIDv4, which the service makes the first time a search lists the sailing.

- **The router MUST match `{id}` as a UUIDv4 in lowercase with hyphens, checked strictly**
  (`src/uuid.ts`): version 4, and RFC 9562's variant, whose first nibble is `8`, `9`, `a` or `b`.
  An uppercase id, another version or variant, a trailing slash or an extra segment is the one
  "Not found" page, and the page asks the API for no sailing. The page gets its id by resolving
  `context.pathname` with the router again (D137 3).
- **D124's old path, `/sailings/{line}/{ship}/{date}`, is the one "Not found" page**, with no
  redirect (D140 3), and the page asks the API for no sailing; `POST /login` still runs on its page
  load, as on every page (D138 3). Only summaries sent before E0.8-T06-S01 carry that path.
- **The API's 404 is the one "Not found" page too** (D113): the page draws `NotFound.svelte`
  itself, so there is one wording. Every other failure is shown in words (`src/api.ts`' `WORDS`).
- **The call sends `?user=` with the id `POST /login` returned** (D125), never a Clerk id; the id
  is neither logged nor shown. **The reader checks the answer whole** (`src/sailing-history.ts`):
  any part not of the route's shape is "an answer this page does not understand", and so are
  versions whose numbers do not rise, oldest first, an `id` that is not a UUIDv4, and an `id` that
  is not the one the page asked for. A listing's URL MUST be `https://`, since the page puts it in
  a link, as for a watch's search.
- **What it shows** (E0.12-T03-S03, in the mock's design, D209, D210): the ship, when it departs
  and returns, and **whether it is listed now, in words**: "Listed now" with when it was last
  checked, "Listed when it was last checked" when that was before today, or "No longer listed"
  with the day it was last listed, which a part of its own then says first. Then **the latest
  change as "Was" and "Now" pairs**, worked out on the page from the two newest versions' records
  (`src/sailing-changes.ts`), never from the API's own words, with the day it was first read;
  **yellow while it is news and plain after**, "news" being today and the six UTC days before it.
  With one version, a sailing listed now says instead that its itinerary stayed the same. **"Day
  by day" is open**, each day's heading one line, its changed days marked with how they were
  before; each time is the line's local time with no zone (`localTime`, D57, D67).
- **Folded under it**: the itinerary before the change, or "Earlier changes" saying how many,
  newest first, each with what changed and its whole itinerary folded; and "More about this
  sailing": the UTC days it was listed (D76), the line's code for the itinerary when the API gives
  one, and a link to each of the caller's searches that listed it, its address folded.
- **Nothing drawn is replaced by other words**: until the session and the sailing are known the
  page draws only loading shapes, which appear after 250ms, and nothing that depends on the
  session.
- **Signed out, the page asks the visitor to sign in**, comes back to the same path, and asks the
  API for nothing. A 401 is shown in words; a token Clerk does not give offers "Sign in", as on
  every page.

## The admin page

**`/admin` shows an admin the instance's own state, and lets them run it** (E0.9-T03-S01, D147),
over the API's four admin routes (`crates/api-lambda/src/admin.rs`): `GET /admin/searches`,
`GET /admin/lines`, `GET /admin/settings` and `PATCH /admin/settings`.

- **Anyone but an admin MUST get the one "Not found" page** (D147 1, D113), which the page draws
  with `NotFound.svelte` itself, exactly as for a path the router does not know: a signed-out
  visitor, a visit when Clerk could not load, a failed login, a user whose `POST /login` answer's
  `admin` is not the JSON `true`, a sign-in that ends before the page is shown, and an answer of
  404 from any admin route, a change's included. **It MUST NOT offer "Sign in"** to a visitor it has
  not shown itself to, as `/settings` and the watch pages do, since that would tell them the page
  exists. **While the session and the routes are being read, it MUST show nothing** that names or
  hints at an admin page, and it changes no document title.
- **Whether the caller is an admin is `POST /login`'s `admin`**, which `src/api.ts`' `User` keeps
  (E0.9-T01-S03): the page calls no admin route for anyone else, and the signed-in `/` shows its
  link to an admin only, with no second call. The API decides again from the token on every admin
  route; the web app's check only spares a call.
- **What it shows** (E0.12-T03-S04, the mock): one sentence on its state, such as "1 search is
  failing. No cruise line is paused.", and, where checks have stopped, a tag that says so first
  (`GET /watches`' `checksStopped` and `lastCheckDay`, read at once with the three admin routes: no
  added round trip). Then the failing searches, and the other searches, in the API's order (D152),
  each with its line, the reason it failed or its count of sailings, the day and time it was read,
  the last day it was read successfully, the day it started failing, "Paused with its cruise line."
  while its line is paused, a link to the search on the cruise line's site and a fold with its
  address, which breaks anywhere (`.address`); a search with no check says so. Then each line's use
  on the API's UTC day (D152): its searches checked, their requests, the time they took, in a unit
  a person reads (`850 ms`, `12.3 s`, `2 min 5 s`, `1 h 5 min`), and its fixed caps on a read (D57,
  D89), with its pause switch. **A time taken that a check did not record MUST be said to be not
  known, never shown as 0.** Then the reminder setting: every day, every 2 to 30 days, or never
  (D147, 4). **A day and the time of a read are each drawn whole on one line**, and a change says
  what it did beside its button ("Saved. ..."), or why it was not saved.
- **A page that could not be loaded** says so under its "Admin" heading ("This page could not be
  loaded", the API's words, "Try again"), unless the cause is a 404 or an ended sign-in, which are
  the one "Not found" page. **A failed `GET /watches` drops the "Checks have stopped" tag alone**
  (D260): the page is drawn from its three admin reads. **While it loads it draws shapes alone**,
  after 250ms, and says "Loading" to a screen reader alone (D260).
- **Under the searches, "Act as someone else"** (E0.12-T03-S05) lists, from `GET /admin/users`,
  read at once with the others, everyone an admin can act as
  ([Acting as another user](#acting-as-another-user)). Its 404 or an ended sign-in is the one
  "Not found" page, as the other reads'; any other failure keeps the part and its heading, with a
  calm note in place of the field, "The list of people could not be loaded.", and "Try again",
  which reads `GET /admin/users` alone again (D264, `src/act-as-people.ts`); that read's 404 or an
  ended sign-in is the one "Not found" page too.
- **A change of either setting MUST be one `PATCH /admin/settings` of the whole item**, built from
  the settings the page last read or stored, and the page then shows what the answer says was
  stored, its switches and labels included. The last write wins: no version is checked (the epic).
  A 400 is shown in words (`src/api.ts`' `WORDS`), never as the API's message.
- **Whether a line is paused is shown from the page's settings**, so that a stored pause shows on
  its line and its searches at once. A search's failing day and the order stay as the page read
  them until it is loaded again; a search of a paused line is never shown failing (D155).
- **A sign-in that ends after the page was shown offers "Sign in"**, as on every page, and the page
  keeps what it last read.
- **No watch's title, owner, user id or address is shown**, nor a search's id, which is only its
  list item's key. **Every time a person reads is `src/time.ts`' `instant`**, in the stored zone or
  the browser's, labelled (D67, D120 6).

## Acting as another user

**An admin can see ItineraryWatch as another user sees it, and act for them** (E0.12-T03-S05;
D212, D214, D238, D252, D256), from `/admin`. The API's side is `crates/README.md`'s.

- **Choosing whom**: one field with a list, the ARIA Authoring Practices' "Editable Combobox With
  List Autocomplete" (`src/act-as.ts`, `src/ActAs.svelte`). Typing narrows the list to the
  addresses that hold what was typed anywhere in them, in any case, the match heavier and
  underlined. Choosing from the list only fills the field; a person is chosen while the field holds
  their whole address, and a line under it says who. **"Act as this person" alone switches**, and
  opens that person's home; Enter in the field never does. The list always opens downward, and
  scrolls inside itself (`src/act-as-place.ts`).
- **Acting is kept in the tab's `sessionStorage`**, the user's id and address, and nowhere else
  (`src/acting.ts`, D238): it survives every page load in that tab, and a new or closed tab ends
  it. **Stop, signing out, and the API's one 404 to a call that acted as someone end it** (D256); a
  stored value that does not parse is ignored and cleared.
- **When the API's 404 ends acting, the page says so, once** (D264, `src/acting-ended.ts`): a
  one-shot flag in the tab's `sessionStorage` holds the address, and the shell shows it as a calm
  note, "You are no longer acting as `<address>`. ItineraryWatch could not find them as someone
  you can act as.", then clears it. **A 404 to one of a page's own calls shows it at once, in the
  acting bar's place**, at least the bar's last height (`src/acting-dom.ts`' `holdHeight`), so that
  the page does not move as the bar goes, and sticky as the bar is, with the root's `--bar`
  following its height, until the page its next call loads, which does not show it again.
  A page drawn as the flag is set, as when the session's own read of the acted user is the 404,
  shows it at the top of the page once the session is known. A flag that does not parse is
  ignored, and a caller who is no admin never sees it.
- **A page left behind by acting's change in its tab is loaded again, and sends nothing** (D264):
  a page restored from the back-forward cache reloads on `pageshow`, and the API's client holds the
  acting the page was drawn for, so that a call made once the tab's acting has changed, as when
  Back returns to a form filled in for the acted user after Stop, sends nothing and reloads the page
  (`src/acting.ts`' `reloadIfStale` and `reloadIfRestored`). That reload leaves no note.
- **A page whose own call got the API's 404 while acting is loaded again on its next call, and
  sends nothing**: the 404 ends the tab's acting but MUST NOT change the acting the page was drawn
  for, so that a second "Save" on a form drawn for the acted user is never sent as the admin. The
  page loaded again is the admin's own; the note was shown on the page before it. Only the
  session's own read of the acted user, whose 404 draws the page as the admin's own, takes the
  tab's acting as the page's (`adopt`), so that page is not loaded again.
- **Every API call while acting sends `X-Act-As: <their id>`, except `POST /login`, which MUST
  never carry it** (D252, `src/api-send.ts`), and `GET /sailings/{id}`'s `?user=` names them. The
  session is then theirs, never an admin's: `POST /login` and `GET /users/{id}` for them are sent at
  once, so acting adds no round trip, and Admin leaves the header, and `/admin` is the one "Not
  found" page.
- **The bar** (`src/ActingBar.svelte`): on every page while acting, above the header, in the
  acting colors, "You are acting as" and their address, and Stop, which ends acting and goes back to
  `/admin`. It is drawn at once from the tab's storage, so that it never moves the page once drawn.
  **It stays in view however the page is scrolled**; at 200% on a phone its foot, Stop included,
  stays in view, and it takes at most 30% of the screen. **The page's `scroll-padding-top` and the
  skip link follow its height**, the root's `--bar`, set through the CSSOM (`src/acting-dom.ts`),
  which the Content Security Policy allows.

## How it deploys

**`.github/workflows/deploy.yml` deploys it on each push to `main`, in its job `web`, after the AWS
job and only when that job succeeded** (D120 3): it runs `npm ci --ignore-scripts`,
`npm run build` and `npm run check:headers` in `web/`, from the same commit CI checked on the pull
request, then `npm run deploy`, which runs `wrangler deploy --config wrangler.generated.json`
through `scripts/deploy.ts`.

- **The `web` job MUST hold no AWS credential and no OIDC token**: its permissions are
  `contents: read` alone, with its own checkout and Node. The AWS job's credentials step exports
  the deploy role's keys to every later step of that job, and the build runs the code of hundreds of
  npm packages.

- **The Worker, `itinerarywatch-web` unless the instance's values say otherwise, has assets and no
  code** (D40), so it makes no outbound request. **Its name is the instance's `webWorkerName`**
  (E0.10-T01-S03, D169), optional, and `itinerarywatch-web` when absent, which is what
  `wrangler.jsonc` holds: the build writes `wrangler.generated.json` with `name` set from it, in
  the place `wrangler.jsonc`'s `name` stands, so an instance with no `webWorkerName` gets the file
  it got before the key existed, and deploys the Worker it deployed. `wrangler.jsonc` sets:
  - **`assets.directory`**, `./dist`, and **`assets.not_found_handling`**,
    `single-page-application`: every path the build does not hold is answered with `index.html`
    and a 200, and the router draws its page, "Not found" included.
  - **No route, and it MUST hold none**: the one route, the custom domain, is the instance's
    `domain`. The build writes `wrangler.generated.json`, `wrangler.jsonc` with
    `"routes": [{ "pattern": <domain>, "custom_domain": true }]` added after `assets`
    (`src/worker-config.ts`), and `npm run deploy` and `npm run check:worker` each give wrangler
    that file with `--config`, so a pull request's dry run checks the route built from
    `instance.example.json`. **It MUST NOT be written into `dist/`**, which is uploaded whole, and
    **MUST NOT be named `wrangler.json`**, which wrangler would find and use by itself; it sits
    beside `wrangler.jsonc`, so `./dist` resolves the same, and is not committed. Cloudflare makes
    the custom domain's DNS record and its certificate itself.
  - **`workers_dev: false` and `preview_urls: false`**, so that the custom domain is the only
    address that serves the app.
- **It reads two repository secrets, in its last step only** (D92, D120 3):
  `CLOUDFLARE_WORKERS_TOKEN`, given to wrangler as `CLOUDFLARE_API_TOKEN`, and
  `CLOUDFLARE_ACCOUNT_ID`. **When either is not set, the step skips with a `::notice::` naming the
  missing one, and the job succeeds.** Otherwise wrangler's exit status is the step's, so **a failed
  Cloudflare call fails the job**. Neither value is printed or passed on a command line, and GitHub
  masks both. `infra/tests/test_workflows.py` pins the job, its steps and the secrets.
- **The deploy log MUST NOT show the account's name, an address or an id**, since the repository
  is public (D92). Three things hold it:
  - **`WRANGLER_LOG=warn`**, in the deploy step: wrangler then prints only its warnings and errors.
    After a refused call (codes 9106 and 10000) wrangler 4.171.0 runs `whoami`, which prints the account's
    name and id in a table, and the user's address when the token can read it, all at its `log`
    level, which `warn` silences; its error itself is printed at `error`.
  - **`scripts/deploy.ts` redacts every line wrangler prints** (`scripts/redact.ts`): each email
    address, and each 32-character hexadecimal id, the form of Cloudflare's account, user and zone
    ids. Wrangler prints the Cloudflare API's own error text verbatim, which no reading of
    wrangler's code can bound, and an account's default name is "the owner's address's Account".
  - **`WRANGLER_WRITE_LOGS=false`**, so wrangler writes no log file of its own on the runner.
- **What wrangler 4.171.0's code prints at `warn` and above on a failed call**, read for this
  story, path by path:
  - **An authentication failure or a missing permission (codes 9106 and 10000, which wrangler
    treats alike)**: the error, "A request to the Cloudflare API (`<path>`) failed.", with the API's
    messages and codes. The path holds the account id, which GitHub masks and `redact` replaces.
    Then `whoami`, all at `log`: silenced.
  - **A custom domain's failure**: "Trigger configuration ... was only partially updated", with the
    hostname and the API's messages, or wrangler's own "Publishing to Custom Domain ... was skipped"
    after a refused prompt, which CI never shows. No name, address or id but in the API's text.
  - **A wrong account id**: the API's refusal, whose text MAY repeat the id; GitHub masks the
    secret's exact value and `redact` replaces any 32-character id. If its code is 10000, `whoami`
    follows, silenced; its warning that the id matches none of the token's accounts is at `log`.
  - **Wrangler's own warnings in a deploy** (the `workers.dev` and preview settings, routes left
    from before) name the Worker and its routes only.
  - **The API's message text is Cloudflare's**, printed verbatim, and is the one part no code
    review can bound: `redact` is the guard on it.
- **No agent MAY hold, read, print or ask for the token** (D116, D120 3), and no agent MAY run
  `wrangler deploy` or any other wrangler command that calls Cloudflare. `npm run check:worker` is
  a dry run, and calls nothing.
- **Wrangler's telemetry is off** in both workflows (`WRANGLER_SEND_METRICS`).
- **`npm run deploy` MUST NOT be run by an agent**: it calls Cloudflare with the token in its
  environment.

### The token's permissions, from Cloudflare's documentation

**Each instance has one Cloudflare API token for the web app's deploy**, owned by the account,
minted once by the setup command's `cloudflare` stage (D120 3, D168, D220), or made by hand as
`docs/setup-by-hand.md` 4.4 says, with exactly these two permissions:

| Scope | Permission group, as the dashboard names it (the API's name) | Resources | Why |
| --- | --- | --- | --- |
| Account | A new instance's: Workers, Admin (`Workers Admin`) | The instance's account | Creating the Worker, uploading it and its assets, setting its `workers.dev` and preview addresses, attaching its custom domain, and deleting it in the teardown (D190) |
| Zone | Workers Routes, Edit (`Workers Routes Write`) | The instance's zone | Attaching the custom domain, which is a route in the zone |

**Terry's live site's token holds Workers, Editor (`Workers Editor`) in place of Workers, Admin**,
with the same Workers Routes, Edit, since its Worker exists and nothing tears it down (D218): a new
Account API token, on the entire account and the live site's zone, with no expiry, which
deployed the live site twice on 2026-12-17 (E0.11-T02-S02,
[docs/runs/v0.11-loose-ends.md](../docs/runs/v0.11-loose-ends.md)), and a third time that evening,
with a changed web file (D244). **What is proved, and what is not:**

- **The Legacy "Workers Scripts", Edit (`Workers Scripts Write`)**, with Workers Routes, Edit, is
  what every deploy up to the one that ended at 3:56pm EST on 2026-12-17 was made with. The setup
  command no longer makes it, and the live site's old token, which held it, was deleted on
  2026-12-17, after a green deploy with the new one, and a second green deploy followed.
- **Workers Admin was seen to create, deploy and delete a Worker**, in E0.11-T02-S01's walk on
  2026-12-17 ([docs/runs/v0.11-loose-ends.md](../docs/runs/v0.11-loose-ends.md)), with the token
  the setup command made: the first deploy, which creates the Worker, uploads its assets and
  attaches the instance's custom domain, was green, and the web app answered 200 at the domain;
  and the teardown's `dns-and-worker` step deleted the Worker, after which the Workers list showed
  it gone and the zone held no DNS record. **That is one walk, on a new Worker in a new fork**, and
  it shows nothing of Workers Editor.
- **Workers Editor was seen to deploy the live site's existing Worker twice**, on 2026-12-17: two
  `workflow_dispatch` runs of `deploy.yml` on `main`, of the same commit, the second after the old
  token was deleted. Each had both jobs green and its log ending "The web app was deployed.", the
  home page answering 200 and the API 401. **On those runs Cloudflare accepted Editor for the call
  that starts the assets' upload, on which its own pages disagree** (below): its Workers pages say
  that Editor deploys an existing Worker, and its API reference lists only Workers Admin and the
  Legacy `Workers Scripts Write` for that call. **Why the runs reached it**: in wrangler 4.171.0's
  published code (the npm package whose hash is in `package-lock.json`, `wrangler-dist/cli.js`,
  function `syncAssets`), a deploy with assets that is no dry run always makes the
  `assets-upload-session` call, with the manifest, **before it uploads anything**, and learns only
  from its answer whether any file is wanted; a refusal fails the deploy. This is from wrangler's
  code, read for this story, and from the runs; no agent ran wrangler.
- **Workers Editor was then seen to upload a changed web file** (D244). The two runs above had
  most likely sent no file, since the commit had been deployed already with the old token and both
  builds' logs (the 3:56pm and 4:36pm runs) list the same files, sizes and hashed names. **The
  deploy of PR #133's merge (9fd5d53, E0.12-T01-S01), the live token's last test (D224, D243), was
  green at 6:31pm EST on 2026-12-17**, run 50182422492, its web job's log ending "The web app was
  deployed.", and the live site then served the new script that build made,
  `assets/index-CL0pDTXP.js`, with its immutable cache rule. So Workers Editor is enough for the
  live site's deploy, assets' upload included, **D224's fallback is not needed, and the token is
  not changed.**
- **What is still not shown** (D244): that Editor can attach a custom domain that is not attached
  yet, since the live site's was, or create a Worker. **Editor cannot create a Worker**, as
  Cloudflare's page says (below), so a new instance's token takes Workers, Admin, and so would the
  live site's if its Worker were renamed or made again. If such a deploy is refused for a
  permission, the same token is changed to Workers, Admin.

Each permission in the table comes from these pages of Cloudflare's documentation, read on 2026-12-16:

- **The roles**: Admin has "Full control over Workers, including creating, reading, updating,
  deploying, deleting, and renaming Workers when granted at the product scope"; Editor "Cannot
  create or delete Workers"; and the Legacy permissions "are being replaced by the new Workers
  roles", with "no deprecation date right now":
  <https://developers.cloudflare.com/workers/authorization/workers/>.
- **With Wrangler**: "To use granular permissions with Wrangler, authenticate with an account-owned
  API token." Creating a Worker with `wrangler deploy` takes "`Admin` at the Workers product scope",
  and deploying an existing one "`Editor` scoped to that Worker, or `Editor` at the Workers product
  scope": <https://developers.cloudflare.com/workers/authorization/>.
- **The calls `wrangler deploy` makes for a Worker with assets**, and which of the product's groups
  the API reference says each accepts:
  - Uploading the Worker,
    `PUT /accounts/{account_id}/workers/scripts/{script_name}`: `Workers Admin` or `Workers Editor`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/update/>.
    **That is a first deploy's call**: for a Worker that exists, wrangler 4.171.0 makes
    `POST /accounts/{account_id}/workers/scripts/{script_name}/versions` and then
    `POST /accounts/{account_id}/workers/scripts/{script_name}/deployments`, whose listed
    permissions were not looked up here.
  - Starting the assets' upload,
    `POST /accounts/{account_id}/workers/scripts/{script_name}/assets-upload-session`:
    **`Workers Admin` and the Legacy `Workers Scripts Write`, and not `Workers Editor`**, which a deploy
    made with Workers Editor passed all the same on 2026-12-17 (above):
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/assets/subresources/upload/methods/create/>.
    The files themselves are then sent with the session's own token, for which the
    reference lists no permission:
    <https://developers.cloudflare.com/api/resources/workers/subresources/assets/subresources/upload/methods/create/>.
  - Setting the `workers.dev` and preview addresses,
    `POST /accounts/{account_id}/workers/scripts/{script_name}/subdomain`: `Workers Admin` or
    `Workers Editor`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/subdomain/methods/create/>.
  - Attaching a custom domain, `PUT /accounts/{account_id}/workers/domains`: `Workers Admin` or
    `Workers Editor`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/update/>.
  - **Wrangler 4.171.0 does not call that last one.** Its code attaches the custom domain with
    `POST /accounts/{account_id}/workers/scripts/{script_name}/domains/changeset` and
    `PUT /accounts/{account_id}/workers/scripts/{script_name}/domains/records`, which are not in
    Cloudflare's public API reference, so their permissions are not documented. They are under the
    Worker's own path, as the documented calls above are, and the custom domain's zone is covered by
    `Workers Routes Write` below.
  - Each call above for which the reference lists permissions accepts the Legacy
    `Workers Scripts Write` too.
- **`Workers Routes Write` on the zone**: changing routes or custom domains during `wrangler deploy`
  takes "`Editor` for the Worker, plus `Workers Routes Write` for every affected zone":
  <https://developers.cloudflare.com/workers/authorization/>.
- **The two names**: the dashboard calls a zone group's right Edit, and the API Write:
  <https://developers.cloudflare.com/fundamentals/api/reference/permissions/>.
- **GitHub Actions**: Cloudflare's guide names the "Edit Cloudflare Workers" permissions and the
  two secrets' roles, the token and `CLOUDFLARE_ACCOUNT_ID`:
  <https://developers.cloudflare.com/workers/ci-cd/external-cicd/github-actions/>. **That template
  is not used**: it also grants Workers KV Storage, Workers R2 Storage and Workers Tail, Account
  Settings Read, User Details Read and User Memberships Read
  (<https://developers.cloudflare.com/fundamentals/api/reference/template/>), none of which this
  deploy uses. With `CLOUDFLARE_ACCOUNT_ID` set, wrangler 4.171.0's own code takes the
  account from it and looks up no account or user, so neither read permission is needed; this is
  from wrangler's code, read for this story, and not from its documentation.
- **The token MUST NOT be given User Details Read.** With it, the `whoami` that wrangler runs after
  a refused call can read the user's address, and wrangler 4.171.0 prints it ("associated with the
  email ..."); the guards above keep it out of the log, and the token keeps it out of reach.
- **No DNS permission is given.** Cloudflare makes the custom domain's DNS record itself
  (<https://developers.cloudflare.com/workers/configuration/routing/custom-domains/>), so the token
  cannot edit any DNS record directly.

**If the first deploy is refused for a permission**, as D117 warns a new kind of resource MAY be,
its log names the call, and the one permission it needs is added, as the architect brought it to
Terry for his instance. The token
MUST NOT be widened to a template to save the round trip, and MUST NOT be given User Details Read
in any case.

### Making the token and the secrets, once

**The setup command's `cloudflare` stage mints the token and stores the two secrets once**
([docs/setup.md](../docs/setup.md#23-the-seven-stages)), as `itinerarywatch-workers <domain>` with
the two permissions above; by hand, it is
[docs/setup-by-hand.md](../docs/setup-by-hand.md#44-the-workers-token-cloudflare_workers_token-and-cloudflare_account_id)'s
4.4. **The Cloudflare account's name MUST hold no email address**
([docs/setup.md](../docs/setup.md#13-cloudflare-an-account-and-the-domain), step 1):
Cloudflare names a new account after its owner's address by default, and the name could reach the
public log in a message from Cloudflare's API that wrangler prints, beyond what `redact` catches.
Terry made the live site's by hand on 2026-12-05, and its Workers token again on 2026-12-17
(E0.11-T02-S02).

### A record already at the zone's apex

**Before an instance's first deploy, its owner SHOULD check that the custom domain's name holds no
A, AAAA or CNAME record in Cloudflare's DNS**, since the custom domain needs that name. **For
Terry's, the architect checked at 8:51pm EST on 2026-12-05: `itinerarywatch.com` held none.** The
warning stands for any later instance, and for a record added by hand later:

- **Cloudflare's documentation says only that a custom domain cannot be made on a name that holds
  a CNAME record** (<https://developers.cloudflare.com/workers/configuration/routing/custom-domains/>),
  and says nothing of an A or AAAA record, or of what wrangler does in CI.
- **Wrangler 4.171.0's own code, read for this story, overrides it in CI**: when its output is not
  a terminal, as in GitHub Actions, it sends the custom domain with
  `override_existing_dns_record` and `override_existing_origin` set, with no prompt, so a
  conflicting record at the apex, or another Worker's custom domain on it, is replaced. At a
  terminal it asks first, and a "no" skips the custom domain with an error.
- **Whether to delete such a record by hand first, or let the deploy replace it, is Terry's
  call.** No record of another name is touched either way, and MX and TXT records at the apex,
  such as email's, are not of the types a custom domain replaces.

## The instance's values

**The build reads the instance's values from the variable `ITINERARYWATCH_INSTANCE`**, one JSON
object, the same one the AWS deploy reads (D147 6, E0.9-T01-S01); `infra/README.md` ("The
instance's values") lists every key. `deploy.yml`'s `web` job holds the repository variable in its
`env:`, and CI's checks build with `instance.example.json`, at the repository's root:

```bash
ITINERARYWATCH_INSTANCE="$(< ../instance.example.json)" npm run build
```

**The web app reads four of its values**, and every one is public (D3, D106); **the build reads a
fifth, the optional `webWorkerName`, for the Worker's name alone**, and it is not put into the page:

| Key | `instance.example.json`'s | What the app does with it |
| --- | --- | --- |
| `domain` | `example.com` | The Worker's custom domain, its one route, which the build writes into `wrangler.generated.json` |
| `apiDomainName` | `api.example.com` | The API's origin is `https://` and it. The Content Security Policy allows connections to it alone |
| `clerkPublishableKey` | `pk_test_Y2xlcmsuZXhhbXBsZS5jb20k` | The instance's Clerk publishable key, which Clerk is loaded with. The API holds none (E0.8-T04-S01, D139): only this app uses it |
| `clerkFrontendApiOrigin` | `https://clerk.example.com` | The instance's Clerk Frontend API's origin, the stack's `clerkIssuer`. The Content Security Policy allows connections to it |
| `webWorkerName` | Absent: `itinerarywatch-web` | **Optional** (D169). The Worker's name, which the build writes as `name` in `wrangler.generated.json`; it is not in the bundle or in `_headers` |

- **`vite.config.ts` reads the variable with `src/instance.ts`, and writes the app's part into the
  bundle, into `_headers` and into `wrangler.generated.json`**, which `npm run deploy` deploys. **A
  variable that is not set or not a JSON object stops the build, naming `ITINERARYWATCH_INSTANCE`**,
  and a missing or malformed value stops it naming the value: the domains MUST be lowercase names of
  two or more labels, the Frontend API's origin MUST be `https://` and a lowercase host with no path
  or port, the publishable key MUST be `pk_live_` or `pk_test_` and base64 whose decoded host is the
  Frontend API's, a `webWorkerName`, when present, MUST be 1 to 63 lowercase letters, digits and
  hyphens, not starting or ending with a hyphen, and not `null`, and no key the instance's values
  do not list MAY be present, so that a secret put in by mistake stops the build. The AWS deploy
  checks the other values.
- **The tests need no variable**: Vitest runs with no instance, and `src/instance.test.ts` reads
  `instance.example.json` itself.
- **No secret MAY be put in the instance's values**: the app's part is in the page every visitor
  loads.

## For a self-hoster

**A self-hoster sets up their instance from [docs/setup.md](../docs/setup.md)**, with their own
instance's values ("The instance's values"); no file in `web/` holds an instance's values.

- **The custom domain is the instance's `domain`**, and its `webOrigin` MUST be `https://` and
  that domain, since the API's CORS allows it alone; synthesis refuses any other
  (`infra/README.md`).
- **The web origin is also the one `azp` the API accepts** (E0.8-T04-S01, D139): the stack's
  `clerkAuthorizedParties` defaults to `["<webOrigin>"]`, so a session token minted for any other
  origin, the API's own included, is refused with the one 401. **The API serves no page**: v0.7's
  demo page at its `/` was removed, and `GET /` on the instance's API answers the API's one 404, so
  this app is the only page that calls the API with a session token.
- **`src/pages/Privacy.svelte` is Terry's instance's privacy policy**, and names its domain, its
  operator's services and its contact. **A self-hoster MUST replace it with their own instance's
  policy** before anyone but its owner is invited, and, if they publish a Google OAuth app, before
  they submit it; until then, the page their instance serves is Terry's text, which is not true of
  it. A fork MAY serve it while its owner is its only user (D158). The fork writes its own text
  into that file on its `main`, and keeps its version when a merge from upstream conflicts
  ([docs/setup.md](../docs/setup.md#43-the-instances-privacy-page)).
- **A self-hoster's repository holds its own `CLOUDFLARE_WORKERS_TOKEN` and
  `CLOUDFLARE_ACCOUNT_ID`**, with the same two permissions on its own account and zone, or neither:
  the deploy step then skips with a notice, and `dist/` MAY be served some other way, so long as
  `_headers` is applied and every unknown path is answered with `index.html`.
