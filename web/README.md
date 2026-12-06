# ItineraryWatch web app

RFC 2119 keywords; the capitals are load-bearing.

This is ItineraryWatch's web app (D13, D40): Svelte 5 on Vite, in TypeScript, built as static
files and served by Cloudflare Workers static assets at `https://itinerarywatch.com`. It talks to
the API at `https://api.itinerarywatch.com` only (D13). E0.8-T01-S01 made it, with one page: the
signed-out home page at `/`, which says what ItineraryWatch is. Sign-in is E0.8-T02-S01's.

## Its pages

| Path | Page | Component | Made by |
| --- | --- | --- | --- |
| `/` | `home` | `src/pages/Home.svelte`: what ItineraryWatch is, and a link to `/privacy` | E0.8-T01-S01; the link to `/privacy`, E0.8-T02-S02 |
| `/privacy` | `privacy` | `src/pages/Privacy.svelte`: the instance's privacy policy, signed in or out, and the privacy policy of its Google OAuth app (D120 10) | E0.8-T02-S02 |
| Any other path | `notFound` | `src/pages/NotFound.svelte`: the one "Not found" page | E0.8-T01-S01 |

- **The privacy policy is Terry's instance's, and MUST be true of it**: each statement in it is
  checked against this repository, and its text MUST NOT change without Terry's approval (D120 10,
  D132). Its contact is `privacy@itinerarywatch.com`, which Terry approved with the text (D134).

## What is here

| Path | Holds |
| --- | --- |
| `package.json`, `package-lock.json` | The web app's own dependencies, each pinned to an exact version (D77), and its npm scripts. The root `package.json` holds the Markdown checks only |
| `instance.json` | The instance's frontend configuration, all public ("For a self-hoster") |
| `index.html` | The one HTML page, which Vite builds with the hashed script and stylesheet |
| `src/main.ts` | The entry: it asks the router for the address's page and mounts it |
| `src/router.ts` | The router: a path to the name of its page |
| `src/pages.ts` | Each page's name to its Svelte component |
| `src/instance.ts` | Reads `instance.json` and checks it |
| `src/headers.ts` | Cloudflare's `_headers` file: the cache rules and the security headers |
| `src/App.svelte`, `src/pages/*.svelte` | The components: markup and wiring only |
| `src/app.css` | The one stylesheet |
| `src/*.test.ts` | Vitest's unit tests of the `.ts` modules |
| `scripts/check-headers.ts` | The build's check that `dist/_headers` gives every hashed file its immutable rule |
| `scripts/deploy.ts`, `scripts/redact.ts` | `npm run deploy`: `wrangler deploy`, each line it prints redacted, its exit status kept |
| `scripts/*.test.ts`, `scripts/tsconfig.json` | The scripts' tests, and their type check, with Node's types |
| `vite.config.ts` | Vite's and Vitest's configuration, and the plugin that writes `_headers` |
| `wrangler.jsonc` | The Worker's configuration |
| `tsconfig.json`, `.oxlintrc.json`, `biome.jsonc`, `.prettierrc.json`, `.prettierignore` | The checks' configuration |

## The rules for its code

