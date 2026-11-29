# ItineraryWatch backend

RFC 2119 keywords; the capitals are load-bearing.

The backend is one Cloudflare Worker, written in TypeScript (D15). Its routes:

- **`GET /health`** answers 200 with `{"status":"ok"}`. Any method on it other than GET or HEAD
  answers 405 with an `Allow` header.
- **`GET /probe/celebrity` and `GET /probe/norwegian`** each run one plain-fetch probe of that
  line's search (the v0.1 epic, [docs/epics/v0.1.md](../docs/epics/v0.1.md)) and answer 200 with
  its report, whether the read succeeded or failed. The report's shape is
  [`src/probe/report.ts`](src/probe/report.ts); its `outcome` is `read` only when the probe
  positively recognised the search's results, and `failed`, with a `reason`, otherwise (D9).
- **`GET /probe/where`** answers 200 with where the Worker runs and how three outside services see
  its outgoing requests ([`src/probe/where.ts`](src/probe/where.ts)): `incoming` (`request.cf.colo`
  and `country`); `egress` (the `ip`, `colo`, `loc` and `warp` of Cloudflare's
  `https://www.cloudflare.com/cdn-cgi/trace`); `akamai` (the client IP, location, network and echoed
  `X-Forwarded-For` of `https://whatismyip.akamai.com/advanced?debug`); `akamaiWithoutXff` (the same
  with `X-Forwarded-For` deleted from the request's own fresh headers, plus `xffArrived`); and
  `httpbin` (every header name `https://httpbin.org/anything?show_env=1` received, its `origin`,
  the forwarded address chain, and the values of seven address-related headers). Each has its own `...Error` and is null when it could not be read, and one
  failing never hides the others. It calls no cruise line, makes four requests with no retries, builds
  each from scratch (none carries the probe key or any incoming header) and MUST NOT set an address
  header (D33).
- **`GET /probe/celebrity/browser` and `GET /probe/norwegian/browser`** each run one Browser
  Rendering probe of that line's search (below) and answer 200 with a report of the same shape, its
  `method` `browser_rendering` and its `browser` facts filled in. A plain-fetch report's `browser` is
  null.
- **`GET /demo`** answers one HTML page for Terry to open in a browser
  ([`src/demo/`](src/demo/)): both lines side by side, each by plain fetch and by Browser
  Rendering, and `/probe/where`'s findings below them. **Each load runs the five probes above
  exactly once each, at the same time**, through the same deps as their routes, so a load takes
  about as long as the slower browser probe, 35 seconds at most. It MUST NOT retry, refresh itself
  or make any request of its own: each probe keeps its own limits (D23), and loading the page again
  runs every probe again. A probe that throws shows as an error in its own panel and never hides
  the others. Every value from a report is HTML-escaped, and times show as `h:mmam` in the viewer's
  zone, by one small script the page's CSP allows by a per-request nonce. The answer is
  `no-store`, `noindex` and `no-referrer`, and its CSP allows nothing else to load. It needs the
  probe key as an HTTP Basic password (below). Any method other than GET, HEAD included, answers
  405 with `Allow: GET`, since a HEAD would call the cruise lines for a page no one sees.
- **Every other path answers 404.**

## Browser Rendering

The browser probes load each line's search page through Cloudflare's Browser Rendering, with
[`@cloudflare/puppeteer`](https://developers.cloudflare.com/browser-rendering/puppeteer/), and read
the results from the page's own requests ([`src/probe/browser.ts`](src/probe/browser.ts)).

- **The binding is `BROWSER`**, declared in `wrangler.jsonc` as `"browser": { "binding": "BROWSER" }`.
  `@cloudflare/puppeteer` needs Node.js compatibility, which the Worker's compatibility date turns
  on, so no flag is set.
- **A self-hosted instance MUST be on the Workers Paid plan for the browser probes (D15)**, with
  Browser Rendering enabled on its account. Terry's instance is on it. The plain-fetch probes do not
  need it.
- **The probe does not disguise the browser.** It MUST NOT set a `User-Agent` or extra headers,
  MUST NOT run a script before the page's own, and MUST NOT change `navigator.webdriver` or any
  other fingerprint; only the viewport is set. Whether to disguise it is Terry's open decision, so
  each report says in a note that the browser was not disguised, and records the `User-Agent` and
  `navigator.webdriver` the page saw.
- **A run loads the page once**: one navigation, with no reload, retry, click or scroll, and no
  request of the probe's own. It waits up to 30 seconds for the navigation, then for a response the
  reader needs and about 5 seconds more, 35 seconds at most from the start of the navigation, and
  closes the browser. Launching the browser is cut off after 15 seconds and every other step after
  5, so a run ends well inside the proof run's 120-second limit.
- **The tests never launch a browser**: they give the probes constructed page loads through
  `ProbeDeps.loadPage`. `npx wrangler dev` runs the binding against a Chrome it downloads to the
  local machine. On linux/arm64, such as the agentspace host, that Chrome is an x86-64 build and
  does not start (seen on 2026-11-29), so there the browser probes answer `browser_error`.

## The probe key

**The probe routes MUST NOT be open to the public**, so that no one else can use the Worker to call
the cruise lines. A request MUST carry `Authorization: Bearer <key>`, where the key is the Worker's
secret `PROBE_KEY`:

- **No key, or a wrong one:** 401. The key is compared in constant time
  ([`src/probe/key.ts`](src/probe/key.ts)).
- **While `PROBE_KEY` is unset or empty:** every request answers 503 `{"error":"probe_disabled"}`.
- **A method other than GET, with the right key:** 405.

**`/demo` takes the same key as the password of HTTP Basic**, so that a browser prompts for it:
the user name is ignored, whatever it is, and the password is compared in constant time through
the same check as the Bearer key ([`src/demo/auth.ts`](src/demo/auth.ts)). The probe routes MUST
NOT accept Basic; they stay Bearer only.

- **No `Authorization`, a malformed one (another scheme, base64 that does not decode, no colon) or
  a wrong password:** 401 with `WWW-Authenticate: Basic realm="ItineraryWatch demo",
  charset="UTF-8"`, and no probe runs.
- **While `PROBE_KEY` is unset or empty:** 503, with no prompt, and no probe runs.
- **Neither the key nor the `Authorization` header MAY appear in a response, a log line or an
  outgoing request.** No probe copies a header of the incoming request; `/probe/where` reads only
  its `cf`.

**Terry sets `PROBE_KEY` himself, in the Cloudflare dashboard and as the repository's Actions secret
`PROBE_KEY`. No agent MAY set, read or print it**, and it MUST NOT be committed. One workflow,
[`probe-run.yml`](../.github/workflows/probe-run.yml), MAY pass the repository secret to its
requests to the probe routes, never printing it (D26, [docs/runs/README.md](../docs/runs/README.md)). To run a probe locally, put a key of your own in
`backend/.dev.vars` (which git ignores) as `PROBE_KEY=...`; `wrangler types` then sees it, so
`npm run typecheck` fails locally until that file is moved aside.

## Install

From the repository root, with the Node major in [`.nvmrc`](../.nvmrc):

```sh
npm ci
```

Nothing here needs a Cloudflare login or account: installing, running locally and every check work
without one.

## Run locally

```sh
cd backend
npx wrangler dev
```

Then open `http://localhost:8787/health`.

## Checks

Each runs from the repository root, over every workspace:

| Command                | Does                                                                   |
| ---------------------- | ---------------------------------------------------------------------- |
| `npm run typecheck`    | Checks `worker-configuration.d.ts` is current, then `tsc --noEmit`     |
| `npm run lint`         | ESLint with `typescript-eslint`'s strict type-checked rules, 0 warnings |
| `npm run format:check` | Prettier, without writing; `npm run format` writes                     |
| `npm test`             | Vitest, once, with the tests running inside workerd                    |

## Runtime types

`worker-configuration.d.ts` is generated by `wrangler types` from `wrangler.jsonc` and the installed
workerd, and is committed. **A change that edits `wrangler.jsonc` or upgrades `wrangler` MUST run
`npm run types -w backend` and commit the result in the same change**; until it does,
`npm run typecheck` fails.

## Configuration

`wrangler.jsonc` MUST NOT hold an `account_id` or any secret (D3). A deploy takes the account from
the `CLOUDFLARE_ACCOUNT_ID` environment variable and the credentials from `CLOUDFLARE_API_TOKEN`.
Local secrets, when there are any, MUST be kept in `backend/.dev.vars`, which git ignores, and MUST
NOT be committed.

## Deploy

The workflow [`.github/workflows/deploy.yml`](../.github/workflows/deploy.yml) deploys the Worker
to Terry's Cloudflare account, on its `workers.dev` address.

- **A push to `main` deploys**, which is each merge of a pull request. A run first repeats every
  check and a dry-run bundle, so a broken `main` is not deployed.
- **It deploys by hand too**: on GitHub, open Actions, choose Deploy and Run workflow, with `main`
  as the branch. A run on any other branch does nothing.
- **Two deploys never overlap.** One in progress is never cancelled.
- **It uses two repository secrets and no others**: `CLOUDFLARE_API_TOKEN` and
  `CLOUDFLARE_ACCOUNT_ID`. Only the deploy step sees them. The token SHOULD be scoped to the
  `itinerarywatch` Worker, and neither secret MAY be printed, logged or committed.
- **It leaves the Worker's secrets alone.** The deploy MUST NOT run `wrangler secret`, MUST NOT
  pass `--secrets-file` and MUST NOT write any secret. Terry sets secrets such as `PROBE_KEY` in the
  Cloudflare dashboard, and `wrangler deploy` keeps the secrets already on the Worker.
- **`wrangler.jsonc` MUST NOT declare a variable or a binding with the name of one of the Worker's
  secrets**, such as `PROBE_KEY`. A deploy would replace that secret: wrangler warns, and in CI it
  goes ahead without asking.

To run the same command by hand, from `backend/`, with `CLOUDFLARE_API_TOKEN` and
`CLOUDFLARE_ACCOUNT_ID` already set in the environment:

```sh
npx --no-install wrangler deploy
```

The token MUST NOT be typed on the command line, where the shell's history keeps it.

Add `--dry-run --outdir <a folder outside the repository>` to bundle the Worker without credentials
and without deploying.
