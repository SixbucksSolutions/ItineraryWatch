# How Norwegian serves its results

RFC 2119 keywords; the capitals are load-bearing.

**Status:** E0.1-T01-S03's deliverable ([docs/epics/v0.1.md](../epics/v0.1.md)), observed on
2026-11-29 between 9:48am and 9:55am EST (14:48Z to 14:55Z) from an agentspace host on AWS us-east-2,
with curl 8.18.0 and Playwright 1.65 driving Chrome Headless Shell 159. "Observed" means seen in that
run; **inference** and **not tested** are labelled. It makes no design call: its SHOULDs are
recommendations for E0.1-T02-S03, and the question it raises for the architect is stated as one.

## Answers

- **The Norwegian search for the same trip** as the Celebrity example in
  [README.md](../../README.md) (observed, mapping below):
  `https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc`
- **Where the results come from (observed).** Not the page's HTML, which is a shell: its script
  `ncl-vacations-app` calls a JSON API, `GET /api/v2/vacations/search?...`, and draws the cards. Its
  `itineraries[]` holds itineraries, not sailings, with no departure dates; dates come from a second
  call per itinerary, `GET /api/vacations/sailings/{itinerary code}?dates=Jan-2028`.
- **What an empty result looks like (D9, observed).** The API answers 200 with `total: 0` and
  `itineraries: []`, and the page says "Your Search returned 0 matches". The page then shows 12
  unfiltered "Featured Itineraries", which are not results.
- **Whether the host is refused (observed).** No. Two plain requests for the page (a Chrome
  User-Agent and curl's default) and two direct API requests from the AWS host all got 200, with no
  redirect and no challenge, although Akamai Bot Manager is present.
- **Does it need a browser?** Not from this host: the search API answered a bare GET with the full
  JSON; only seeing results on the page needs one. This host's results are not proof of a Worker's,
  because a Worker egresses from Cloudflare, not AWS.

## The search URL and how it maps

**How it was found (observed).** The unfiltered `/vacations` page's search response (load 1) lists
every filter's `code` and its options' codes, and the app's code joins a filter's values with commas.
The URL was entered as `...&durations=9-14,15&...` (load 2, 9:50am EST) and the page rewrote it to the
form above, with the duration codes in the site's own order. The response marked exactly the intended
options `isSelected: true`, and the filter bar showed "Destination 1", "Duration 2", "Dates Jan 2028"
and "Sort By Duration Longest to Shortest". Plain requests 4 and 5 used the rewritten form.

| Celebrity part | Norwegian parameter | Notes |
| --- | --- | --- |
| `nights:9~11,gte12` | `durations=15,9-14` | Four fixed buckets, labelled in days: `1-4`, `5-8`, `9-14` and `15` ("15+ Days"). `9-14` plus `15` is "9 or more". |
| `startDate:2028-01-01~2028-01-31` | `dates=Jan-2028` | The date filter is by calendar month (`Mon-YYYY`), offered from Nov-2026 to Oct-2028. Terry's range is exactly one month; the unfiltered search counted 2,635 for `Jan-2028`. |
| `visiting:CARI` | `destinations=CARIBBEAN` | One "Caribbean" destination, not split into Eastern, Western and Southern. Bahamas, Bermuda and Panama Canal are separate destinations and were not added. |
| `sort=by:NIGHTS\|order:DESC` | `sort=duration_desc` | "Duration Longest to Shortest". |
| `country=USA&currency=USD` | None | The URL has no market or currency parameter (below). |

- **Market and currency (inference).** Observed: every captured response carried
  `x-nclh-country: us`, Akamai set `ak_country` and `Ncl_region` cookies, and prices were
  `currencyCode: "USD"`. Inferred: Norwegian picks the market from the requester's location or a
  cookie. No market parameter was tried.
- **Days against nights (checked on one sailing only).** Norwegian Gem's "9-Day Caribbean Round-Trip
  Miami" departs 2028-01-12 and returns 2028-01-21, which is 9 nights, and its
  `itineraryDetails.duration` is `{itinerary: 9, cruising: 9}`. **Inference:** "N-Day" equals nights,
  so `15,9-14` matches Celebrity's "9 nights or more". The other twelve and the buckets' edges were
  not checked.

## Requests made

All on 2026-11-29; local is the host's time zone.

| # | UTC | Local | Kind | User-Agent | What | Result |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 14:48:52Z | 9:48am EST | Plain | A Chrome User-Agent | `/robots.txt` | 200, 2,632 bytes |
| 2 | 14:49:18Z | 9:49am EST | Headless load 1 | Not recorded | `/vacations`, no filters | Page 200, then the browser crashed after about 1 s |
| 3 | 14:50:54Z | 9:50am EST | Headless load 2 | Chrome 142 on Linux | The search URL | Page 200, results shown |
| 4 | 14:53:14Z | 9:53am EST | Plain page | Chrome 142 on Windows | The search URL | 200, no redirect |
| 5 | 14:53:26Z | 9:53am EST | Plain page | `curl/8.18.0` | The search URL | 200, no redirect |
| 6 | 14:53:38Z | 9:53am EST | Plain API | Chrome 142 on Windows | Search API, `limit=24` | 200, JSON, 13 itineraries |
| 7 | 14:53:53Z | 9:53am EST | Plain API | Chrome 142 on Windows | Sailings API, one itinerary | 200, JSON, 1 sailing |
| 8 | 14:54:15Z | 9:54am EST | Headless load 3 | Chrome 142 on Linux | An empty-result search | Page 200, "Your Search returned 0 matches" |

**It stayed gentle:** no retries, no loops, no itinerary page opened and nothing clicked. Each
headless load also made the page's own sub-requests to `www.ncl.com` (about 8 before load 1 crashed,
16
in load 2, 17 in load 3), plus static scripts and images, as any visitor's browser does.

