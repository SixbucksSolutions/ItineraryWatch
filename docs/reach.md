# Reach: can a Worker read the cruise lines' searches?

RFC 2119 keywords; the capitals are load-bearing.

**Status: E0.1-T04-S01's verdict for D15 and D32** ([decisions](decisions.md)), written on
2026-11-29 from the v0.1 records alone: the [plain-fetch runs](runs/v0.1-plain-fetch.md) (runs 1
to 8, 12:46pm to 2:32pm EST), the [Browser Rendering runs](runs/v0.1-browser-rendering.md) (runs
1, 2 and 5, 12:57pm to 2:11pm EST), the research on [Celebrity](research/celebrity-search.md) and
[Norwegian](research/norwegian-search.md), and the
[look at Norwegian's 301](research/norwegian-301.md). **Observed** means a run or a research
request saw it; **inferred** means it is reasoned from what was seen. It decides Celebrity and
leaves Norwegian's choice to Terry.

## The verdict

| Line | A plain request from a Worker | Browser Rendering | What follows (D15) |
|---|---|---|---|
| Celebrity | **Reads it**: 6 of 6 runs, the same 6 itineraries each time (observed) | **Does not**: the "Under Maintenance" page, 3 of 3 (observed) | **The checker on Workers, with a plain request** (D32). No Browser Rendering |
| Norwegian | **Does not read it**: a 301 to the UK market, 6 of 6 (observed) | **Reads it**, in the US market, 3 of 3 (observed) | **Not decided here.** Terry chooses in v0.4, from the fixes below |

**Celebrity.** The probe's one POST to the `cruiseSearch` GraphQL API read 6 itineraries in all six
plain runs, 3 on Celebrity Eclipse and 3 on Celebrity Ascent, EC12D059 on 2028-01-17 among them,
with the same codes and dates each time (observed). No run was refused or challenged. The browser
got Akamai's 200 "Under Maintenance" page with `navigator.webdriver` `true` in all three (observed),
which does not matter: **D32 asks for a plain request wherever one works, and this one does.**
v0.2 and v0.3 therefore stay on Workers as the roadmap has them.

**Norwegian.** The plain GET of `/api/v2/vacations/search` got a 301 in all six runs, through four
changes to the request (path, cookie, page size, cache). The five reports that record its `Location`
point under `/uk/en/`; run 1's does not record it (observed). The browser's page made the same GET
and got 200 with `x-nclh-country: us` and `USD`, 13 itineraries, in all three runs (observed).

**Why the plain request fails, now understood to the standard D32 asks:**

1. **Cloudflare adds `X-Forwarded-For: 2a06:98c0:3600::103` to a Worker's `fetch`** to a host
   outside Cloudflare (observed, runs 7 and 8): Akamai's echo received it, and httpbin received
   `2a06:98c0:3600::103,104.22.17.65`. The Worker's code never set it.
2. **Akamai places that address in London, GB** (observed: its lookup tool, and its echo of the
   Worker's own requests with network AS 132892), as does its RIPE record (`CLOUDFLARENET-EU`, GB).
   Cloudflare documents it as the "Worker client IP".
3. **Norwegian's Akamai edge redirects to `/uk/en/` on that header** (observed from the AWS host:
   the probe's request with only that header added got the same 301 from `AkamaiGHost`; without it,
   200 `us`, 19 seconds later).
4. **Deleting the header in the Worker does not help** (observed, runs 7 and 8: `xffArrived` true).
   It is added after the Worker's code runs (inferred).

**The one inference left:** no run has shown Norwegian's edge itself receiving the header from the
Worker; that it does is inferred from the echo hosts. The Worker ran in US data centres (MSP, SEA,
SJC), so where it runs is not the cause. The browser sends no `X-Forwarded-For`, so Akamai places it
by its connecting address, which it put in the US (inferred). **So D32's reason for Browser
Rendering on Norwegian can now be recorded; whether to use it is the choice below.**

## Norwegian's fixes, ranked

From [norwegian-301.md](research/norwegian-301.md), updated by runs 7 and 8 and its second opinion.
"Works" means a read with `x-nclh-country: us`. **This document chooses none of them: the choice is
Terry's, in v0.4 (Norwegian).**

| Rank | Fix | Likely to work | Cost and complexity | D15 outcome, and D32, D33, D3 |
|---|---|---|---|---|
| 1 | **A small relay outside Cloudflare**: an AWS Lambda function URL in a US region makes the plain GET for the Worker | Very high: the same request from AWS us-east-2 got 200 `us` every time | Inside Lambda's free tier; a second platform, a shared secret, and an AWS account for every self-hosted instance (D3) | **D15's AWS outcome**, in a narrow form: D15 moves the whole checker and has it hand sailing records to the Workers API, so Terry rules whether a relay for one request counts. Plain (D32); inside D33. No scheduled-run risk |
| 2 | **A raw TCP socket** from the Worker (`cloudflare:sockets`, TLS, a hand-written HTTP/1.1 GET) | Medium to high: a byte stream gets no added header (inferred). Unknown: how Akamai places the sockets' prefix and scores a different TLS client | No money; about 150 lines and tests | **Stays plain on Workers.** Inside D32. D33 needs the architect's reading, since `CF-Worker` is no longer sent. Carries the scheduled-run risk |
| 3 | **Browser Rendering loads the JSON URL** (or the page, as the probe does) | High: the page's own call read 200 `us` 3 of 3; a direct navigation is untested | Workers Paid includes 10 browser hours a month, then $0.09 an hour; the binding exists. The page gives no dates, so sailings need more loads | **Workers with Browser Rendering.** D32's last resort, its reason now recordable; D15 and D3: setup MUST name Workers Paid. Carries the scheduled-run risk |
| 4 | **A market choice Norwegian's own site honours**, such as what its country selector sets | Unknown, perhaps one in three; untested. `/us/en/` (run 3) and `ak_country=USA` (run 4) already failed | No money; a few research requests to find, which the architect would have to allow | **Stays plain on Workers.** The cleanest fit for D33 |
| 5 | **Deleting `X-Forwarded-For`** | **Tried and failed** (runs 7 and 8) | None | Out |
| 6 | **A Cloudflare support ticket** ([draft](research/norwegian-301.md#draft-support-ticket-for-cloudflare)) | Certain of an answer; low odds of a switch that drops the header | Free; days | Beside any fix, not one |
| 7 | **The Worker states its own address** in the header | Medium at best: Akamai saw a different IPv4 per request in run 8 (`104.22.17.17`, `104.22.17.16`) | One more outside request per run | Needs Terry's ruling (D33, below) |
| 8 | **Following the redirect to `/uk/en/`** | Works today, as the UK market (`gb`, `GBP`) | None | **Outside D33 and D9**: another market's results are a failed read |
| 9 | **Another Norwegian hostname or path** | Low: run 3's `/uk/en/us/en/` looks like one rule over the host | None | Stays plain; untested |
| 10 | **Cloudflare placement features** (Smart Placement, hints, Regional Services, dedicated egress) | Very low: none changes the header | An account team, for dedicated egress | Beside the point |

**A note on D33 for rank 7.** The records read D33 as barring any address header the Worker sets
(norwegian-301.md, `backend/src/probe/where.ts`). D33's text bars pretending to be a browser beyond
D24's `User-Agent`, replaying cookies and hiding automation, and does not name address headers.
That reading is the architect's, and Terry MAY overrule it.

## What the real checker MUST carry forward

These bind the v0.2 and v0.4 adapters, whichever fix Norwegian gets.

- **Results from another market than the search's MUST be a failed read** (D9, D33), never a note
  as in the probes. **A Norwegian read MUST check `x-nclh-country` (`us`) and each itinerary's
  `currencyCode` (`USD`) on every read.**
- **Celebrity's request states no market.** The probe POSTs only the search URL's `search=` filter
  string, with `Brand: C`, a desktop Chrome 142 `User-Agent`, `Accept` and `Content-Type`
  `application/json`, `Cache-Control: no-cache`, `cache: "no-store"`, no redirect followed, and a
  page of 24 (`backend/src/probe/celebrity.ts`). It sends neither the URL's `sort` nor its
  `country=USA&currency=USD`. **Observed:** the recorded response holds no country, currency or
  price field (`backend/test/fixtures/celebrity/recorded-graph-response.json`), so a read cannot
  confirm its market; it rests on the endpoint's default. **The Celebrity adapter SHOULD find a
  field or parameter of Celebrity's that names the market** and fail on a mismatch; until it does,
  the market MUST be treated as unconfirmed, not as US.
- **A 200 MUST NOT be a read** (D9): Celebrity's maintenance page is a 200.
- **A read MUST hold every result.** Norwegian's 13 itineraries do not fit `limit=12`: the browser
  probe counted 13 and listed 12. The checker MUST page through, or ask for enough, and fail
  otherwise.
- **A scheduled run MAY execute outside the US.** Cron Triggers "run on underutilized machines",
  and placement "only affects the execution of fetch event handlers" (documented, cited in
  norwegian-301.md). Every v0.1 run came from a fetch handler called by a US runner. **A fix that
  works from a fetch handler MUST be proven from a scheduled one before it is relied on**, above all
  ranks 2 and 3, whose Akamai placement follows the connecting address.
- **The Norwegian probe's `Cookie: ak_country=USA`, `limit=12`, `cache: "no-store"` and
  `Cache-Control: no-cache` did not help** (runs 4 and 5). Celebrity's request carries the same two
  cache settings, untested there. **The checker SHOULD NOT inherit any of them as if they
  mattered.**
- **If the checker needs Browser Rendering, a self-hosted instance needs the Workers Paid plan, and
  the setup documentation MUST say so** (D15, D3, v0.9).

## The demo

**The page is `GET /demo` on the deployed Worker:**
<https://itinerarywatch.sixbuckssolutions.workers.dev/demo>. It asks for HTTP Basic auth: the
password is the Worker's `PROBE_KEY`, and any username will do.

- **It shows both lines side by side**, each by plain fetch and by Browser Rendering, with what each
  read or exactly why it could not, **and where the Worker's requests come from** (`/probe/where`).
- **Each page load runs each probe once**, with no refresh and no retries (D23), so every load calls
  both cruise lines. **Terry SHOULD NOT reload it in a loop.**
- **A load takes up to about 35 to 40 seconds**, mostly the two browser loads.
- **What it should show**, if the lines behave as in the runs: Celebrity read by plain fetch and a
  maintenance page in the browser; Norwegian a 301 to `/uk/en/` by plain fetch and read in the
  browser; and Akamai placing the Worker's requests in London.

## What v0.1 leaves open

- **Norwegian's fix**: Terry's choice, in v0.4.
- **The Cloudflare ticket** in norwegian-301.md is drafted, not filed. Its run count is stale: it
  says five runs, and there were six.
- **Celebrity in the browser** gets a maintenance page; that is moot while the plain request works.
- **Whether reads last**: every run was on one afternoon, 12:46pm to 2:32pm EST, from fetch handlers.
- **Celebrity's empty result** from the API, and its market field, are not observed (v0.2).
- **D9's open question**: how often the owner is emailed while a search keeps failing (v0.8).
- **Disguising a browser** stays Terry's open decision, which matters only if rank 3 is chosen.

**Where the records disagree.** The [plain-fetch record](runs/v0.1-plain-fetch.md) still calls
Norwegian's use of the forwarded address "not proven", where norwegian-301.md's second opinion says
"its second case holds"; this document takes the middle reading above. The plain record calls
`2a06:98c0:3600::103` the Worker's "IPv6 egress address", while Akamai's echo saw IPv4 `104.22.x.x`
connecting; norwegian-301.md's "Worker client IP" placeholder is the better name. The
[browser record](runs/v0.1-browser-rendering.md) compares against "five plain runs", written before
run 6. And the probes' `server: cloudflare` on Norwegian's 301 is Cloudflare's stamp (inferred): the
same 301 seen directly says `AkamaiGHost`.
