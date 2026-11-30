# Celebrity's itinerary days: where a sailing's days are, how a search is paged, and which headers state the market

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.3-T01-S01 researcher's check on 2026-11-30, from ItineraryWatch's agentspace
host (AWS us-east-2), from 3:27am to 3:31am EST (08:27 to 08:31 UTC), within the story's budget of
**at most 8 live requests: at most 3 GETs of Celebrity's public pages and scripts, and at most 5
POSTs to its `/graph` endpoint**. The host's zone was EST. All 8 were used, 3 GETs and 5 POSTs. It
answers, for D5, D9 and D57, where `cruiseSearch` holds each sailing's days and how a search of
several pages is paged, and, for D33 and D50, the names of the headers that state the market. It
builds on [`celebrity-market.md`](celebrity-market.md) and is bound by the clean room in
[AGENTS.md](../../AGENTS.md).

**Marking.** **Observed** means seen in a response during this check. **Inferred** means reasoned
from what was observed, and may be wrong. **Not observed** means this check did not see it. No
cookie value, token or key is recorded here. The bodies of the page and of the scripts were kept in
the session's scratchpad, not in the repository; the one recorded response is
[`recorded-graph-days-response.json`](../../fixtures/celebrity/recorded-graph-days-response.json)
(the fixtures' README says how it was recorded).

## The short answer

- **Each sailing's days are in `cruiseSearch`'s results (observed).** A cruise holds
  `masterSailing.itinerary.days` and, for each of its `sailings`, `itinerary.days`: a list with one
  entry per day, each with a `number`, a `type` and a list of `ports`. Each port entry has an
  `activity`, an `arrivalTime`, a `departureTime` and a `port` with a `code`, a `name` and a
  `region`.
- **A day has a number and no date (observed).** Its date is the sailing's `startDate` plus
  `number - 1` (inferred).
- **A time is `HH:MM:SS`, with no date and no zone, and is `null` when the line lists none
  (observed).** It is the port's local time (inferred).
- **A day at sea is `type: "CRUISING"` (observed)**, with one placeholder port, `ASE` "Cruising",
  and both times `null`.
- **The ship's name, the itinerary's code and its title are in the response (observed)**, so the
  adapter needs no table of ship codes.
- **A day can hold two ports (observed, once)**, the `MULTI_PORT` day. D59 settles how the record
  holds it: each day is an ordered list of stops.
- **A search of several pages is paged by `pagination: {count, skip}`, and `skip` counts cruises
  (observed).** `total` counts cruises. **A page past the end returns `total` 0 and no cruises, with
  HTTP 200 (observed)**, so `total` 0 alone does not prove an empty search.
- **`/graph` accepts the market headers `Country`, `Currency`, `Language` and `Office` (observed,
  once)**, which the site's own code builds beside `Brand`. `X-Session-Id` MUST NOT be sent.
- **Introspection is switched off (observed)**: a masked HTTP 500.

## Where the days are

**Source:** the site's own `CruisesSearchResults` query, read in a public script (request 4,
observed), and Celebrity's answer to our query (request 5, the fixture). The query is under "The
query sent for the fixture", below.

