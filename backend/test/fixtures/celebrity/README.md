# Celebrity probe fixtures

RFC 2119 keywords; the capitals are load-bearing.

These are the responses `backend/test/probe-celebrity.test.ts` feeds the Celebrity probe, so that no
test reaches the network. **A fixture MUST NOT hold a cookie, token or key value**, and
`.prettierignore` leaves this folder alone because the bytes are the point.

## Recorded

| File | What it is |
| --- | --- |
| `recorded-graph-response.json` | The body of one real response from Celebrity's search API (D24) |

- **When and from where:** one `POST https://www.celebritycruises.com/cruises/graph` made at
  2026-11-29T16:01:01Z (11:01am EST) from ItineraryWatch's agentspace host (AWS us-east-2), by the
  E0.1-T02 dev lead with `curl`, with a desktop Chrome `User-Agent` and `Brand: C`. The request body
  was `{"query": "query ProbeSearch(...) { cruiseSearch(filters: ..., pagination: ...) { ... } }",
  "variables": {"filters": "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
  "pagination": {"count": 24, "skip": 0}}}`, Terry's example search (README.md, D2).
- **The response:** HTTP 200, `content-type: application/json; charset=utf-8`, `server:
  istio-envoy`. Those three are the only headers the tests use.
- **What it holds:** 6 cruises and `total` 6, Celebrity Eclipse (`EC`) 3 and Celebrity Ascent (`AT`)
  3, each with its itinerary name, code, `sailingNights`, ship code and one sailing's `sailDate`,
  `startDate` and `endDate`. Its Celebrity Eclipse `EC12D059` sailing starts on 2028-01-17, D5's
  example.
- **The query has changed since:** the probe's query no longer asks for `id`, `sailDate` or
  `endDate`, which it does not report. The recorded response still holds them, so it is a superset
  of what the probe's query gets, and the probe MUST ignore fields it does not ask for.
- **Trimming:** none. The file is the response body byte for byte (checked with `cmp`), and holds no
  secret: a search of it for `key`, `token`, `cookie`, `secret`, `auth` and `bearer` finds nothing.
- **Ship names:** the response carries ship codes only. The tests expect "Celebrity Eclipse" for
  `EC` and "Celebrity Ascent" for `AT`, the labels the Celebrity search page gave those codes in
  `docs/research/celebrity-search.md`.

## Constructed

**Constructed from the research's description** (`docs/research/celebrity-search.md`), not
recorded. Their status and headers are set in the test.

| File | Stands for |
| --- | --- |
| `constructed-akamai-access-denied.html` | Akamai's 403 "Access Denied" page (`server: AkamaiGHost`) |
| `constructed-under-maintenance.html` | The 200 "Under Maintenance" page (`server: AkamaiNetStorage`) |
| `constructed-server-error.html` | A 500 page |

`backend/test/probe-celebrity-browser.test.ts` uses the recorded response, and the maintenance page
for its title, as the body of a response a browser captured. Every other variant the tests use (a
sailing outside the filter, a Royal Caribbean looking response, a short page, an empty result, an
`errors` array and so on) is built in the test from the recorded response by changing one thing, and
is named `constructed` there.
