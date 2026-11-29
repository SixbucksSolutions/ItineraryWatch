# Celebrity fixtures

RFC 2119 keywords; the capitals are load-bearing.

These are the responses v0.1 recorded or constructed for its Celebrity probe, kept for the
`celebrity` crate (E0.2-T03-S01) to read in its tests, so that no test reaches the network. v0.1's
TypeScript tests that used them were removed with its Worker (E0.2-T02-S03).

- **A fixture MUST NOT hold a cookie, token or key value.**
- **A fixture's bytes MUST NOT change**: each file is kept byte for byte as it was recorded or
  constructed, and no formatter MAY be run over this folder. An edit would make a recorded file
  stop being a recording.

## Recorded

| File | What it is |
|---|---|
| `recorded-graph-response.json` | The body of one real response from Celebrity's search API (D24) |

- **When and from where:** one `POST https://www.celebritycruises.com/cruises/graph` made at
  2026-11-29T16:01:01Z (11:01am EST) from ItineraryWatch's agentspace host (AWS us-east-2), by the
  E0.1-T02 dev lead with `curl`, with a desktop Chrome `User-Agent` and `Brand: C`. The request body
  was `{"query": "query ProbeSearch(...) { cruiseSearch(filters: ..., pagination: ...) { ... } }",
  "variables": {"filters": "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
  "pagination": {"count": 24, "skip": 0}}}`, Terry's example search (README.md, D2).
- **The response:** HTTP 200, `content-type: application/json; charset=utf-8`, `server:
  istio-envoy`. Those three are the only headers v0.1's tests used.
- **What it holds:** 6 cruises and `total` 6, Celebrity Eclipse (`EC`) 3 and Celebrity Ascent (`AT`)
  3, each with its itinerary name, code, `sailingNights`, ship code and one sailing's `sailDate`,
  `startDate` and `endDate`. Its Celebrity Eclipse `EC12D059` sailing starts on 2028-01-17, D5's
  example.
- **The query changed after the recording:** v0.1's probe query no longer asked for `id`, `sailDate`
  or `endDate`, which it did not report. The recorded response still holds them, so it is a superset
  of what a query for the report's fields gets, and the `celebrity` crate MUST ignore fields it does
  not read.
- **Trimming:** none. The file is the response body byte for byte (checked with `cmp` when it was
  recorded), and holds no secret: a search of it for `key`, `token`, `cookie`, `secret`, `auth` and
  `bearer` found nothing. The check before a commit that touches this folder is
  `grep -rniE 'key|token|cookie|secret|auth|bearer' fixtures/celebrity --include='*.json' --include='*.html'`,
  which MUST find nothing (this README names the words, so it is left out).
- **Ship names:** the response carries ship codes only. v0.1's tests expected "Celebrity Eclipse"
  for `EC` and "Celebrity Ascent" for `AT`, the labels the Celebrity search page gave those codes in
  `docs/research/celebrity-search.md`.

## Constructed

**Constructed from the research's description** (`docs/research/celebrity-search.md`), not
recorded. Each holds a body only: a test sets the status and the headers.

| File | Stands for |
|---|---|
| `constructed-akamai-access-denied.html` | Akamai's 403 "Access Denied" page (`server: AkamaiGHost`) |
| `constructed-under-maintenance.html` | The 200 "Under Maintenance" page (`server: AkamaiNetStorage`) |
| `constructed-server-error.html` | A 500 page |

v0.1's browser test used the recorded response, and the maintenance page for its title, as the
body of a response a browser captured; the Rust readers use no browser (D32). Every other variant
v0.1's tests used (a sailing outside the filter, a Royal Caribbean looking response, a short page,
an empty result, an `errors` array and so on) was built in the test from the recorded response by
changing one thing, and was named `constructed` there. The `celebrity` crate MAY build the same
variants in its own tests the same way, and MUST NOT save one into this folder without saying here
that it is constructed.