| What | Field, as a path from a cruise | Seen as | Mark |
| --- | --- | --- | --- |
| The cruise, a group of sailings of one itinerary | `cruises[].id` | `EC12FLL-2827040659`, the `groupId` in D5's itinerary URL | Observed |
| The itinerary's code | `masterSailing.itinerary.code` | `EC12D059`, D5's package code | Observed |
| The itinerary's title | `masterSailing.itinerary.name` | `Ultimate Southern Caribbean` | Observed |
| The nights | `masterSailing.itinerary.sailingNights` and `totalNights` | `12` and `12`, the same on all 6 | Observed |
| The ship, code and name | `masterSailing.itinerary.ship { code name }` | `{"code":"EC","name":"Celebrity Eclipse"}`; the other ship is `AT`, `Celebrity Ascent` | Observed |
| The departure port | `masterSailing.itinerary.departurePort { code name region }` | `FLL`, `Fort Lauderdale`, `Florida` | Observed |
| The port codes in order | `masterSailing.itinerary.portSequence` | `FLL_AUA_CUR_BON_SXM_SLU_ANU_FLL`: codes only, no days at sea | Observed |
| The itinerary's kind | `masterSailing.itinerary.type` and `voyageType` | `CRUISE` and `OCEAN` | Observed |
| The days | `masterSailing.itinerary.days[]` and `sailings[].itinerary.days[]` | A list, one entry per day | Observed |
| A day's number | `days[].number` | `1` to `13`, contiguous | Observed |
| A day's kind | `days[].type` | `PORT`, `CRUISING` or `MULTI_PORT` | Observed |
| A day's ports | `days[].ports[]` | One entry on a `PORT` or `CRUISING` day, two on the one `MULTI_PORT` day | Observed |
| What the ship does there | `days[].ports[].activity` | `EMBARK`, `DOCKED`, `TENDERED`, `CRUISING` or `DEBARK` | Observed |
| The arrival time | `days[].ports[].arrivalTime` | `"08:00:00"`, or `null` | Observed |
| The departure time | `days[].ports[].departureTime` | `"23:00:00"`, or `null` | Observed |
| The port | `days[].ports[].port { code name region }` | `AUA`, `Oranjestad`, `Aruba` | Observed |
| The sailing's id | `sailings[].id` | `EC12D059_2028-01-17`: the itinerary's code, `_`, the start date | Observed |
| The sailing's dates | `sailings[].sailDate`, `startDate`, `endDate` | `2028-01-17`, `2028-01-17`, `2028-01-29` | Observed |
| The sailing's own itinerary | `sailings[].itinerary { code days }` | The same code and the same days as `masterSailing`'s, on all 6 | Observed |

The site's query also asks for `preTour` and `postTour` (each with `days` and `duration`),
`destination`, `rivers` and `media` on the itinerary (observed in request 4). Our query did not ask
for them.

### How a day is shown

- **A day has no date (observed).** The site asks a day for `number`, `type` and `ports` only.
  **Inferred:** day `n` falls on the sailing's `startDate` plus `n - 1` days. Observed on all 6
  cruises: each has `sailingNights + 1` days numbered 1 upward without a gap, and `startDate` plus
  `sailingNights` is `endDate`, so the last day falls on `endDate`.
- **A time is a string `HH:MM:SS`, 24-hour, with no date and no zone (observed).** Every value in the
  fixture is on the hour or the half hour, from `06:00:00` to `23:00:00`. **Inferred:** it is the
  port's local time. Oranjestad's `08:00:00` to `23:00:00` is D5's "Docked from 8:00 am - 11:00 pm",
  and the page's own strings render the times as "Docked: {arrivalTime} - {departureTime}" with no
  zone (request 2). **Not observed:** a zone stated anywhere.
- **A time that is not listed is `null`, never absent (observed).** The embarkation day's
  `arrivalTime` is `null`, the disembarkation day's `departureTime` is `null`, and every day at sea
  has both `null`. GraphQL returns every field asked for, so absence cannot arise.
- **A day at sea (observed, 26 in the fixture):** `type: "CRUISING"`, one port entry with
  `activity: "CRUISING"`, both times `null`, and the placeholder port
  `{"code":"ASE","name":"Cruising","region":null}`. The page shows it as "At Sea"
  (`itineraryCard.atSeaLabel`, request 2). **Inferred:** an adapter SHOULD take
  `type == "CRUISING"` as the day at sea and MUST NOT take `ASE` for a port.
- **Embarkation and disembarkation are ports with an activity (observed):** day 1 is `EMBARK` with a
  departure time only, and the last day is `DEBARK` with an arrival time only.
- **A tendered port is `activity: "TENDERED"` with both times (observed, 2 in the fixture: George
  Town, Grand Cayman).** The page shows "Tendered: {arrivalTime} - {departureTime}".
- **All 72 port entries of the fixture, by kind (observed):**

  | `type` | `activity` | Entries | Arrival | Departure |
  | --- | --- | --- | --- | --- |
  | `PORT` | `DOCKED` | 30 | Listed | Listed |
  | `PORT` | `EMBARK` | 6 | `null` | Listed |
  | `PORT` | `DEBARK` | 6 | Listed | `null` |
  | `PORT` | `TENDERED` | 2 | Listed | Listed |
  | `CRUISING` | `CRUISING` | 26 | `null` | `null` |
  | `MULTI_PORT` | `CRUISING` and `DOCKED` | 2 | Listed | Listed |

  `region` is `null` only for `ASE` and `PTY`.
