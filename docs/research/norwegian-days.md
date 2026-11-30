# Norwegian's itinerary days: where a sailing's days are, and what the cache and the market allow

RFC 2119 keywords; the capitals are load-bearing.

**Status:** the E0.5-T01-S01 researcher's check on 2026-11-30, from ItineraryWatch's agentspace
host (AWS us-east-2), from 2026-11-30 7:51pm UTC to 7:54pm UTC, within the story's budget of **at
most 10 live requests: at most 4 GETs of Norwegian's public pages and scripts, and at most 6 to its
API**. **8 of the 10 were made**: 2 of the 4 page or script GETs, and 6 of the 6 API requests. It
answers, for D5, D9, D57 and D59, where each Norwegian sailing's days are, and, for D50 and D61's
sake, whether a plain request can get a fresh answer from Akamai's cache. It builds on
[`norwegian-search.md`](norwegian-search.md) and is bound by the clean room in
[AGENTS.md](../../AGENTS.md). It makes no design call: where the record would need one, it says
"the architect's call" and stops.

**Marking.** **Observed** means seen in a response during this check. **Inferred** means reasoned
from what was observed, and may be wrong. **Not observed** means this check did not see it. Every
time is UTC unless it says otherwise. No cookie value, token, account id or host address is
recorded here. The raw bodies were kept outside the repository only until the turn's cleanup, and
are not kept; the recording in the repository is the trimmed one,
[`recorded-2026-11-30-*`](../../fixtures/norwegian/README.md) in `fixtures/norwegian/`.

## The short answer

- **The days are in a third call (observed):** `GET /api/vacations/events/{itineraryCode}/package/{packageId}`,
  which Norwegian's "Ports" drawer makes. Its `events[]` holds, for each day, each port's `ARRIVAL`
  and `DEPARTURE` with its own date and time, and a day at sea as one `AT_SEA` event. **The search
  and the sailings call hold no times and no ports' names for the days**: the sailings call holds
  only `sailingEventSequence`, a compressed list of codes.
- **A time is `YYYY-MM-DDTHH:MM`, with no seconds, no offset and no zone (observed).** It is the
  local time of day in port as Norwegian lists it (inferred). A day at sea has a `00:00` that is a
  placeholder, not a time (observed on all 3 days at sea).
- **A port's arrival is absent on the first day and its departure absent on the last (observed).**
  The first day holds a single `DEPARTURE`, and the last day a single `ARRIVAL`.
- **`sailingEventSequence` is the events list, run-length encoded (observed on 2 sailings):** each
  event's `portCode`, or `ATSEA` for an `AT_SEA` event, followed by how many consecutive events
  carry that code when it is more than 1.
- **Whether `dates` limits a sailings call to the month is not settled**: both itineraries asked
  have one sailing in all, so with and without `dates` gave the same sailing.
- **The market is on the response headers, not in the bodies (observed):** `x-nclh-country: us` on
  every `www.ncl.com` response, and `currencyCode: "USD"` on every sailings row and every
  itinerary. The events body states no market.
- **No request header forced a fresh copy from Akamai (observed).** Every request sent
  `Cache-Control: no-cache`, and request 7 added `Pragma: no-cache` and Akamai's debug pragmas;
  requests 1, 6, 7 and 8 were still `HIT`. Requests 2, 3 and 5 came back `REVALIDATE`, which went to
  Norwegian's origin and is read as fresh (inferred), when the edge chose to refresh, not because of
  a header. **How old a `HIT` can be cannot be bounded in hours from these responses**, which state
  no age or lifetime. The limit is written down below.
- **Durations equal nights, and each of the 3 sailings checked departs in January 2028 (observed).**
  One of them returns in February.

## Where the days are

**Source:** the site's own script, `ncl-vacations-app` (request 4, observed), and Norwegian's
answers to requests 5 and 1 to 3. The script's itinerary client has two calls, with `baseUrl`
`/api/vacations`: `getItinerarySailings`, which is `GET /sailings/{itineraryCode}` with the
search's pricing-grid parameters, and `getItineraryDetail`, which is
`GET /events/{itineraryCode}/package/{packageId}` and takes no query. The drawer component calls
`getItineraryDetail(itineraryCode, packageId)`, keeps the events that are not a `DEPARTURE` unless
the event is the embarkation, sorts them by `cruisingDay`, and draws "Day: N" with the event's
`title`, or "At Sea (Cruising)" for `AT_SEA`. It badges `isTender` ("Tender Port"), `AT_SEA`,
`LAND_TOUR` ("Land Tour") and `SCENIC` ("Scenic View"), and has an "Overnight" label. **The
drawer shows no times; the response holds them** (observed).

