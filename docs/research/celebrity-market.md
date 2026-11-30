# Celebrity's market: how a request states it and how a response shows it

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.2-T03-S01 implementer's check on 2026-11-29, from ItineraryWatch's agentspace
host (AWS us-east-2), from 5:34pm to 5:37pm EST (22:34 to 22:38 UTC), within the discovery budget
the T03 dev lead relayed from the architect: one GET of Terry's example search page, at most two of
its public JavaScript files, and one confirming POST through the `celebrity` crate's
`examples/read_once.rs`. The host's zone was EST. It answers the open finding of
[`rust-http-client.md`](rust-http-client.md) ("The market check"), for D9 and D33, and is bound by
the clean room in [AGENTS.md](../../AGENTS.md).

**Marking.** **Observed** means seen in a response during this check. **Inferred** means reasoned
from what was observed, and may be wrong. **Not observed** means this check did not see it. No
cookie value, key or token is recorded here, and the bodies were kept in the session's scratchpad,
not in the repository.

## The short answer

- **The check works (observed).** The query asks for each sailing's `stateroomClassPricing {
  price { currency { code } } stateroomClass { id } }`, Terry's fields (D24). Celebrity answered
  the confirming POST with no GraphQL error, and every currency code on all 6 sailings was `USD`.
  The reader reports `market.currency` as `USD` and fails a read with `other_market` unless every
  sailing read states `USD`.
- **The statement is still open.** The request carries `"currency": "USD"` in its GraphQL
  `variables`, as Terry's working request did (D24), without declaring it in the query. Whether
  Celebrity reads it is **not observed**: the response was in US dollars, but this check made no
  request without it to compare. **Inferred:** a GraphQL server passes a variable the operation
  does not declare to no field, so the variable can matter only if Celebrity reads the request's
  variables outside GraphQL. The reader's notes say that it is sent and not shown to be read.
- **The site's own requests state the market in headers (observed in its JavaScript)**, built from
  the brand, the country code, the currency code and the language. The names of those headers were
  **not observed**: the function that builds them is in a JavaScript file this check did not read.

## The requests made

Each was made once, with no retry, no repeat, no redirect followed and no cookie sent. Every GET
used curl with the desktop Chrome 142 `User-Agent` and browser `Accept` and `Accept-Language`
headers; the POST used the `celebrity` crate's transport (reqwest with rustls).

| # | Time (EST) | Time (UTC) | Request | Status, `server` | Cookie names set |
| --- | --- | --- | --- | --- | --- |
| 1 | 5:34pm | 2026-11-29T22:34:12Z | GET Terry's example search, `https://www.celebritycruises.com/cruises?search=…` | 200 over HTTP/2, `istio-envoy`; 1,825,447 bytes decompressed | `rcgCohorts`, `rwd_id`, `wuc`, `lang`, `wul`, `bgv`, `AKA_A2`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_s`, `bm_so`, `bm_sz` |
| 2 | 5:34pm | 2026-11-29T22:34:53Z | GET `https://www.celebritycruises.com/cruises/assets/_next/static/chunks/app/%5Bmarket%5D/%5Blang%5D/cruises/page-3386afb275be454d.js` | 200 over HTTP/2, `istio-envoy`; 421,834 bytes | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD` |
| 3 | 5:36pm | 2026-11-29T22:36:26Z | GET `https://www.celebritycruises.com/cruises/assets/_next/static/chunks/4172-0dbf8be758120ea8.js` | 200 over HTTP/2, `istio-envoy`; 79,356 bytes | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD` |
| 4 | 5:37pm | 2026-11-29T22:37:22Z | POST `https://www.celebritycruises.com/cruises/graph`, the reader's `cruiseSearch` query for Terry's example | 200, `istio-envoy`, `cdn-cache` `MISS` | Not printed: `read_once` prints the report only |

Request 1's URL is Terry's example in full ([`celebrity-search.md`](celebrity-search.md)); it
carries no secret.

## What the search page shows (request 1)

All observed, in the page's Next.js flight data.

