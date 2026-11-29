# How Celebrity serves its results

RFC 2119 keywords; the capitals are load-bearing.

**Status:** observed on 2026-11-29, from 9:48am to 9:53am EST (14:48 to 14:53 UTC), from
ItineraryWatch's agentspace host (AWS us-east-2, linux/arm64, egressing from an AWS address), by the
E0.1-T01-S02 researcher with curl 8.18.0 and Playwright 1.65 driving Chrome Headless Shell
159.0.8154.6. Nothing else was read and nothing was web-searched. The story is E0.1-T01-S02 in
[the v0.1 epic](../epics/v0.1.md), bound by the clean room in [AGENTS.md](../../AGENTS.md).

**Marking.** **Observed** means seen in a response during this research. **Inference** means
reasoned from what was observed, and may be wrong. **Not observed** means this research did not see
it. No cookie, key or token value is recorded here, and the captures are not in the repository.

## The search

Terry's example search, as given in [README.md](../../README.md):

```text
https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD
```

Its `search=` value holds three filters separated by `|`: `nights:9~11,gte12` (9 to 11 nights, or
12 and more), `startDate:2028-01-01~2028-01-31` (sailing in January 2028) and `visiting:CARI`
(visiting the Caribbean). `sort`, `country` and `currency` are outside `search=`.

## The story's three questions

1. **Where the results come from.** **Observed:** the plain request's HTML holds no sailings, only
   5 loading placeholders where they go, but it does hold facet counts for this exact search (a
   `cruises/filterFacets` entry). **Inference:** the counts mean 6 results, itineraries or sailings
   unknown, and the result cards are fetched by the page's JavaScript after it loads. **Not
   observed:** that request. Both headless loads got the "Under Maintenance" page and made no XHR or
   fetch, so its method, URL, body and response are unknown.
2. **What an empty result looks like (D9).** **Not observed; inferred only**, from a "no results"
   string in the page and the facet block's shape (below).
3. **Whether a request from the host is refused.** It depended on the client (all observed):
   - `curl` with its default `User-Agent`: **403** "Access Denied" from Akamai.
   - `curl` with a desktop Chrome `User-Agent` and browser `Accept` headers: **200, the real page**.
   - Headless Chromium, with either `User-Agent`: **200, an "Under Maintenance" page** with no
     results. Because that page is a 200, a checker MUST NOT treat a 200 as a successful read (D9).

## Requests made

Each request was made once, with no loops and no retries.

| # | When (EST, UTC) | Kind | Client and `User-Agent` | Result |
| --- | --- | --- | --- | --- |
| 1 | 9:48am, 14:48:51Z | `GET /robots.txt` | `curl`, desktop Chrome UA | 200, 669 bytes |
| 2 | 9:49am, 14:49:13Z | Plain GET of the search | `curl`, desktop Chrome UA, browser `Accept` headers | 200, the real page: 130,525 bytes gzip, 1,825,478 decompressed |
| 3 | 9:50am, 14:50:28Z | Headless load of the search | Chrome Headless Shell, UA set to desktop Chrome 159 | 200, "Under Maintenance" page |
| 4 | 9:51am, 14:51:37Z | Plain GET of the search | `curl`, its default UA (`curl/8.18.0`) | 403 "Access Denied", `AkamaiGHost` |
| 5 | 9:53am, 14:53:05Z | Headless load of the search | Chrome Headless Shell, its default `HeadlessChrome` UA | 200, the same "Under Maintenance" page |

- **Totals:** 1 `robots.txt` request, 2 plain requests and 2 headless loads (each the document plus
  3 failed sub-resources). **No request was made to a results endpoint**, because none was found. A
  third headless load and an empty-result load were not spent, since every load was turned away.
- **`robots.txt` (observed):** `User-agent: *` disallows `/search/`, `/booking/`,
  `/itinerary-details/`, `/room-selection/`, `/account/`, `/flights/` and others, but not `/cruises`.