| What | Field, as a path from the events response | Seen as | Mark |
| --- | --- | --- | --- |
| The itinerary's code | `itineraryCode` | `JOY9MIANASCBRORJWILFMHMIA` | Observed |
| The package | `packageId` | `"27216624"`, a string, as in the search | Observed |
| The itinerary's title and ship | `itineraryDetails.title`, `.ship{code,title}` | `Norwegian Joy` | Observed |
| The itinerary's nights | `itineraryDetails.duration{itinerary,cruising}` | `{itinerary: 9, cruising: 9}` | Observed |
| The days, as events | `events[]` | 15 events for 10 days | Observed |
| An event's place in the list | `events[].eventOrder` | `1` to `15`, contiguous | Observed |
| An event's date and time | `events[].date` | `2028-02-01T07:00` | Observed |
| An event's day | `events[].cruisingDay` | `1` to `10`, contiguous | Observed |
| Another day count | `events[].relativeCalendarDay` | Equal to `cruisingDay` on all 15 | Observed |
| What the event is | `events[].event` | `DEPARTURE`, `ARRIVAL` or `AT_SEA` | Observed |
| The stop's name | `events[].title` | `Nassau, Bahamas`; **absent on an `AT_SEA` event** | Observed |
| The stop's code | `events[].portCode` | `NAS`; `""` on an `AT_SEA` event | Observed |
| Marketing text | `events[].description`, `.portTag`, `.images` | A port's text, repeated on its arrival and departure; `"AT SEA"` and `""` on a day at sea | Observed |
| The ends of the cruise | `events[].isEmbarkation`, `.isDisembarkation` | `true` on the first `DEPARTURE` and the last `ARRIVAL` only | Observed |
| A tender | `events[].isTender` | `false` on all 15 | Observed |
| A date-line crossing | `events[].isIdlCrossing` | `false` on all 15 | Observed |
| The event types the app knows | The script's `PORT`, `SCENIC`, `LAND_TOUR`, `AT_SEA`, `DEPARTURE`, `ARRIVAL` | Only the last three are in the response | Observed in the script; `PORT`, `SCENIC` and `LAND_TOUR` not seen in a response |

**Correction to the researcher's notes:** an `AT_SEA` event has no `title` key at all, not
`title: null` (observed: the 3 events lack the key, and the other 12 have it). Its `portCode` and
`portTag` are empty strings.

### How a day is built from the events

- **A day is `cruisingDay` (observed):** 1 to nights plus 1, so 10 days for the 9 nights. A day's
  events are in `eventOrder`.
- **A port is an `ARRIVAL` and a `DEPARTURE` with the same `portCode` on one `cruisingDay`
  (observed on 5 ports):** the arrival time is the `ARRIVAL`'s `date`, and the departure time the
  `DEPARTURE`'s.
- **The first day is a single `DEPARTURE` with `isEmbarkation: true` (observed)**, so its arrival
  is absent. **The last day is a single `ARRIVAL` with `isDisembarkation: true` (observed)**, so its
  departure is absent. Neither is a time Norwegian lists as `null`: the event does not exist.
- **A day at sea is one `AT_SEA` event (observed)**, with `description: "AT SEA"`, no `title`, an
  empty `portCode` and no images, and a `date` at `T00:00`. **That `00:00` is a placeholder,
  not a time.** It is not a time of day Norwegian lists, since every real time here
  falls between `07:00` and `20:00` (inferred).
- **A date is the event's own (observed).** Each event's `date` carries its calendar date, so, unlike
  Celebrity's days, a day's date is listed, not computed from the sailing's start date. On the
  captured sailing, day `n` falls on the departure date plus `n - 1` days (observed on all 10 days).
- **A time has no zone (observed).** It is the local time of day in port as Norwegian lists it
  (inferred): Miami's departure is 4:00pm and every arrival falls between 7:00am and 11:00am. The
  API does not say whether a time is the port's or the ship's (not observed). D57 keeps such a time
  as listed, with no zone.