- **The route is `/[market]/[lang]/cruises`, with `market` `us` and `lang` `en`.** The page's
  search parameters are echoed as `{"search": …, "sort": "by:NIGHTS|order:DESC", "country": "USA",
  "currency": "USD"}`.
- **The page holds a market context**: `brand` `C`, `countryCode` `USA`, `currencyCode` `USD`,
  `currencyCodes` `["USD"]`, `language` `en` and `officeCode` `MIA`, and a locale `{country: USA,
  currency: USD, market: us, office: MIA, code: en_US}`.
- **The keys of the page's own data requests carry that context.** The `cruises/filterOptions`,
  `cruises/filterFacets` and `gateway/bestPromotionForMarket` entries are each keyed with
  `officeCode`, `language`, `currencyCodes`, `currencyCode`, `countryCode` and `brand`.
- **The sort options are codes with an attribute and an order**, such as `DURATION_HIGH_TO_LOW`
  with `attribute` `NIGHTS` and `order` `DESC`. Their GraphQL shape was not observed.

## What the page's JavaScript shows (requests 2 and 3)

- **Observed, request 2:** the page's own GraphQL requests to `/graph` set
  `headers: B({brand, countryCode, currencyCode, language})`, built by a function in another
  module. **Inferred:** `Brand: C` (D24) is one of the headers it builds, and the others state the
  country, the currency and the language. **Not observed:** their names.
- **Observed, request 2:** other queries in the file take the market as arguments, such as
  `locale(country: $countryCode, language: $language, currency: $currencyCode, market: $market)`
  and `bestPromotionForMarket(locale: {country: $country, currency: $currency, language:
  $language}, …)`.
- **Observed, request 2:** the page's code reads each sailing's `stateroomClassPricing`, finds an
  entry by `stateroomClass.id`, and takes `price.currency.code`, falling back to the page's own
  currency when an entry has none. It also reads a `displaySailing.lowestStateroomClassPrice` with
  `price.currency.code`. So Terry's fields are the site's own (D24).
- **Observed, request 2:** the results are requested by a hook with a page size of 10, in a module
  that is not in this file. **The `cruiseSearch` query text, its variables and the header builder
  are in neither file read.** The page needs four shared files (`4172`, `3218`, `8170`, `4062`)
  besides its own; request 3 read `4172`, which holds none of them. The budget did not allow
  another.

## The confirming POST (request 4)

All observed, from the report `read_once` printed.

- **Status 200**, `server: istio-envoy`, `content-type: application/json; charset=utf-8`,
  `cdn-cache` `MISS`, no `age`.
- **No GraphQL error**, so `cruiseSearch` accepted the query, the `stateroomClassPricing` fields
  on each sailing, and the undeclared `currency` variable. Accepting the variable does not show
  that it was read.
- **`total` 6 and 6 cruises**, Celebrity Eclipse (`EC`) 3 and Celebrity Ascent (`AT`) 3, the same
  six itineraries and dates as v0.1's recorded response and rust-http-client.md's request 5.
- **Every currency code on all 6 sailings was `USD`**, as the reader's check found: its verdict
  was `read`, with `market` `{country: null, currency: "USD"}`. The report does not print each
  code, so this is observed through the check, not code by code.

## What it means for the reader

- **The reader MUST keep checking every sailing's currency** (D9, D33): it is the only market the
  response is known to state.
- **A sailing with no currency stated MUST fail the read with `other_market`.** The site's own
  code falls back to the page's currency when a price has none (observed), but a reader that did
  the same would assume the market it is meant to check. No such sailing was observed.
- **The country is not checked:** no field of the response is known to state it. The report's
  `market.country` is null.
- **Inferred:** the request SHOULD state the market as the site's own requests do, in the headers
  its header builder sets, once their names are known. Sending header names guessed from the
  argument names would be inventing them, so the reader sends none.

## What is not settled

- **The names of the headers the site's `/graph` requests carry**, beside `Brand`.
- **Whether the `currency` variable does anything.** A request without it was not made, and
  since the query does not declare it, it is likely to do nothing (inferred, above).
- **Whether `cruiseSearch` takes a market argument**, and the GraphQL shape of its sort.
- **What a response for another market looks like**, and whether a sailing ever comes back with no
  currency.