- **Port names are Celebrity's own spelling, in ASCII (observed):** `Willemstad` has the region
  `Curacao`, `St. Johns` has no apostrophe, and the fixture also holds `Colon` and `Fort De France`.

### Per itinerary or per sailing

- **Both are offered (observed):** `masterSailing.itinerary.days` and each
  `sailings[].itinerary.days` were accepted, and on all 6 cruises they were equal.
- **Not observed: a cruise with two sailings in one response.** Every cruise of this search had one
  sailing, whose id matches its `masterSailing`, so the comparison says nothing about whether two
  sailings can differ. The page's own text, "Port sequence and times may vary depending on sail
  date" (`portsDrawer.sailingsDisclaimer`, request 2), suggests they can (inferred).
- **Inferred:** an adapter that wants each sailing's days SHOULD read `sailings[].itinerary.days`,
  which is per sailing by its place in the response. The site's own query reads only
  `masterSailing.itinerary.days`, and asks each sailing for `itinerary { code }` alone.
- **Not observed:** whether `sailings` lists only the sailings inside the search's `startDate`
  window or every sailing of the cruise.

### The `MULTI_PORT` day: settled by D59

- **Observed:** `AT11C026` (Celebrity Ascent, sailing 2028-01-03), day 7 is `type: "MULTI_PORT"`
  with two ports. The first is

  ```text
  {"activity":"CRUISING","arrivalTime":"06:00:00","departureTime":"15:00:00","port":{"code":"PTY","name":"Panama Canal (Cruising)","region":null}}
  ```

  And the second is
  `{"activity":"DOCKED","arrivalTime":"17:00:00","departureTime":"21:00:00","port":{"code":"ONX","name":"Colon","region":"Panama"}}`.
  So a `CRUISING` activity can carry times, and a day can hold more than one port. Only one such day
  was seen, in the 72 port entries of the fixture.
- **D57's record had, per day, one port or a day at sea**, which has no place for this day. **D59
  (Terry, 2026-11-30) settles it:** each day of a sailing holds an ordered list of one or more
  stops, in the line's order. A stop is a port (name, arrival and departure times), scenic
  cruising such as a canal transit (name, start and end times, each absent when not listed), or a
  day at sea, which MUST be the day's only stop. The adapter MUST NOT fail a sailing for having a
  day with several stops.
- **The record change is E0.3-T01-S03's, and mapping Celebrity's `PORT`, `CRUISING` and
  `MULTI_PORT` days onto it is E0.3-T02-S01's.** This record states what Celebrity returns, and
  does not choose the mapping. Day 7's `PTY` entry (`activity: "CRUISING"`, with times) and `ONX`
  entry (`DOCKED`) are the two stops D59's list is meant to hold.

## Eclipse `EC12D059`, 2028-01-17, day by day against D5

Read from the fixture (observed), `cruises[0]`: `id` `EC12FLL-2827040659`, itinerary `EC12D059`
"Ultimate Southern Caribbean", 12 nights, ship `EC` "Celebrity Eclipse", sailing
`EC12D059_2028-01-17`, `startDate` 2028-01-17, `endDate` 2028-01-29. The days are
`masterSailing.itinerary.days`; the sailing's own `itinerary.days` is identical (observed). Every
day has one port entry. A day's date is inferred, as above.