- **A day with several stops (D59) is possible and not observed.** In the one events response each
  day holds one port's pair or one `AT_SEA`. The script knows `SCENIC` and `LAND_TOUR` events and
  an "Overnight" label, so a day can hold a `SCENIC` event beside a port, and an overnight would be
  an `ARRIVAL` on one day and its `DEPARTURE` on the next (inferred). **No scenic cruising, land
  tour, tender or overnight is in the captured response.**

### The captured sailing, day by day, in D59's terms

**Norwegian Joy, itinerary `JOY9MIANASCBRORJWILFMHMIA`, `packageId` 27216624, sailing `sailId`
63721, 2028-01-31 to 2028-02-09** (request 5, the events; request 2, the sailing). Every day holds
one stop, so each day's list has one entry. No day holds scenic cruising or several stops.

| Day | Date | Stops in order (D59) | Arrives | Departs | Events (`eventOrder`) |
| --- | --- | --- | --- | --- | --- |
| 1 | 2028-01-31 | Port: Miami, Florida (`MIA`), the embarkation | Absent | 4:00pm | 1 `DEPARTURE` |
| 2 | 2028-02-01 | Port: Nassau, Bahamas (`NAS`) | 7:00am | 3:00pm | 2 `ARRIVAL`, 3 `DEPARTURE` |
| 3 | 2028-02-02 | A day at sea, the day's only stop | Not applicable | Not applicable | 4 `AT_SEA` |
| 4 | 2028-02-03 | Port: Cabo Rojo, Dominican Republic (`CBR`) | 9:00am | 4:00pm | 5, 6 |
| 5 | 2028-02-04 | Port: Oranjestad, Aruba (`ORJ`) | 11:00am | 8:00pm | 7, 8 |
| 6 | 2028-02-05 | Port: Willemstad, Curaçao (`WIL`) | 7:00am | 7:00pm | 9, 10 |
| 7 | 2028-02-06 | A day at sea, the day's only stop | Not applicable | Not applicable | 11 `AT_SEA` |
| 8 | 2028-02-07 | Port: Falmouth, Jamaica (`FMH`) | 7:00am | 3:00pm | 12, 13 |
| 9 | 2028-02-08 | A day at sea, the day's only stop | Not applicable | Not applicable | 14 `AT_SEA` |
| 10 | 2028-02-09 | Port: Miami, Florida (`MIA`), the disembarkation | 7:00am | Absent | 15 `ARRIVAL` |

- **Observed:** all 10 rows, from the events' `date`, `cruisingDay`, `event`, `title` and
  `portCode`. Of the 10 days, 5 are ports with both times, 1 is a port with a departure only (day 1),
  1 is a port with an arrival only (day 10), and 3 are days at sea.
- **Port names are Norwegian's own spelling, with accents (observed):** `Willemstad, Curaçao`, each
  as "`<city>, <region or country>`". The `title` includes the region, unlike Celebrity's separate
  `name` and `region`.
- **The days against the itinerary's ports (observed):** `itineraryDetails.portsOfCall` lists
  `FMH`, `NAS`, `CBR`, `WIL` and `ORJ`, the 5 ports of call in no visiting order, with Miami as the
  embarkation and disembarkation port. The events give the order.
- **The port codes are Norwegian's own three letters** (`MIA`, `NAS`, `CBR`, `ORJ`, `WIL`, `FMH`),
  the same in `portCode`, `embarkationPort.code` and `sailingEventSequence`.
- **Not checked against Norwegian's page:** the days' times were not compared with the itinerary
  page, which is E0.5-T04-S01's check (at most 2 GETs).

## How `sailingEventSequence` maps to days

**The answer: it is the events list, run-length encoded. It is not one entry per day (observed).**

- **The encoding (observed on request 5's events against request 2's string):** for each event in
  `eventOrder`, take its `portCode`, or `ATSEA` for an `AT_SEA` event, and write the code once for a
  run of events with the same code, followed by the run's length when it is more than 1. Building
  that string from the 15 events gives `MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA`, which is equal to
  the `sailingEventSequence` of every row of request 2 (checked in the researcher's session, and
  again when this record was written).
- **A port with two events reads as `XXX2`:** its arrival and its departure. The embarkation and the
  disembarkation read as the bare code, since each has one event. Two sea days in a row would read as
  `ATSEA2`, and three as `ATSEA3`.