- **Not attempted:** hiding the headless browser's automation flag. The session's permission
  controls stopped it before any request was made. Making a browser look less like one to get past a
  bot defence is evasion, which ItineraryWatch has not decided on; it is for the architect and Terry.

## The plain request

### The request that worked (request 2)

```http
GET https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD
User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36
Accept: text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8
Accept-Language: en-US,en;q=0.9
Upgrade-Insecure-Requests: 1
Accept-Encoding: gzip
```

**Observed:** no cookies were sent; HTTP/2 200, no redirect, 0.48 seconds; title "Find 9 to 12+
Night Caribbean Cruises | Find Cruises for 2026 & 2027".

- **Observed, headers:** `server: istio-envoy`, `x-middleware-rewrite: /us/en/cruises?search=…` (a
  Next.js middleware rewrite), `cache-control: max-age=0, no-cache, no-store`, and Akamai's
  `x-akamai-transformed`, `akamai-grn` and `server-timing` entries (`cdn-cache; desc=MISS`, `ak_p`).
- **Observed, cookie names set** (values not recorded): `rcgCohorts`, `rwd_id`, `wuc`, `lang`,
  `wul`, `bgv`, `AKA_A2`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_s`, `bm_so`, `bm_sz`. No
  marker of Cloudflare, PerimeterX/HUMAN, Imperva/Incapsula, DataDome or Kasada was seen.
- **Inference, not confirmed:** `_abck`, the `bm_*` cookies and obfuscated script paths near the end
  of the HTML look like Akamai Bot Manager and its sensor script.

### What the HTML holds

- **Observed:** a Next.js App Router page, its data in `self.__next_f.push` flight chunks, with no
  `__NEXT_DATA__` and no `window.__INITIAL_STATE__`.
- **Observed, placeholders:** 5 elements with `data-testid="itinerary-card-skeleton"` and
  `aria-busy="true"`, and one `data-testid="search-results-details-count-skeleton"`.
- **Observed, absent:** `EC12D059` (the package code of Terry's example, [D5](../decisions.md)),
  any `packageCode`, and any itinerary name. Dates in January 2028, 2028-01-17 among them, do occur,
  but only as `start`/`end` ranges in promotion criteria (such as a "Black Friday Sale") under
  `gateway/bestPromotionForMarket`, not as sailings.
- **Observed, the SWR `fallback`** in the flight payload has three keys: `cruises/filterOptions`,
  `cruises/filterFacets` and `gateway/bestPromotionForMarket`.
  - **`cruises/filterOptions`** holds counts across all cruises and the labels for codes, such as
    `{"code":"EC","label":"Celebrity Eclipse",…}`.
  - **`cruises/filterFacets`** is keyed with this search's filter string,
    `filters:"nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI"`, and holds codes and
    counts only, as a list of `{"key":…,"facets":[{"code":…,"count":…}]}`. Zero counts are listed
    too, such as `voyageType` `RIVER` 0.
- **Observed, the nonzero counts in `cruises/filterFacets`:**

  | Facet | Counts |
  | --- | --- |
  | `voyageType` | `OCEAN` 6 |
  | `departurePort` | `FLL` 6 |
  | `ship` | `EC` 3, `AT` 3 |
  | `destination` | `CARIB` 5, `T.PAN` 1 |
  | `nights` | `9` 1, `10` 1, `11` 2, `12` 2, and other lengths |
  | `startDate` | `2028-01` 6, and other months |
  | `visiting` | `CARI` 6, and overlapping regions, countries and ports |

  `nights` and `startDate`, which the search filters on, also count values outside it (`nights`
  `7` is 14, for example), while the in-range values sum to 6. **Inference:** a facet is counted
  without its own filter, the usual way a multi-select facet works. The facets the search does not
  filter on (`voyageType`, `departurePort`, `ship`, `destination`) each sum to 6.
- **Observed:** in the server-rendered ship filter only Celebrity Ascent, Celebrity Eclipse and the
  "Edge Series" group are enabled; the other ship checkboxes have `data-disabled="true"`.
- **Inference:** the search matches 6 results from Fort Lauderdale in January 2028, 3 on Celebrity
  Eclipse and 3 on Celebrity Ascent, which fits Terry's example sailing (Celebrity Eclipse,
  2028-01-17; D5). **Not observed:** whether 6 counts itineraries or sailings.
- **Observed, candidates:** `https://www.celebritycruises.com/graph` is the `data-endpoint` of a
  merchandising banner, and the facet objects carry GraphQL `__typename` values such as
  `CruiseListFilter`. **Inference:** the results may come from a GraphQL request. **Not observed:**
  `/graph` carrying results, or any query name. `https://aws-prd.api.rccl.com` also appears, as the
  loyalty account widget's base URL, not the search's.