| Day | Date (inferred) | `type` | `activity` | Port (`code`, `name`, `region`) | Arrival | Departure | D5 | Match |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 2028-01-17 | `PORT` | `EMBARK` | `FLL`, Fort Lauderdale, Florida | `null` | 16:00:00 | Fort Lauderdale, departing 4:00pm | Yes |
| 2 | 2028-01-18 | `CRUISING` | `CRUISING` | `ASE`, Cruising, `null` | `null` | `null` | A day at sea | Yes |
| 3 | 2028-01-19 | `CRUISING` | `CRUISING` | `ASE`, Cruising, `null` | `null` | `null` | A day at sea | Yes |
| 4 | 2028-01-20 | `PORT` | `DOCKED` | `AUA`, Oranjestad, Aruba | 08:00:00 | 23:00:00 | Oranjestad (Aruba), "Docked from 8:00 am - 11:00 pm" | Yes |
| 5 | 2028-01-21 | `PORT` | `DOCKED` | `CUR`, Willemstad, Curacao | 08:00:00 | 17:00:00 | Willemstad (Curaçao) | Yes; the region is spelled `Curacao`, with no cedilla |
| 6 | 2028-01-22 | `PORT` | `DOCKED` | `BON`, Kralendijk, Bonaire | 08:00:00 | 17:00:00 | Kralendijk (Bonaire) | Yes |
| 7 | 2028-01-23 | `CRUISING` | `CRUISING` | `ASE`, Cruising, `null` | `null` | `null` | A day at sea | Yes |
| 8 | 2028-01-24 | `PORT` | `DOCKED` | `SXM`, Philipsburg, St. Maarten | 07:00:00 | 16:00:00 | Philipsburg (St. Maarten) | Yes |
| 9 | 2028-01-25 | `PORT` | `DOCKED` | `SLU`, Castries, St. Lucia | 08:00:00 | 17:00:00 | Castries (St. Lucia) | Yes |
| 10 | 2028-01-26 | `PORT` | `DOCKED` | `ANU`, St. Johns, Antigua | 08:00:00 | 17:00:00 | St. John's (Antigua) | Yes; written `St. Johns`, with no apostrophe |
| 11 | 2028-01-27 | `CRUISING` | `CRUISING` | `ASE`, Cruising, `null` | `null` | `null` | A day at sea | Yes |
| 12 | 2028-01-28 | `CRUISING` | `CRUISING` | `ASE`, Cruising, `null` | `null` | `null` | A day at sea | Yes |
| 13 | 2028-01-29 | `PORT` | `DEBARK` | `FLL`, Fort Lauderdale, Florida | 07:00:00 | `null` | Fort Lauderdale, arriving back 2028-01-29 at 7:00am | Yes |