**robots.txt (observed, request 1).** One group, `User-agent: *`. It disallows, among others,
`/search`, `/search/`, `/search-results`, `/booking`, `/vacation-builder/`, `/account-access/`,
`/content/`, `/scripts/`, `/myncl/`, `/admin/` and `/etc.clientlibs/`, and the patterns `*insider*`
and `/print?*`. **`/vacations` and `/api/` are not among them**, and `/api/v2/vacations/search` does
not start with the disallowed prefix `/search`. It names one sitemap and no crawl delay.

## Plain requests for the page (4 and 5)

- **Sent:** request 4 a Windows Chrome 142 `User-Agent`, an HTML `Accept` and
  `Accept-Language: en-US,en;q=0.9`; request 5 curl's defaults (`curl/8.18.0`, `Accept: */*`). Both
  got 200 with no redirect: 18,946 bytes brotli (115,743 decoded, `cdn-cache` MISS) and 17,561
  (111,493 decoded, HIT).
- **The HTML has no results (observed).** No ship name, no itinerary code and no `itineraries` JSON;
  it is an AEM page shell. The two responses differ only in an injected Akamai service-worker script.
- **Akamai Bot Manager is present and did not block (observed).** Akamai headers (`akamai-grn`,
  `server-timing: ak_p` and `cdn-cache`, `x-akamai-transformed`); Akamai cookies including
  `ak_country`, `Ncl_region` and Bot Manager's `_abck` and `bm_sz`; and a 628,412-byte script on an
  obfuscated first-party path, to which the browser POSTs sensor data twice (201). No request was
  blocked, redirected or challenged.
- **Other markers.** Akamai mPulse with a public API key inline, and a public Datadog client token in
  the response headers; their values are not recorded here. No Cloudflare, PerimeterX, Imperva or
  DataDome markers. `server: istio-envoy`, `access-control-allow-origin: *`.

## The headless browser and the search API (load 2)

9:50am EST (14:50:54Z to 14:51:46Z); viewport 1366x900, locale en-US, time zone America/New_York.
The context set a desktop Chrome 142 User-Agent, but `sec-ch-ua` still said
`"HeadlessChrome";v="159"`, so the site could have told the browser was headless.
**The page showed results (observed):** 12 cards, each with ship, title, home port, a "From $..."
price, "View Dates" and "See Itinerary", then "Load More Results" and "1 - 12 of 13 Cruise Results".
The cards sit in web components (shadow DOM), so `page.content()` and `document.body.innerText` do
not contain them; Playwright's `getByText` does reach them. `networkidle` never arrived, because
analytics beacons kept firing, so the script waited 45 s plus 5 s and then captured.

The results came from:
`GET https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14,15&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0`