### The refused request (request 4)

- **Observed:** HTTP/2 403, `server: AkamaiGHost`, 390 bytes of HTML, `server-timing: cdn-cache;
  desc=HIT`, titled "Access Denied": "You don't have permission to access
  "<http://www.celebritycruises.com/cruises?>" on this server", with a reference number.
- **Inference:** Akamai refused the client at its edge. **The cause is not isolated to the
  `User-Agent`:** this research did not record whether request 4 sent the browser `Accept` headers,
  and curl's TLS and HTTP/2 fingerprint differs from a browser's either way.

## The headless browser

**Setup:** Playwright 1.65, `chromium.launch()`, locale `en-US`, time zone `America/New_York`,
viewport 1366 by 900. The script logged every request and waited up to 45 seconds for the
placeholders to go and a results or no-results string to appear.

- **Observed, load 3** (UA set to desktop Chrome 159): the document was HTTP 200 with
  `server: AkamaiNetStorage`, 3,050 bytes of HTML (1,294 gzip), `last-modified: Tue, 19 Apr 2016
  23:22:55 GMT`, no cookies and an unchanged URL, titled "Celebrity Cruises - Under Maintenance"
  ("Please be patient with us as we improve your web experience. We'll be back shortly!"). The other
  3 requests, two images on another host (`ERR_CERT_COMMON_NAME_INVALID`) and a Google Fonts
  stylesheet blocked as mixed content, were the whole load: **no XHR or fetch was made.** The wait
  timed out. `navigator.webdriver` was `true`.
- **Observed, load 5** (default `HeadlessChrome/159.0.8154.6` UA): the same result, with the same
  `etag`, no cookies and no XHR.
- **Inference, not proven:** the site was not under maintenance, and the page is bot deflection: a
  fixed page from Akamai's storage, dated 2016, served with a 200 to a client judged to be a bot.
  The signal may be the headless browser itself, since the `User-Agent` made no difference. No plain
  request was made between the two loads to check that the real page was being served then.
- **A host caveat:** the headless shell on this host ran without fonts or fontconfig installed.
  **Observed:** its screenshots show layout with no text. Celebrity's loads did not crash; the
  Norwegian story's first load on the same host did, for that reason. **Open:** a browser with no
  fonts is an unusual fingerprint, so it is not known whether a fuller browser would be deflected
  too.

## What an empty result looks like

**Not observed.** No empty-result search was loaded. What follows is inference from the real page.

- **Observed, in the page's text strings:** `itineraryCard.noResultsMessage`, "Sorry, there were
  no cruise search results for the selected filters", beside `itineraryCard.clearAllFilters` ("Clear
  all"). **Inference:** the results area shows this for a search with no results. (Another string,
  `searchBar.noResultsTitle`, belongs to the destination search box.)
- **Inference:** an empty search's `cruises/filterFacets` entry would be well formed with every
  count 0 (zero counts are listed, as `RIVER` 0 shows) and every ship checkbox disabled. That would
  let a plain fetch tell "the site says no results" (a well-formed facet block, all 0) from "could
  not read" (no facet block, a 403 or the maintenance page).