- **A second sailing, from the same call with no `dates`, decoded (request 8, not checked against an
  events call):** Norwegian Pearl, `PEARL12PHLPHISLUBGIANUSJUPOPPHL`, `sailId` 61908, 2028-01-15 to
  2028-01-27, `PHLATSEA3PHI2SLU2BGI2ANU2SJU2POP2ATSEA2PHL` reads as day 1 Philadelphia, days 2 to 4
  at sea, days 5 to 10 in Philipsburg, Castries, Bridgetown, St. John's, San Juan and Puerto Plata,
  days 11 and 12 at sea, and day 13 Philadelphia: 13 days for 12 nights. **That layout is
  inferred from the string, not observed in an events response.**
- **The string alone cannot carry a sailing's days (inferred).** It has no times, no names and no
  dates, and `XXX2` reads the same for a port visited for a day and for an overnight, which would be
  an arrival on one day and a departure on the next. It could serve as a check that the events
  belong to the sailing.
- **The sailings call is per sailing (observed):** `pricingStateRooms[]` holds one row for each
  `sailId` and stateroom type (6 rows for each sailing, one per type), and every row of one
  `sailId` carries the same `sailingEventSequence`, `packageId` and dates.
- **The events call is per itinerary code and `packageId` (observed), and holds one sailing's
  dates**: request 5's events run from `2028-01-31T16:00` to `2028-02-09T07:00`, which are the dates
  of `sailId` 63721. The call takes no `sailId`.
- **One itinerary, one `packageId`, one sailing, in every case seen (observed on 3):** the search's
  `packageId` equals the sailing rows' `packageId` (27216624 for Joy, 25389799 for Pearl), and the
  sailings call with no `dates` returned exactly one `sailId` for each itinerary asked (requests 6
  and 8). v0.1's Gem had one too ([`norwegian-search.md`](norwegian-search.md)).
- **Whether `packageId` is one per itinerary or one per sailing is not settled.** The search
  lists one `packageId` for each itinerary (13 of 13, request 1, observed), and the sailings call
  carries a `packageId` on every sailing row (requests 2 and 8, observed), where it could differ
  between two sailings of one itinerary. In every case seen, an itinerary had one sailing, and its rows'
  `packageId` equalled the search's (observed on 3). **So one events call for each itinerary held in
  every case seen.** If `packageId` is per sailing, a read needs one events call for each sailing,
  not each itinerary, and the bound of 49 requests below does not hold (inferred).
- **Whether two sailings of one itinerary can differ is not observed.** No itinerary with two
  sailings was found. If one itinerary ever lists two `sailId`s under one `packageId`, the events
  call could give only one set of dated days (inferred). A reader could check that the events' first
  and last dates are the sailing's `sailStartDate` and `sailEndDate`, and that the events encode to
  the sailing's `sailingEventSequence`; whether the adapter does, and fails the read otherwise, is
  the architect's call.

## Whether `dates` limits a sailings call to the search's month

**The answer: not settled, because both itineraries asked have one sailing in all (observed).**

- **Request 6, with no `dates`, returned a body byte-identical to request 2's, with `dates=Jan-2028`
  (observed):** SHA-256 prefix `7e6115d4b30e4bbe` for both, and one sailing, 63721. Request 7, with
  `dates` and a `Pragma`, returned the same bytes again.
- **Request 8, Norwegian Pearl with no `dates`, returned one sailing, 61908, 2028-01-15 to
  2028-01-27 (observed)**, the same sailing as v0.1's recorded `dates=Jan-2028` call
  (`fixtures/norwegian/recorded-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json`).
- **Request 2's sailing returns in February (observed):** it departs on 2028-01-31 and ends on
  2028-02-09, and the `dates=Jan-2028` call still listed it. So the month filter does not need the
  return date in the month. **Inferred:** `dates` filters on the departure date.
- **What this leaves open:** whether `dates` drops a sailing of another month. No itinerary
  with a sailing outside the search's month was asked. Carrying `dates`, as D86 says, did no harm in
  any case seen.
- **So, from what was seen, `dates` was not shown to keep out a sailing of another month
  (inferred).** D86 already says that a read holding a sailing outside the search's months fails
  as not the search; this record adds only that `dates` was not seen doing that check.

## The market on a sailings response

**The answer: the market is on the response's header, and the body states only a currency
(observed).**

- **Header:** `x-nclh-country: us` on every `www.ncl.com` response: the search, all 4 sailings calls,
  the events call and the page. Every one also carried `x-nclh-language: en`.