- **Every day matches D5 (observed against D5's text):** the 4:00pm departure, the two days at sea
  after Fort Lauderdale, Oranjestad docked from 8:00am to 11:00pm, the one day at sea after
  Kralendijk, the two before home, and the 7:00am return on 2028-01-29 (day 13 falls on `endDate`).
- **The spelling differences from D5 are two:** `Curacao` for `Curaçao` (Celebrity's response is
  ASCII), and `St. Johns` for `St. John's`. D5 names each place by its city and island; Celebrity's
  `name` is the city (`Willemstad`) and its `region` the island, state or country (`Curacao`).
- **D5 lists times only for Oranjestad and the two ends.** The times of the other ports are checked
  against nothing here; E0.3-T03-S01's one GET of the itinerary page is the check for them.
- **The cruise's `id`, `EC12FLL-2827040659`, is D5's URL's `groupId`**, and `EC12D059` its
  `packageCode` (observed).

## How a search of several pages is paged

- **The shape (observed, request 4's code and requests 5 to 7):**
  `pagination: {count: <page size>, skip: <cruises to skip>}`, of type `CruiseSearchPagination`. The
  site's own hook asks page `n`, counting from 0, as `{count: size, skip: n * size}`.
- **`skip` counts cruises (observed, request 6):** `count: 4, skip: 4` returned the 5th and 6th
  cruises of request 5's order, `AT10D099` and `EC09D138`.
- **`total` counts cruises, the same unit as a page (observed in the site's code and in request
  6).** The code reads `canLoadMore = cruises.length < total` and `totalPages = ceil(total / size)`,
  and request 6 returned `total` 6 with 2 cruises. **Not observed:** a search in which a cruise had
  more than one sailing, so data does not show whether `total` would then differ from the number of
  sailings. By the code it counts cruises (inferred).
- **`total` is the whole search's count on a page inside the results (observed):** 6 on `skip: 0`
  and on `skip: 4`.
- **A page past the end returns `total` 0 and no cruises (observed, request 7).** With `count: 24,
  skip: 24` against a search of 6, Celebrity answered HTTP 200, no `errors`,
  `cache-control: public, max-age=0`, and this body in full:
  `{"data":{"cruiseSearch":{"results":{"total":0,"cruises":[]}}}}`.
- **Why `total: 0` alone does not prove an empty search (inferred, for D9):** a page past the end
  and, plausibly, a search with no results both read `total` 0 and `cruises: []`. An empty first
  page was **not observed**, so what an empty search returns is unknown. An adapter MUST NOT take a
  later page's `total` 0 as "the search has no results", and MUST NOT take an empty first page as
  the site saying so without the evidence D9 asks for. It SHOULD stop paging once it holds `total`
  cruises from the first page, and not read on to an empty page.
- **Sort (observed):** `sort: {by: "NIGHTS", order: "DESC"}`, of type `CruiseSearchSort`, was
  accepted, and the results came in 12, 12, 11, 11, 10 and 9 nights. The site builds it from the
  URL's `sort=by:NIGHTS|order:DESC` by splitting on `|` and `:`; `by:RECOMMENDED`, or no `sort`,
  becomes `{by: "RECOMMENDED"}` with no order (observed in request 4's code). **Inferred:** paging
  SHOULD send a sort, so that the order is the same from page to page. Whether the order is stable
  between ties was not observed.
- **Without a sort, the 2026-11-29 recording came in another order (`EC09D138` first)**; with
  `NIGHTS` `DESC`, `EC12D059` comes first (observed, comparing the two fixtures).
- **Caching (observed):** the results pages carried `cache-control: public, max-age=900`; the empty
  page past the end carried `max-age=0`. All five POSTs reported `cdn-cache` `MISS`.
- **Page size:** the site's code exports a constant `24` beside `/cruises/graph` and `cruiseSearch`
  (observed, module 13458); what uses it was not read. [`celebrity-market.md`](celebrity-market.md)
  saw a page size of 10 in the site's hook. Celebrity accepted 24 and 4 here.

## The market headers (D50's open point)

**Observed, request 4** (the public script `4062-17addc4d6c00226d.js`, module 15797, the function
the page's script calls as `B(...)`): the headers of the site's own `/graph` requests are built as
follows. Names only; the values come from the page's market context.

| Header | Built from | Set |
| --- | --- | --- |
| `Content-Type` | The constant `application/json` | Always |
| `Accept` | The constant `application/json` | Always |
| `Brand` | The brand code (`C`) | Always |
| `Country` | The country code (`USA` on Terry's example page) | When set |
| `Currency` | The currency code (`USD`) | When set |
| `Language` | The language (`en`) | When set |
| `Office` | The office code (`MIA`) | When set |
| `X-Session-Id` | The value of the `rwd_id` cookie | When set |

- **Also observed (module 67306):** the request function POSTs to `/cruises/graph` with those
  headers, and then sets `Apollographql-Client-Name` (the site's client name) and
  `Apollographql-Query-Name` (the operation's name).
- **The values on Terry's example page (observed, request 2's market context):** brand `C`, country
  `USA`, currency `USD`, language `en`, office `MIA`.
- **`/graph` accepts them (observed, request 8).** With `Country: USA`, `Currency: USD`,
  `Language: en` and `Office: MIA` beside `Brand: C`, it answered 200, with no `errors`, and the same
  6 cruises, in the same order, as request 5, every `stateroomClassPricing` entry in `USD` (6
  classes each: `INTERIOR`, `OUTSIDE`, `BALCONY`, `CONCIERGE`, `AQUA`, `DELUXE`). **Not observed:**
  whether they change anything, since the answer without them was in `USD` too, and no request for
  another market was made.
- **`X-Session-Id` MUST NOT be sent.** The site fills it from the `rwd_id` cookie's value, so it
  carries a cookie's value, a session identity and not the market, and D33 forbids replaying
  another session's cookies. It was not sent. No cookie value is recorded here.
- **The `Apollographql-*` headers SHOULD NOT be sent**: they name the site's own client, and
  sending them would be posing as it (D33). They were not sent.
- **Inferred, for E0.3-T02-S01:** the market is stated by `Country`, `Currency`, `Language` and
  `Office` beside `Brand`, as the site's own code does, and D33 allows it. The adapter MUST keep
  checking every sailing's currency (D9, D33), since a header the site accepts is not shown to be
  read.
- **The `currency` GraphQL variable:** the site's query declares none, and its hook sends
  `filters`, `qualifiers`, `sort`, `pagination` and `enableNewCasinoExperience` only (observed in
  request 4). **Inferred:** `"currency": "USD"` in the `celebrity` crate's variables is not how the
  site states the market; the headers are.

## Introspection

**Observed (request 1):** a scoped `__schema` query was answered with HTTP **500**, `server:
istio-envoy`, `x-powered-by: Express`, `content-type: application/json; charset=utf-8`, and this
95-byte body:
`{"errors":[{"message":"Internal server error","extensions":{"code":"INTERNAL_SERVER_ERROR"}}]}`.
**Inferred:** introspection is switched off at `/graph` and is refused with a masked 500 and not a
validation error, so the schema is not available this way, and the field names here come from the
site's own query and from Celebrity's acceptance of ours. **Not observed:** whether a validation
error on an unknown field is masked the same way.

## The query sent for the fixture

Our own text, with no secret in it, on one line as sent (request 5).

```graphql
query ItineraryWatchSearch($filters: String, $sort: CruiseSearchSort, $pagination: CruiseSearchPagination) { cruiseSearch(filters: $filters, sort: $sort, pagination: $pagination) { results { total cruises { id masterSailing { itinerary { name code sailingNights totalNights type voyageType portSequence ship { code name } departurePort { code name region } days { number type ports { activity arrivalTime departureTime port { code name region } } } } } sailings { id sailDate startDate endDate itinerary { code days { number type ports { activity arrivalTime departureTime port { code name region } } } } stateroomClassPricing { price { currency { code } } stateroomClass { id } } } } } } }
```

The variables:

```json
{"filters": "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI", "sort": {"by": "NIGHTS", "order": "DESC"}, "pagination": {"count": 24, "skip": 0}, "currency": "USD"}
```

- **Headers:** the desktop Chrome 142 `User-Agent`, `Accept: application/json`,
  `Content-Type: application/json` and `Brand: C`. No market header, no cookie.
- **The answer (observed):** `total` 6 and 6 cruises in `NIGHTS` `DESC` order: `EC12D059`
  (2028-01-17), `EC12D058` (2028-01-05), `AT11D098` (2028-01-24), `AT11C026` (2028-01-03),
  `AT10D099` (2028-01-14) and `EC09D138` (2028-01-29), one sailing each, every currency `USD`. Every
  field asked for was accepted, including `sailings { itinerary { days } }`.
- **Requests 6, 7 and 8 used a lighter query of ours:** `total`, each cruise's `id` and itinerary
  `code`, and each sailing's `id` and `startDate`, with request 8 also asking each sailing's
  `stateroomClassPricing` currency. They used the same `filters` and `sort` as request 5, and the
  `pagination` the table below states.

## The requests made

Each was made once, from the host (zone EST) with curl 8.18.0, one at a time, with `--compressed`,
no redirect followed, no retry, no cookie sent or kept, `--max-time 20`, the `celebrity` crate's
desktop Chrome 142 `User-Agent` and `Brand: C`, and `AWS_EC2_METADATA_DISABLED=true`. Every
response was HTTP/2. Body sizes are compressed (curl's download size) over decompressed (the saved
file's bytes). The times are the researcher's log of each request. Each response's `date` header
agrees to the second for requests 3 to 8; it reads 08:27:26 UTC for request 1 and 08:27:48 UTC for
request 2, 1 and 2 seconds after the logged times.

| # | Time (EST) | Time (UTC) | Request | Status | `server` | Body bytes | Cookie names set |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 3:27am | 2026-11-30T08:27:25Z | POST `/cruises/graph`, introspection | **500** | `istio-envoy` | 95 / 95 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz` |
| 2 | 3:27am | 2026-11-30T08:27:46Z | GET Terry's example search, `/cruises?search=nights:9~11,gte12\|startDate:2028-01-01~2028-01-31\|visiting:CARI&sort=…&country=USA&currency=USD` | 200 | `istio-envoy` | 130,612 / 1,825,132 | `rcgCohorts`, `rwd_id`, `wuc`, `lang`, `wul`, `bgv`, `AKA_A2`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_s`, `bm_so`, `bm_sz` |
| 3 | 3:28am | 2026-11-30T08:28:41Z | GET `/cruises/assets/_next/static/chunks/3218-eeb9a28b484dc4ad.js` | 200 | `istio-envoy` | 72,975 / 239,633 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD` |
| 4 | 3:29am | 2026-11-30T08:29:09Z | GET `/cruises/assets/_next/static/chunks/4062-17addc4d6c00226d.js` | 200 | `istio-envoy` | 41,144 / 141,184 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD` |
| 5 | 3:30am | 2026-11-30T08:30:20Z | POST `/cruises/graph`, the fixture query, `count: 24, skip: 0` | 200 | `istio-envoy` | 1,577 / 30,151 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz` |
| 6 | 3:31am | 2026-11-30T08:31:05Z | POST `/cruises/graph`, light query, `count: 4, skip: 4` | 200 | `istio-envoy` | 177 / 352 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz` |
| 7 | 3:31am | 2026-11-30T08:31:15Z | POST `/cruises/graph`, light query, `count: 24, skip: 24` | 200 | `istio-envoy` | 59 / 63 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz` |
| 8 | 3:31am | 2026-11-30T08:31:42Z | POST `/cruises/graph`, light query with pricing, `count: 24, skip: 0`, with the `Country`, `Currency`, `Language` and `Office` headers | 200 | `istio-envoy` | 381 / 3,674 | `bgv`, `akacd_PRC-CEL-CRUISE-SEARCH-PRD`, `_abck`, `bm_sz` |

| Kind | Made | Cap |
| --- | --- | --- |
| GET | 3 (requests 2, 3 and 4) | At most 3 |
| POST | 5 (requests 1, 5, 6, 7 and 8) | At most 5 |
| Total | 8 | At most 8 |

- **Headers on the GETs:** `Accept: text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8`,
  `Accept-Language: en-US,en;q=0.9` and `Upgrade-Insecure-Requests: 1` on request 2;
  `Accept: */*` and `Accept-Language: en-US,en;q=0.9` on requests 3 and 4. `Brand: C` was sent on
  all three, which [`celebrity-market.md`](celebrity-market.md)'s GETs did not send; it made no
  visible difference to the page. **On the POSTs:** `Accept: application/json` and
  `Content-Type: application/json`, with the market headers on request 8 only.
- **Request 2 (observed):** the page's script is still `page-3386afb275be454d.js`, as on 2026-11-29,
  and its shared scripts are `4172-0dbf8be758120ea8.js` (read on 2026-11-29, none of the three
  things sought), `3218-eeb9a28b484dc4ad.js`, `8170-9e3899dbd47005e4.js` and
  `4062-17addc4d6c00226d.js`. Every client component in its flight data lists the same five, so the
  flight data does not say which holds what. The page's dictionary entries show that the results
  carry each day's port and times: `portsDrawer.dayLabel` "Day {dayNumber}", `portsDrawer.arrivesAt`,
  `departsAt`, `docked` and `tendered`, and `itineraryCard.atSeaLabel` "At Sea".
- **Request 3 (observed):** a vendor script (Adobe's React Aria) and no app code: none of
  `cruiseSearch`, `/graph`, `headers`, `countryCode`, `currencyCode`, `arrivalTime` or
  `pagination`. A miss, chosen without a signal between the three unread scripts.
- **Request 4 (observed):** the search app's own shared code: the `/graph` client, the header
  builder and the site's `cruiseSearch` queries (`CruisesFilterOptions`, `CruisesFilterFacets` and
  `CruisesSearchResults`). It was chosen over `8170` on a weak signal (inferred: webpack lists the
  last split script last). Its `last-modified` was 2026-10-16.
- **Nothing from the page or the scripts is committed**, as in `celebrity-market.md`. The page also
  carries a third party's public client key in its market context; its value is not recorded.

## What is left open

- **Whether two sailings of one cruise can have different days.** Not observed: every cruise here
  had one sailing. The site's text says times may vary by sail date.
- **Whether `sailings` holds only the sailings inside the search's date window**, or every sailing
  of the cruise. Not observed.
- **Whether `total` counts cruises when a cruise has several sailings.** By the site's code it
  does (inferred); no such search was observed.
- **What a search with no results returns on its first page.** Not observed. A page past the end
  returns `total` 0 and `cruises: []`, so `total` 0 alone does not show that Celebrity said the
  search is empty (D9).
- **Whether the market headers change anything.** They were accepted with a 200 and the same `USD`
  answer; a request for another market was not made.
- **Whether the times are always the port's local time.** Inferred from D5's Oranjestad line and the
  page's zone-less rendering; no zone is stated anywhere.
- **Whether other `MULTI_PORT` days, or other kinds of day, exist.** Only one was seen, in 6
  sailings. D59 settles how the record holds a day with several stops.
- **The site's `filters` string** is passed through its own normaliser, with a flag
  `enable-default-voyage-type`, before it is sent; what it adds to Terry's string, if anything, was
  not read. Terry's string as given worked (observed, requests 5 to 8).
- **Field names beyond the site's own queries.** Introspection is off, so they are not known;
  whether a validation error is masked the same way was not tried.
- **Whether the times of the ports other than D5's are right.** E0.3-T03-S01's one GET of D5's
  itinerary page is the check.