- **An XHR with no credentials (observed).** The logged request headers were `accept:
  application/json, text/plain, */*`, `referer`, `user-agent`, `accept-language` and `sec-ch-ua*`:
  no API key, no CSRF token, no custom `x-` header (Playwright's log does not show cookies). It got
  200, `application/json`, 119,416 bytes decoded (15,461 brotli), `cdn-cache; desc=HIT`.
- **It asks for 12 at a time.** In the app's code, "Load More Results" calls the same search with the
  next offset (read, not clicked).

**Response shape (observed).**

| Path | Holds |
| --- | --- |
| `itineraries[]` | The list: 12 of 13 in load 2, all 13 in request 6 |
| `total` | The count of itineraries: 13 |
| `offset`, `limit` | 0 and 12 (0 and 24 in request 6) |
| `filters` | 17 filters keyed by code, each with `code`, `title`, `config` and `options[]`; each option has `code`, `title`, `count`, `isSelected` and `isAvailable` |
| `queryId`, `filterConfig`, `extraParams` | The query's id, the config name, and `{}` |

Each element of `itineraries[]` is an itinerary (Norwegian's "package") as D5 defines it
([docs/decisions.md](../decisions.md)), not a sailing. Its keys are `objectId`, `bundleType`, `code`,
`packageId` (a string), `title`, `captionTitles`, `startingLocation`, `image`, `destinations[]`,
`embarkationPort{code,title}`, `disembarkationPort`, `portsOfCall[]{code,title}`, `ship{code,title}`,
`duration{days,text}`, `currencyCode`, `taxesAndFees`, `combinedPrice`, `basePrice`, `weight` and
`deals[]`. **There is no departure date.** `portsOfCall` is not in visiting order: for
`PEARL12PHLPHISLUBGIANUSJUPOPPHL` the code reads PHL-PHI-SLU-BGI-ANU-SJU-POP-PHL and `portsOfCall`
lists POP, SLU, BGI, SJU, PHI, ANU. The visiting order is in the sailings call's
`sailingEventSequence`.

**Examples (request 6):**

| Itinerary code | packageId | Ship | Days | From |
| --- | --- | --- | --- | --- |
| `PEARL12PHLPHISLUBGIANUSJUPOPPHL` | 25389799 | Norwegian Pearl | 12 | Philadelphia |
| `DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX` | 25855830 | Norwegian Dawn | 12 | Jacksonville |
| `GEM9MIANPICBRORJWILFMHMIA` | 26161723 | Norwegian Gem | 9 | Miami |

The other ten: Norwegian Pearl (12, 11 days), Dawn (10, 10), Bliss (12, 12, 11), Joy (10, 9) and
Jewel (10). The 13th, `JOY9MIANASCBRORJWILFMHMIA`, was in request 6 and not on load 2's first page.

## The sailings API

In the app's code, the "View Dates" grid calls `GET /api/vacations/sailings/{itineraryCode}` with the
search's `PRICING_GRID` filters as query parameters (of the 17, only `dates` and `guests`). Request
7
made the call once:

`GET https://www.ncl.com/api/vacations/sailings/GEM9MIANPICBRORJWILFMHMIA?dates=Jan-2028`

- **Response (observed):** 200, `application/json`, 43,928 bytes decoded (2,465 brotli),
  `cdn-cache; desc=REVALIDATE`. Top-level keys `itineraryCode`, `itineraryDetails` (with `code`,
  `title`, `ship`, `duration{itinerary,cruising}`, `portsOfCall[]` and the ports) and
  `pricingStateRooms[]`.
- **`pricingStateRooms[]` has one row per sailing and stateroom type.** Here 6 rows, all `sailId`
  `"62518"` (a string), for INSIDE, OCEANVIEW, BALCONY, MINISUITE, SUITE and HAVEN, all `status`
  "AVAILABLE". Each row's keys include `packageId`, `sailId`, `sailingEventSequence`, `sailStartDate`,
  `sailEndDate`, the `vacation` and `package` start and end dates, `stateroomType`, `status`, prices
  and `offerGroups[]`.
- **The distinct `sailId` values are the sailings.** The example: Norwegian Gem, `sailId` 62518,
  `sailStartDate` 2028-01-12, `sailEndDate` 2028-01-21, Miami round trip, sequence
  `MIANPI2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA` (Miami, Great Stirrup Cay, sea, Cabo Rojo, Oranjestad,
  Willemstad, sea, Falmouth, sea, Miami). Dates carry no time of day (`T00:00`).
- **Inference:** `dates` limits the sailings to January 2028, and without it the call would return
  every sailing of the itinerary. Not tested. The other twelve itineraries' sailings were not
  requested.

## What an empty result looks like (D9)

**Observed**, headless load 3, 9:54am EST (14:54:15Z to 14:55:06Z), on
`https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&sort=duration_desc`:
the same trip with the 15-day bucket only, which load 2's response had marked `isAvailable: false`.

- **The API answered 200** with `itineraries: []`, `total: 0`, `offset: 0`, `limit: 12`, the
  `filters` object and the requested filters marked `isSelected: true`. There was no error object.
- **The page said** "Your Search returned 0 matches" and "Please try new search keywords or other
  filtering options to locate an available itinerary that meets your interest." (i18n keys
  `noResultsMessageTitle` and `noResultsMessageSummary`). There was no "of N Cruise Results" counter
  and no "Load More Results" button. The app's code decides "no results" from an empty itinerary list.
- **The trap: the page then shows 12 cards that are not results.** On zero results the app made a
  second, unfiltered search call (`total: 777`) and drew its first 12 itineraries under **"Featured
  Itineraries"**, so the page held 12 "View Dates" buttons. **A reader of the rendered page MUST NOT
  count those cards as the search's results.**
- **Not this string:** "Oops! Your Search Returned No Matches!" is in the app's code for the filter
  menus, and did not appear on load 3.
- **Inference for D9:** a check MAY treat a 200 JSON body with `total: 0`, `itineraries: []` and the
  requested filters echoed as selected as "the site itself said the search has no results". A missing
  `total`, a body that is not JSON, or selected filters that do not match the request SHOULD count as
  a failure. Not tested: whether a filter value the site does not recognise is dropped silently
  instead of giving zero results.

## What this means for T02's plain-fetch probe

The recommendations below are the researcher's, from the observations above.

- **The probe SHOULD fetch the search API, not the `/vacations` page**, whose HTML holds no results.
  Request 6, with no cookies, referer or key, got all 13 in 0.38 s from Akamai's cache (`HIT`):
  `GET https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0`
  with `User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko)
  Chrome/142.0.0.0 Safari/537.36`, `Accept: application/json, text/plain, */*` and compression
  (curl `--compressed`). The page's parameters carry over to the API unchanged; `filterConfig` was
  present on every call observed.
- **How to count.** `total` is the number of itineraries (13 on 2026-11-29) and `itineraries.length`
  is how many came back, at most `limit`. A probe SHOULD set a `limit` above the expected total so that
  one request loads the search, and SHOULD report a failure when `total` exceeds `itineraries.length`.
  Itineraries are not sailings (D5): one itinerary can have several sailings in a month.
- **Where the ship comes from:** `itineraries[i].ship.title` and `.code`, with the itinerary's `code`,
  `packageId`, `title` and `duration.days` beside it.
- **Where the departure date comes from:** not the search response. It is in
  `GET https://www.ncl.com/api/vacations/sailings/{itineraries[i].code}?dates=Jan-2028`, as
  `pricingStateRooms[].sailStartDate`, one sailing per distinct `sailId`. For this search that is 13
  more requests per run.
- **A question for the architect.** [docs/epics/v0.1.md](../epics/v0.1.md) says each probe run MUST
  load each search once, with no loops, and E0.1-T02-S03 reports, as E0.1-T02-S02 does, "the first
  few by ship and departure date". Norwegian's search response has ships but no dates. The options
  seen: one request per search, reporting ship and length only; that plus one sailings call for each
  of the first few itineraries; or a sailings call for every itinerary (13 today). Whether a sailings
  call counts as loading the search again is a reading of the epic's rule this record does not make.
- **Check the echo and recognise failures.** `filters.<code>.options[].isSelected` SHOULD match what
  was requested (CARIBBEAN, Jan-2028, 15 and 9-14, duration_desc). A mismatch, a status other than
  200, a body that is not JSON (an Akamai block page would be HTML) or JSON without `itineraries` or
  `total` SHOULD be reported as a failure.
- **This host's results are not proof for a Worker (inference).** Bot Manager scores requests on
  address reputation and client fingerprint, and data-centre ranges can be scored differently; a
  cached API makes a block less likely, not impossible. A Worker in a non-US Cloudflare location could
  also be shown another market. Only a probe on the deployed Worker can settle either, and it SHOULD
  record `x-nclh-country` and the `currencyCode` of what it reads.
- **Recorded responses for unit tests** (the 13-itinerary search, the first page of 12, the empty
  search, one itinerary's sailings) are in the researcher's captures, not in this repository.

## Open questions

- **Whether a request from Cloudflare's network is refused or challenged**, and whether a Worker's
  location changes the market. Not observable from this host.
- **Whether the APIs stay open without cookies** over time and at the probe's frequency. Seen in two
  API requests 15 seconds apart.
- **One request per search, or sailings calls as well:** the architect's call, above.
- **Not tested:** whether "N-Day" is always nights; the duration buckets' edges; whether an
  unrecognised filter value is dropped silently; the largest accepted `limit`; whether a bare, empty
  or Worker-default User-Agent is accepted; whether the sailings call without `dates` returns every
  sailing; how often the itineraries or their codes change.

**Host note.** Load 1 crashed about 1 s in (`FATAL: SkFontMgr_FontConfigInterface.cpp:163 Not
implemented`) because the host had no fonts or fontconfig. The researcher fixed it without root by
extracting fontconfig and DejaVu fonts into the shared browser install, sourced after the shared env
file. The Celebrity researcher on the same host may hit the same crash.