- **Body, the sailings calls:** every `pricingStateRooms[]` row has `currencyCode: "USD"` (12 of 12
  rows: 6 in request 2 and 6 in request 8). A `jq` sweep of every path for
  `country|currenc|market|locale|lang|region` found only `currencyCode`. A sailings body holds no
  country, market, locale or region field.
- **Body, the events call:** no currency and no market field (observed). Its market is only the
  header.
- **Body, the search (request 1):** `currencyCode: "USD"` on all 13 itineraries.
- **How the site's own app states the market (request 4, observed in the script):** its HTTP
  client's one request interceptor, `registerLocaleInterceptor`, prefixes the page's locale path
  (such as `/uk/en`) to every API path; on the US site there is no prefix. It adds no market
  header or parameter. Every request here carried `Cookie: ak_country=USA`, as v0.2's reader does
  (D33), and no other cookie.
- **A read can therefore check `x-nclh-country` on the sailings and the events calls, and `USD` on
  every sailings row and itinerary** (inferred from where the market is). Which of them the adapter
  checks is the architect's call.

## Whether a plain request can get a fresh answer from Akamai's cache

**The answer: no request header tried forced a fresh copy; the edge refreshed a copy only when it
chose to, and the site's own app sends nothing that would (observed, except where marked inferred
below).**

- **`Cache-Control: no-cache` is ignored.** Every request sent it. Requests 1, 6, 7 and 8 came back
  `HIT`; requests 2, 3 and 5 came back `REVALIDATE`. Request 7 sent it to request 2's URL 2 minutes
  15 seconds after request 2 and got `HIT`, so the header did not cause request 2's refresh
  (inferred). Celebrity honours it (D61); Norwegian does not, as far as this check shows.
- **`Pragma: no-cache` is ignored.** Request 7 sent it, with `Cache-Control: no-cache`, to the URL
  request 2 had fetched 2 minutes 15 seconds earlier, and came back `HIT` with `edge; dur=1` and no
  `origin` entry.
- **Akamai's debug pragmas are not honoured.** Request 7 also sent `akamai-x-cache-on`,
  `akamai-x-cache-remote-on`, `akamai-x-check-cacheable`, `akamai-x-get-cache-key` and
  `akamai-x-get-true-cache-key`, and got no `x-cache`, `x-check-cacheable` or `x-cache-key` header.
  So the TTL and the cache key cannot be read.
- **No response states its age or lifetime.** No `www.ncl.com` response carried `age`,
  `cache-control`, `expires`, `etag`, `last-modified` or `x-cache`. Only the script on `cdn.ncl.com`
  (request 4) did, with `cache-control: max-age=79175`; it is Norwegian's static host, not the API.
  **So how old a copy served `HIT` can be cannot be bounded in hours from these responses.**
- **What `REVALIDATE` means here (inferred):** requests 2, 3 and 5 were `REVALIDATE`, and each carried
  `server-timing: origin; dur=...` (129, 62 and 51 ms), so the edge went to Norwegian's origin for
  them. A `HIT` carries no origin time, or `origin; dur=0` (request 8). **Inference:** `REVALIDATE`
  is the edge refreshing an expired copy, and its answer is fresh.
- **Request 7's `HIT` was request 2's copy (inferred):** both carry the same
  `x-envoy-upstream-service-time`, 108, the origin's own time stored with the copy. **Request 6's
  `HIT` was a different copy** (that header was 65), so the cache key includes the query string, and
  someone else had asked for the no-`dates` URL before.
- **The no-`dates` URLs were already cached when asked:** requests 6 and 8 were `HIT` on a URL
  this check had not asked before (observed), so something else had asked for them (inferred).
- **Norwegian's own app adds no cache-busting parameter (observed in the script):** the sailings
  call carries only the search's pricing-grid filters (`dates`, `guests`), and the events and
  search calls their own. The only `cache=` parameter in the script is on a signed-in user's account
  POST.
- **Not tried:** a parameter of ItineraryWatch's own that makes a new cache key, such as a
  timestamp, which would probably be a `MISS` since the key includes the query string (inferred). It
  is not a parameter Norwegian uses, and whether to send one is the architect's call.