- **For [D9](../decisions.md):** until an empty search is observed, a checker has no confirmed marker
  that the site itself said there are no results, so it MUST count an empty result as a failure.

## What this means for the probes

### T02's plain-fetch probe

**The request to reproduce** is request 2, sent once per run (the epic's "gentle" rule). It worked
from this host once, at 9:49am EST on 2026-11-29. **It is not proven for a Worker**, which egresses
from Cloudflare's network with its own TLS and HTTP/2 fingerprint, either of which Akamai can judge.
The probe SHOULD send a browser-like `User-Agent` and `Accept` headers as request 2 did, since
`curl`'s default was refused, though that refusal's cause is not isolated.

**The three response kinds** (markers observed):

| Kind | Markers | How the probe MUST treat it |
| --- | --- | --- |
| The real page | 200; `server: istio-envoy`; `x-middleware-rewrite`; about 1.8 MB of HTML; title starting "Find"; a `cruises/filterFacets` entry keyed with this search's filter string | A page that was read |
| Akamai refusal | 403; `server: AkamaiGHost`; `<TITLE>Access Denied</TITLE>` | A failure, with the status reported |
| Maintenance page | 200; `server: AkamaiNetStorage`; about 3 KB; `<title>Celebrity Cruises - Under Maintenance</title>` | A failure; it MUST NOT be read as a page with no results |

A response that matches none of the three MUST also be a failure, since the site may change its
pages (D9).

**How a count can be read:** in the flight payload (the `self.__next_f.push` strings,
JSON-escaped), find the `cruises/filterFacets` entry, then the facet with `"key":"voyageType"`
(observed: `OCEAN` 6) or `departurePort` (observed: `FLL` 6). **Inference:** the sum of its counts
is the number of results; whether it counts itineraries or sailings is not known. The `ship` facet
gives counts per ship code (observed: `EC` 3, `AT` 3), and `cruises/filterOptions` maps codes to
names. Because a facet the search filters on appears to be counted without its own filter, the
probe SHOULD count from one it does not filter on, such as `voyageType`.

**Still open for T02:** the story asks for "the first few by ship and departure date", and **the
plain page holds neither per sailing**, only the month facet and per-ship counts. That needs the
results request, which could be found with a browser that is not turned away (such as a person's
own browser's developer tools) or by reading the page's public JavaScript, then tried as a plain
request. Until then, T02 can report a count and per-ship counts, not a list of sailings.

### T03's Browser Rendering probe

- **Inference, not observed:** Browser Rendering is a headless Chromium, so Akamai may serve it the
  same 200 maintenance page whatever its `User-Agent`, as it did here. The probe MUST recognise that
  page as a failure.
- **Inference:** the `_abck` and `bm_*` cookies set on request 2 suggest that a client that never
  runs the sensor script might be challenged on later requests. **Not observed:** a second plain
  request with the browser UA.

## Open questions

- **Which request returns the sailings** (method, URL, body, headers) and what it returns. A
  GraphQL call to `/graph` is a candidate and is not shown.
- **Whether the 6 counts itineraries or sailings**, and so how a count maps to D5's sailings.
- **What a search with no results looks like**, on the page, in its facet block and in the results
  request.
- **Whether a Worker's plain fetch gets the real page**, and whether Browser Rendering gets it or the
  maintenance page.
- **What Akamai judged** in request 4's 403 (the `User-Agent`, missing headers or the TLS
  fingerprint) and in the maintenance page (the headless browser, this host's fontless setup, or
  something else), and so **whether a fuller browser, with fonts installed, is deflected too.**
- **Whether repeated plain requests, or requests spread across a day, stay unchallenged.** Only one
  plain request with the browser UA was made.
- **Whether Celebrity's terms of use allow automated reading of its searches.** Not covered here.