- **No `.js`, `.mjs` or `.cjs` file MAY be written in `web/`** (v0.8's rules): its configuration
  files are TypeScript, or JSON and JSONC where the tool reads them. No `svelte.config.*` file is
  kept, since the Svelte plugin's defaults serve.
- **A `.svelte` component MUST hold only markup and the wiring of its state to `.ts` modules**
  (D120 11): anything with a branch, a format or a call to the API MUST live in a `.ts` module,
  which is type-checked and unit-tested. TypeScript 7 has no `svelte-check`, so a component's
  script is not type-checked.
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
| `npm run typecheck` | TypeScript 7's native compiler, `tsc` in the `typescript` package, with `--noEmit`: `tsconfig.json` for the `.ts` modules, their tests and `vite.config.ts`, then `scripts/tsconfig.json` for the scripts |
| `npm run lint:oxlint` | `oxlint` with its correctness, suspicious, perf and pedantic categories and its type-aware rules, from `oxlint-tsgolint` (D29, D30) |
| `npm run lint:biome` | Biome's linter with its recommended rules; its formatter is off (D30) |
| `npm run lint` | Both linters |
| `npm run format:check` | Prettier, with its Svelte plugin, on every file but Markdown, the lockfile and the build |
| `npm run test` | Vitest's unit tests, once |
| `npm run build` | Vite's build, into `dist/` |
| `npm run check:headers` | `node scripts/check-headers.ts`, run by Node's own type stripping: fails unless `dist/_headers` gives every file in `dist/assets/` its immutable rule |
| `npm run check:worker` | `wrangler deploy --dry-run`: reads `wrangler.jsonc` and `dist/`, and stops before any call to Cloudflare's account |
| `npm run check` | All of the above, in that order |

- **`npm ci --ignore-scripts` is enough**: the two lifecycle scripts in the tree, esbuild's and
  workerd's, only check the platform binaries npm installs from their optional dependencies.
- **Each rule turned off or changed is listed in its linter's configuration with a one-line
  reason** (D30), and a rule MAY be silenced in one place only with an inline comment that names
  it and gives the reason.
- **Markdown in `web/` is the root's**: this README passes `npm run lint:md` at the repository's
  root, and Prettier leaves it alone.

## How it builds

**`npm run build` writes `dist/`**, which the Worker serves whole:

- **`dist/index.html`**, the one page, which loads the hashed script and stylesheet.
- **`dist/assets/`**, the hashed scripts and styles: Vite names each by its content's hash, so a
  changed file is a new name. No asset is inlined, and no source map is published.
- **`dist/_headers`**, Cloudflare's headers file, written by `vite.config.ts` from `instance.json`
  and the build's own file names (`src/headers.ts`, D120 8):
  - **Every response is `Cache-Control: no-cache`**, so a browser revalidates `index.html`, which
    the Worker also serves for every path it does not hold, on every load.
  - **Each hashed file the build wrote is `public, max-age=31536000, immutable`**, in a rule of its
    own. **A wildcard such as `/assets/*` MUST NOT be used**: the Worker answers a path it does not
    hold, such as an old build's script, with `index.html`, which would then be cached for a year
    under a name a later build MAY serve again.
  - **The Content Security Policy** allows the app's own scripts, styles, images and fonts only,
    and connections to the API's origin from `instance.json` alone, with `default-src 'none'`, no
    inline script or style, `base-uri`, `form-action` and `frame-ancestors` all `'none'`. **Clerk's
    Frontend API is added by E0.8-T02-S01**, with sign-in, and not before.
  - **The hardening headers**: `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`,
    `Referrer-Policy: no-referrer`, `Cross-Origin-Opener-Policy` and
    `Cross-Origin-Resource-Policy` `same-origin`, a `Permissions-Policy` that refuses the camera,
    the microphone, the location, payment and USB, and `Strict-Transport-Security` for a year,
    without `includeSubDomains`, so that no other name in the zone is bound by it.

## How it deploys

**`.github/workflows/deploy.yml` deploys it on each push to `main`, in its job `web`, after the AWS
job and only when that job succeeded** (D120 3): it runs `npm ci --ignore-scripts`,
`npm run build` and `npm run check:headers` in `web/`, from the same commit CI checked on the pull
request, then `npm run deploy`, which runs `wrangler deploy` through `scripts/deploy.ts`.

- **The `web` job MUST hold no AWS credential and no OIDC token**: its permissions are
  `contents: read` alone, with its own checkout and Node. The AWS job's credentials step exports
  the deploy role's keys to every later step of that job, and the build runs the code of hundreds of
  npm packages.

- **The Worker, `itinerarywatch-web`, has assets and no code** (D40), so it makes no outbound
  request. `wrangler.jsonc` sets:
  - **`assets.directory`**, `./dist`, and **`assets.not_found_handling`**,
    `single-page-application`: every path the build does not hold is answered with `index.html`
    and a 200, and the router draws its page, "Not found" included.
  - **One route, the custom domain `itinerarywatch.com`** (`custom_domain: true`). Cloudflare makes
    its DNS record and its certificate itself.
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

**Terry makes one Cloudflare API token, once** (D120 3), with exactly these two permissions:

| Scope | Permission group, as the dashboard names it (the API's name) | Resources | Why |
| --- | --- | --- | --- |
| Account | Workers Scripts, Edit (`Workers Scripts Write`) | Include: Terry's account | Uploading the Worker and its assets, setting its `workers.dev` and preview addresses, and attaching its custom domain |
| Zone | Workers Routes, Edit (`Workers Routes Write`) | Include: Specific zone: `itinerarywatch.com` | Attaching the custom domain, which is a route in the zone |

**The dashboard labels the account's "Workers Scripts" group "Legacy"** (seen by Terry on
2026-12-05, when he made the token as listed above), beside a newer "Workers" group with Editor and
Admin levels. **The newer group is untested with wrangler 4.171.0**, so a token for this instance
SHOULD keep "Workers Scripts", Edit, until a deploy has been shown to pass with the newer group.

Each comes from these pages of Cloudflare's documentation, read on 2026-12-05:

- **`Workers Scripts Write`** is the permission each call `wrangler deploy` makes for a Worker with
  assets accepts:
  - Uploading the Worker,
    `PUT /accounts/{account_id}/workers/scripts/{script_name}`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/methods/update/>.
  - Starting the assets' upload,
    `POST /accounts/{account_id}/workers/scripts/{script_name}/assets-upload-session`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/assets/subresources/upload/methods/create/>.
    The files themselves are then sent with the session's own token, which lists no permission:
    <https://developers.cloudflare.com/api/resources/workers/subresources/assets/subresources/upload/methods/create/>.
  - Setting the `workers.dev` and preview addresses,
    `POST /accounts/{account_id}/workers/scripts/{script_name}/subdomain`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/subdomain/methods/create/>.
  - Attaching a custom domain, `PUT /accounts/{account_id}/workers/domains`:
    <https://developers.cloudflare.com/api/resources/workers/subresources/domains/methods/update/>.
  - **Wrangler 4.171.0 does not call that last one.** Its code attaches the custom domain with
    `POST /accounts/{account_id}/workers/scripts/{script_name}/domains/changeset` and
    `PUT /accounts/{account_id}/workers/scripts/{script_name}/domains/records`, which are not in
    Cloudflare's public API reference, so their permissions are not documented. They are under the
    Worker's own path, as the documented calls that take `Workers Scripts Write` are, and the
    custom domain's zone is covered by `Workers Routes Write` below.
- **`Workers Routes Write` on the zone**: "Changing Routes or Custom Domains (`wrangler deploy`)"
  takes "`Workers Routes Write` for every affected zone", in "Use granular permissions with
  Wrangler": <https://developers.cloudflare.com/workers/authorization/>.
- **The two names**: the dashboard calls them Edit, and the API Write:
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
its log names the call, and the architect brings the one permission it needs to Terry. The token
MUST NOT be widened to a template to save the round trip, and MUST NOT be given User Details Read
in any case.

### Making the token and the secrets, by Terry, once

1. **Terry SHOULD first check that the Cloudflare account's name holds no email address**, since
   Cloudflare names a new account after its owner's address by default. If it does, he renames it
   first: the name could reach the public log in a message from Cloudflare's API that wrangler
   prints, beyond what `redact` catches.
2. In Cloudflare's dashboard: My Profile, then API Tokens, then Create Token, then a custom token
   (<https://developers.cloudflare.com/fundamentals/api/get-started/create-token/>). Add the two
   permissions in the table above. Under Account Resources, Include Terry's account; under Zone
   Resources, Include, Specific zone, **`itinerarywatch.com` only**. Nothing else is added.
   Continue to summary, then Create Token.
3. **Store it only as the repository secret `CLOUDFLARE_WORKERS_TOKEN`**, and nowhere else: not in
   a file, a card, a message or a password manager an agent can read. `gh` prompts for the value,
   so that it is in no command line or shell history:

   ```bash
   gh secret set CLOUDFLARE_WORKERS_TOKEN --repo SixbucksSolutions/ItineraryWatch
   ```

4. **Store the account's id as the repository secret `CLOUDFLARE_ACCOUNT_ID`** (D92): in the
   dashboard, Workers & Pages, then Account Details, then the copy button beside Account ID
   (<https://developers.cloudflare.com/fundamentals/account/find-account-and-zone-ids/>).

   ```bash
   gh secret set CLOUDFLARE_ACCOUNT_ID --repo SixbucksSolutions/ItineraryWatch
   ```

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

## For a self-hoster

**`instance.json` is the instance's frontend configuration**, as `infra/cdk.json`'s context is the
stack's (D3). Every value in it is public:

| Key | Terry's | Change it to |
| --- | --- | --- |
| `apiOrigin` | `https://api.itinerarywatch.com` | The API's origin, `https://` and the stack's `apiDomainName`. The Content Security Policy allows connections to it alone |
| `clerkPublishableKey` | `pk_live_Y2xlcmsuaXRpbmVyYXJ5d2F0Y2guY29tJA` | The instance's Clerk publishable key, the stack's `clerkPublishableKey` |
| `clerkFrontendApiOrigin` | `https://clerk.itinerarywatch.com` | The instance's Clerk Frontend API's origin, the stack's `clerkIssuer` |

- **`src/instance.ts` checks it in the build and the tests**: each origin MUST be `https://` and a
  lowercase host with no path or port, the publishable key MUST be `pk_live_` or `pk_test_` and
  base64 whose decoded host is the Frontend API's, and no other key MAY be present, so that a
  secret put in by mistake stops the build.
- **The custom domain is in `wrangler.jsonc`**: a self-hoster puts their own in its one route, and
  the stack's `webOrigin` MUST be that domain's origin, since the API's CORS allows it alone
  (`infra/README.md`).
- **`src/pages/Privacy.svelte` is Terry's instance's privacy policy**, and names its domain, its
  operator's services and its contact. **A self-hoster MUST replace it with their own instance's
  policy** before their instance serves anyone, and, if they publish a Google OAuth app, before
  they submit it.
- **A self-hoster's repository holds its own `CLOUDFLARE_WORKERS_TOKEN` and
  `CLOUDFLARE_ACCOUNT_ID`**, with the same two permissions on its own account and zone, or neither:
  the deploy step then skips with a notice, and `dist/` MAY be served some other way, so long as
  `_headers` is applied and every unknown path is answered with `index.html`.