- **The limit this leaves:** a read can be served a copy as old as Akamai's TTL for that URL, which
  is not visible, so its age cannot be bounded in hours. Observed copies: a copy served `HIT` 2
  minutes 15 seconds after it was stored (this check); v0.2's runs 2 to 4 saw `HIT` on the same
  calls 10.5 and 21 minutes apart
  ([`../runs/v0.2-probe.md`](../runs/v0.2-probe.md)); v0.3's runs saw `REVALIDATE` and then `HIT` 3
  minutes later ([`../runs/v0.3-celebrity.md`](../runs/v0.3-celebrity.md)). The epic already
  records `cdn-cache` in failures' details; `x-envoy-upstream-service-time` would also tell two
  copies apart (inferred). What a read records is the architect's call.

## Durations against nights, and departure dates against the month

| Itinerary | `duration.days` | Sailing | `sailStartDate` to `sailEndDate` | Nights | Departs in January 2028 | From |
| --- | --- | --- | --- | --- | --- | --- |
| `JOY9MIANASCBRORJWILFMHMIA` | 9 | 63721 | 2028-01-31 to 2028-02-09 | 9 | Yes | Requests 2, 5 and 6 |
| `PEARL12PHLPHISLUBGIANUSJUPOPPHL` | 12 | 61908 | 2028-01-15 to 2028-01-27 | 12 | Yes | Request 8 |
| `GEM9MIANPICBRORJWILFMHMIA` | 9 | 62518 | 2028-01-12 to 2028-01-21 | 9 | Yes | [`norwegian-search.md`](norwegian-search.md), 2026-11-29 |

- **In all three, `duration.days` equals the nights (observed).** Joy's `itineraryDetails.duration`
  is `{itinerary: 9, cruising: 9}`, and Pearl's `{itinerary: 12, cruising: 12}`. The events give 10
  `cruisingDay`s for 9 nights, so the days equal the nights plus 1.
- **Each departs in January 2028, and Joy returns in February (observed).** So a check on the
  month by the return date would refuse Joy, which Norwegian lists for January; D86's check is by
  the departure date, `sailStartDate`.
- **The dates in a sailings row carry a `T00:00` placeholder (observed):** `2028-01-31T00:00`. The
  sailing's departure time, 4:00pm, is in the events, not in the sailings call.
- **All 13 itineraries' `duration.days` fall in the `9-14` bucket (observed, request 1):** 12, 12,
  12, 12, 12, 11, 11, 10, 10, 10, 10, 9 and 9. **Not checked: the nights of the other 10**, which
  would have needed 10 more sailings calls.
- **The search is unchanged since v0.1 in its itineraries (observed):** the 13 itineraries' codes,
  `packageId`s, ships and durations in request 1 equal `fixtures/norwegian/recorded-search.json`'s.
  `total` is 13, `offset` 0, `limit` 24, and the filters echo `CARIBBEAN`, `Jan-2028`, `15` and
  `9-14`, and `duration_desc`.
- **The filters' counts moved in a day (observed):** against v0.1's recording, 2026-11-29, many
  options' `count` values differ, and the `dates` filter no longer offers `Nov-2026` (it started
  there the day before). The itineraries did not change, so the filters' counts are not evidence of
  a change in the search's results (inferred).

## Requests made

**8 of the 10 allowed were made: 2 of the 4 page or script GETs, and 6 of the 6 API requests.**
Each was made once, one at a time, from the host with `curl` 8.18.0 and `--compressed`, with no
redirect followed (`-L` was not used) and no retry. Every request sent
`User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko)
Chrome/142.0.0.0 Safari/537.36`, `Cookie: ak_country=USA` and `Cache-Control: no-cache`. The API
requests sent `Accept: application/json, text/plain, */*`. Request 7 added one `Pragma` header (below).
No other cookie was sent, and no cookie the site set was replayed. Every response was 200.

Sizes are the bytes on the wire (brotli), then the decoded body. Time is the time sent. **Edge and
origin** are Akamai's `server-timing` `edge; dur` and `origin; dur`, in milliseconds, and
**Envoy** is `x-envoy-upstream-service-time`, the origin's own time, in milliseconds, which
Akamai stores with a copy; "None" is a header or entry the response did not carry. **These are
the only times to answer that were measured**: the client's whole time for each request was not
recorded.

| # | Time (UTC) | Kind | Method and URL | Status | `cdn-cache` | Edge | Origin | Envoy | Size |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 2026-11-30 7:51:27pm UTC | API | GET `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0` | 200 | `HIT` | 272 | None | 156 | 15,404 / 120,649 |
| 2 | 2026-11-30 7:51:43pm UTC | API | GET `https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028` | 200 | `REVALIDATE` | 21 | 129 | 108 | 2,489 / 43,972 |
| 3 | 2026-11-30 7:52:04pm UTC | Page | GET `https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc`, with an HTML `Accept` | 200, no redirect | `REVALIDATE` | 137 | 62 | 19 | 18,940 / 115,739 |
| 4 | 2026-11-30 7:52:21pm UTC | Script | GET `https://cdn.ncl.com/packages/wcl/2.4.7/ncl-vacations-app/iife.js`, with `Accept: */*` | 200 | `HIT` | 1 | None | None | 69,938 / 343,552 |
| 5 | 2026-11-30 7:52:55pm UTC | API | GET `https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624` | 200 | `REVALIDATE` | 67 | 51 | 29 | 3,368 / 16,388 |
| 6 | 2026-11-30 7:53:32pm UTC | API | GET `https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA`, with no query | 200 | `HIT` | 1 | None | 65 | 2,489 / 43,972 |
| 7 | 2026-11-30 7:53:58pm UTC | API | GET request 2's URL, adding `Pragma: no-cache, akamai-x-cache-on, akamai-x-cache-remote-on, akamai-x-check-cacheable, akamai-x-get-cache-key, akamai-x-get-true-cache-key` | 200 | `HIT` | 1 | None | 108 | 2,489 / 43,972 |
| 8 | 2026-11-30 7:54:46pm UTC | API | GET `https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHISLUBGIANUSJUPOPPHL`, with no query | 200 | `HIT` | 139 | 0 | 63 | 2,528 / 44,089 |

- **Where each response is recorded:** requests 1, 2, 5 and 8 are the fixtures in
  [`fixtures/norwegian/`](../../fixtures/norwegian/README.md) (the trimmed bodies). Requests 3, 4, 6
  and 7 are not kept: request 6 and 7's bodies equal request 2's byte for byte, and the page and the
  script are not fixtures.
- **The cache headers on each response:** none of the 7 `www.ncl.com` responses, the 6 API
  responses and the page, carried `age`, `cache-control`, `expires`, `x-cache`, `etag` or
  `last-modified`; their only cache evidence is `cdn-cache` and the times above. Only request 4, the
  script, carried any of them.
- **Every `www.ncl.com` response carried `content-type: application/json` (the page `text/html`),
  `server: istio-envoy` and `x-nclh-country: us`.** The script on `cdn.ncl.com` carried
  `content-type: application/x-javascript` and neither of the other two headers.
- **The script's own headers (request 4):** `cache-control: max-age=79175`, an `etag` and
  `last-modified` of 2026-11-24 at 3:46:52pm UTC. Its banner says
  `@norwegian-cruise-line/ncl-vacations-app` 2.4.7, built on 2026-11-24.
- **The saved `.headers` files hold `set-cookie` lines and a tracing context.** They were not
  copied into this record or a fixture, and a fixture's meta is made from an allow list.
- **robots.txt** ([`norwegian-search.md`](norwegian-search.md)) disallows `/etc.clientlibs/` and the
  other prefixes it lists. Request 4 was to `cdn.ncl.com/packages/`, which it does not name, and
  `/api/` is not disallowed.
- **The plan changed once.** The researcher planned the events call only if the sailings body held no
  times. It held none, and the script showed the events call, so request 5 became the events call, and
  the two no-`dates` sailings calls moved down, with the reserve page and script GETs unused.

## What it means for E0.5-T02-S01

**These are findings. The design calls are the architect's.**

- **A read needs a third call for each itinerary.** The days are in the events call, so a read makes
  the search (1), a sailings call for each itinerary (at most 24) and an events call for each
  itinerary (at most 24): **at most 1 + 24 + 24 = 49 requests, not the epic's 25**, if one events
  call serves each itinerary, as it did in every case seen. Whether `packageId` is per itinerary or
  per sailing is not settled (above); if it is per sailing, a read needs one events call for each
  sailing, and the bound is higher. Whether the
  adapter still needs the sailings call, given the search's `packageId` and the events call, is the
  architect's call: the sailings call is where `sailId`, `sailStartDate`, `sailEndDate` and
  `sailingEventSequence` are, and the events call does not carry a `sailId`.
- **The epic's timing does not hold at 49.** The epic sizes a read at 25 requests, each at two
  15-second windows, which is 750 seconds. At 49 requests the same figure is 49 x 30 = 1,470 seconds,
  which is more than the 900 seconds of Lambda's 15 minutes. Whether to size the windows differently,
  split a read or change the design is the architect's call. **Observed times are far shorter**:
  Akamai put the edge at 1 to 272 ms and the origin at 0 to 129 ms for each request (the table in
  "Requests made"). The client's whole time for a request was not measured.
- **The events call needs the itinerary's `code` and `packageId` from the search (observed)**, so the
  search's two fields already kept by the fixtures (`code` and `packageId`) are enough to build it.
- **No request header forced a fresh copy (observed), so a daily check can read a copy of unknown
  age (inferred).** The record of the limit is above. The epic's plan to record `cdn-cache` in
  failures' details stands, and the details could also hold `x-envoy-upstream-service-time`,
  which tells two copies of one URL apart (inferred). Whether a reader sends a cache-busting
  parameter of its own is the architect's call, and was not tried.
- **How an adapter would build a day's stops from the events (D59, D57):**
  - **Group the events by `cruisingDay`**, in `eventOrder`. The days run from 1 to nights plus 1,
    and are contiguous (observed).
  - **A port is an `ARRIVAL` and a `DEPARTURE` with the same `portCode` on one `cruisingDay`:** its
    name is the event's `title`, its arrival time the `ARRIVAL`'s time of day and its departure time
    the `DEPARTURE`'s (observed).
  - **A day at sea is an `AT_SEA` event**, the day's only stop in every case seen, as D59 has it,
    and its `T00:00` is a placeholder, not a time (observed).
  - **The first day has a `DEPARTURE` and no `ARRIVAL`, and the last day an `ARRIVAL` and no
    `DEPARTURE`:** the absent time stays absent, never guessed (D57).
  - **A time is `HH:MM` with no zone**, kept as the local time of day as listed (D57), and shown as
    `4:00pm` in the web UI (D67).
  - **The title of a stop is Norwegian's, such as `Nassau, Bahamas`**, with its region in the same
    string. Whether the adapter splits it is the architect's call.
  - **A `SCENIC` or `LAND_TOUR` event, an `isTender` port or an overnight is not observed**, so how
    the adapter reads them is unknown and is not settled here. D57 says a time the line does not
    list is never guessed; whether a reader that meets an event it does not know fails the read is
    the architect's call (D9).
- **A sailing with no events is a sailing with no days (D9).** The epic already says the adapter MUST
  fail rather than store one. This check did not see an empty events response.
- **The identity of a sailing comes from the search and the sailings call, not the events call
  (observed):** the ship is `itineraries[].ship.title` and `itineraryDetails.ship.title`, the
  departure date is `sailStartDate`, and the events call carries neither a `sailId` nor a sailing
  start date, only the events' dates.
- **A reader can check the events against the sailing (inferred):** the first event's date is the
  sailing's `sailStartDate`'s date, the last event's date is its `sailEndDate`'s date, and the events
  encode to `sailingEventSequence`. All three held on the one sailing with both calls.

## What is unanswered

- **Whether `packageId` is one per itinerary or one per sailing**, and so whether a read needs one
  events call for each itinerary or for each sailing. Every itinerary seen had one sailing.
- **Whether `dates` limits a sailings call to the search's month.** Both itineraries asked have one
  sailing.
- **Whether two sailings of one itinerary can differ**, and what the events call returns then. No
  itinerary with two sailings was seen.
- **What a scenic-cruising, land-tour, tender or overnight day looks like in the events.** None is in
  the one events response; only the app's event types and labels are known.
- **Akamai's TTL for the API, how old a `HIT` can be, and whether any plain request gets a
  `MISS`.** No response stated an age or a lifetime.
- **The nights of 10 of the 13 itineraries** against their `duration.days`.
- **Whether an event's time is the port's local time or the ship's.** The API does not say.
- **Whether the events and the page agree.** The captured sailing's days have not been compared with
  its page on Norwegian's site; E0.5-T04-S01 does that.
- **Whether an empty events response, a `404` or another status is possible** for an itinerary the
  search lists. Each of the 8 requests returned 200.
- **Whether Norwegian's events or sailings calls are stable day to day.** The events were read once.
