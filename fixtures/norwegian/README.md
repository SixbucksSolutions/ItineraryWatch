# Norwegian fixtures

RFC 2119 keywords; the capitals are load-bearing.

These are the responses v0.1 recorded or constructed for its Norwegian probe, and those
E0.5-T01-S01 recorded with the days. Since E0.5-T03-S02 removed v0.2's reader and its tests, only
the `recorded-2026-11-30-...` files are read by a test (the adapter's) or compiled into a binary
(the rehearsal's, below, which also reads the `rehearsal/` folder); v0.1's are kept as records.
v0.1's TypeScript tests that used them were removed with its Worker (E0.2-T02-S03).
No test MAY reach ncl.com or any other cruise line: the crate's tests MUST serve each response
from a fake HTTP client.

**There are two recordings, each its own set of files with its own date:** v0.1's, of 2026-11-29,
whose files are named `recorded-search.json` and the like, and E0.5-T01-S01's, of 2026-11-30,
whose files are named `recorded-2026-11-30-...` and add the days.

**A fixture's bytes MUST NOT change.** Each file is kept byte for byte as it was recorded (and
trimmed) or constructed, and no formatter MAY be run over this folder. v0.1 formatted these files
with Prettier once, when it made them, and that formatting is part of the bytes now.

## Recorded

**Recorded by the E0.1-T02 dev lead on 2026-11-29 at 10:54am EST (15:54Z), from an agentspace host
on AWS us-east-2**, with a plain GET and no cookies. The raw bodies were then trimmed by
`trim-norwegian-fixtures.py` (kept outside the repository, in the session's scratchpad; its text is
reproduced at the end of this file) so that every file here is a subset of what the site sent. The
raw bodies were not kept.

| File | From | What it holds |
| --- | --- | --- |
| `recorded-search.json` | `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0`, 200 | All 13 itineraries, `total` 13, `offset` 0, `limit` 24 |
| `recorded-search.meta.json` | The same response | Its status and 3 headers |
| `recorded-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json` | `https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHISLUBGIANUSJUPOPPHL?dates=Jan-2028`, 200 | 6 rows, all `sailId` 61908 (2028-01-15 to 2028-01-27) |
| `recorded-sailings.meta.json` | The same response | Its status and 3 headers |

**What was cut from the search:**

- Each itinerary keeps `objectId`, `bundleType`, `code`, `packageId`, `title`, `startingLocation`,
  `destinations`, `embarkationPort`, `disembarkationPort`, `ship`, `duration` and `currencyCode`. It
  loses `image`, `captionTitles`, `portsOfCall`, `taxesAndFees`, the prices, `weight` and `deals`.
- `filters` keeps `destinations`, `dates`, `durations` and `sort`, each with `code`, `title` and
  all its `options` (`code`, `title`, `count` where the site sent one, `isSelected`,
  `isAvailable`). It loses the other 13 filters and each kept filter's `config`.
- `total`, `offset`, `limit`, `filterConfig` and `extraParams` are kept; `queryId` is cut.

**What was cut from the sailings:** each row keeps `sailId`, `sailStartDate`, `sailEndDate`,
`stateroomType` and `status`; the top level keeps `itineraryCode`. `itineraryDetails` and every
other row field, prices and offers included, are cut.

**The `.meta.json` files** hold only the status and the headers `content-type`, `server` and
`x-nclh-country`. A script that makes a fixture MUST copy headers from an allow list, and MUST
NOT cut them from a deny list. The recorded headers also carry cookies and a monitoring key, and
**a fixture MUST NOT hold a cookie, token or key value.** The check before a commit is
`grep -rniE 'key|token|cookie|secret' fixtures/norwegian --include='*.json' --include='*.html'`,
which MUST find nothing (this README names the words, so it is left out).

## Recorded on 2026-11-30

**Recorded by the E0.5-T01-S01 researcher on 2026-11-30, from 7:51pm UTC to 7:54pm UTC, from an
agentspace host on AWS us-east-2**, with plain GETs, a desktop Chrome `User-Agent` and
`Cookie: ak_country=USA`, as [docs/research/norwegian-days.md](../../docs/research/norwegian-days.md)
records, with its time for each request. The raw bodies were then trimmed by
`trim-norwegian-days-fixtures.py` (kept outside the repository, in the session's scratchpad; its text
is reproduced at the end of this file) so that every file is a subset of what the site sent. The raw
bodies were not kept. **These files are new; no file of v0.1's recording changed.**

| File | From | What it holds |
| --- | --- | --- |
| `recorded-2026-11-30-search.json` | `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0`, 200 (request 1) | All 13 itineraries, with `code` and `packageId` for the events call, `total` 13, `offset` 0, `limit` 24 |
| `recorded-2026-11-30-search.meta.json` | The same response | Its status and 4 headers |
| `recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.json` | `https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028`, 200 (request 2) | 6 rows, all `sailId` 63721 (2028-01-31 to 2028-02-09), with `packageId` and `sailingEventSequence` |
| `recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.meta.json` | The same response | Its status and 4 headers |
| `recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json` | `https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624`, 200 (request 5) | **The days**: all 15 events of the 10 days of `sailId` 63721, each with every field but `images` |
| `recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.meta.json` | The same response | Its status and 4 headers |
| `recorded-2026-11-30-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json` | `https://www.ncl.com/api/vacations/sailings/PEARL12PHLPHISLUBGIANUSJUPOPPHL`, with no query, 200 (request 8) | 6 rows, all `sailId` 61908 (2028-01-15 to 2028-01-27), whose sequence has `ATSEA3` and `ATSEA2`; **it was asked with no `dates`** |
| `recorded-2026-11-30-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.meta.json` | The same response | Its status and 4 headers |

**What was cut from the search:** the same as v0.1's (above). The itineraries and the four filters
are the same fields, so the file differs from `recorded-search.json` only in the filters' option
counts, which moved in a day, and in the `dates` filter, which no longer offers `Nov-2026`.

**What was cut from the sailings:** each row keeps `sailId`, `packageId`, `sailingEventSequence`,
`sailStartDate`, `sailEndDate`, `stateroomType`, `status` and `currencyCode`. The top level keeps
`itineraryCode` and an `itineraryDetails` of `code`, `title`, `ship` and `duration`. The rest of
`itineraryDetails`, the other row fields, and the prices and offers, are cut. `sailStartDate` and
`sailEndDate` carry a `T00:00` placeholder, as the site sends it.

**What was cut from the events:** the top level keeps `itineraryCode`, `packageId` and an
`itineraryDetails` of `code`, `bundleType`, `title`, `ship`, `duration`, `startingLocation`,
`embarkationPort`, `disembarkationPort`, `portsOfCall` and `destinations`; the itinerary's
`description`, `descriptionHeader`, `heroImage`, `images`, `mapImage` and `weight` are cut. **Every
event keeps every field the site sent except `images`**, so that the days are whole: `eventOrder`,
`date`, `relativeCalendarDay`, `cruisingDay`, `event`, `title`, `description`, `portCode`,
`portTag`, `isTender`, `isEmbarkation`, `isDisembarkation` and `isIdlCrossing`. **An `AT_SEA` event
has no `title`, as the site sent it**, and its `date` ends in the placeholder `T00:00`.

**The `.meta.json` files** hold only the status and the headers `content-type`, `server` and
`x-nclh-country`, and the `cdn-cache` entry of `server-timing`, copied whole as the site sent it
(`cdn-cache; desc=HIT`). The same rule as above holds: a script MUST copy headers from an allow
list. **No field was dropped to pass the secret check**: it found nothing in these files.

## Constructed

**These are made up, not recorded**: the site was not asked for any of them. Each is a recorded
file with a change, or a body the research or the site's behaviour describes.

| File | Made from | The change |
| --- | --- | --- |
| `constructed-search-empty.json` | `recorded-search.json` | `itineraries: []` and `total: 0`, with the filters still echoed, as docs/research/norwegian-search.md observed for an empty search |
| `constructed-search-echo-mismatch.json` | `recorded-search.json` | The selected destination is `ALASKA`, not `CARIBBEAN` |
| `constructed-search-incomplete.json` | `recorded-search.json` | `total` 30, with the 13 itineraries |
| `constructed-search-no-total.json` | `recorded-search.json` | No `total` |
| `constructed-sailings-PEARL12PHLPHIBGISLUANUSJUPOPPHL.json` | The recorded sailings | The second itinerary's code; one sailing, `sailId` 61910, 2028-01-27 to 2028-02-08 |
| `constructed-sailings-DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX.json` | The recorded sailings | The third itinerary's code; two sailings, `sailId` 62001 (2028-01-04 to 2028-01-16) and 62002 (2028-01-16 to 2028-01-28) |
| `constructed-akamai-403.html` | Akamai's "Access Denied" page, from memory of its shape | A block page, served with a 403 |
| `constructed-200-html.html` | None | An HTML page shell with no results, served with a 200 |
| `constructed-500.html` | None | A server error page, served with a 500 |

**The `sailId` values and dates in the constructed sailings are invented**; their itinerary codes
are those the search names.

**v0.1's browser test used these files as the bodies of responses a browser captured, and built two
more bodies in the test itself, with no file** (both were constructed, not recorded, and hold no
cookie, token or key): the recorded search cut to its first 12 itineraries with `total` still 13, as
the page's `limit=12` call answers, and the recorded search with every filter option unselected and
`total` 2635, as the "Featured Itineraries" call answers. The Rust readers use no browser (D32); the
`norwegian` crate MAY build such variants in its own tests, and MUST NOT save one into this folder
without saying here that it is constructed.

## Derived for the rehearsal

**Derived from the recorded files of 2026-11-30, not recorded and not constructed from the
research** (E0.6-T01-S04). The `rehearsal/` folder holds the responses the rehearsal's Norwegian
search is read from (D96, `docs/epics/v0.6.md`), so that the demo shows a watch of both lines with
no request to either. **No file in it is named `recorded-*` or MAY be described as a recording.**
No existing file's bytes changed, and the folder is new.

**The rules above hold for the folder too, but one: a derived file's bytes MAY change, only by
running the script below again, with each hash below updated in the same commit.** No formatter
MAY be run over the folder, and no file in it MAY be edited by hand. The script is run as
`python3 -I derive-norwegian-rehearsal-fixtures.py fixtures/norwegian` from the repository's root,
and it reproduces the files here byte for byte. The script's text is at the end of this file.

| Steps | File | Bytes | SHA-256 |
| --- | --- | --- | --- |
| 1 to 4 | `steps-1-to-4-search.json` | 9937 | `18bad4a16793ccb07691737ee981d44abdf2affcc546a8aee0dfb3eaae366eed` |
| 1 to 4 | `steps-1-to-4-sailings-JOY9MIANASCBRORJWILFMHMIA.json` | 2320 | `0bf6f2fe001ad48a7f4455e77e72e2c360f632a8120ad75e8c9ab2e3945013de` |
| 1 and 2 | `steps-1-and-2-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json` | 13653 | `44d9b1fd7ba41bf53592c3af45c377b138b1619a7d1ac386e18662c96bb7501a` |
| 3 and 4 | `steps-3-and-4-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json` | 13653 | `7803ce586fde99841cbff495c06a737aeaf3dd7323e3373c34eaefc81ac9b1fd` |

**Each file is derived from one recorded file**, and **no `.meta.json` file is derived**: the
rehearsal serves each response with the status and headers of the recorded response it comes
from, which are those of `recorded-2026-11-30-search.meta.json`,
`recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.meta.json` and
`recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.meta.json`. A cache value the
rehearsal's answer shows (`HIT` for the search, `REVALIDATE` for the other two) is therefore the
recorded one.

- **`steps-1-to-4-search.json`**, from `recorded-2026-11-30-search.json`: the search is trimmed
  to one itinerary, **`JOY9MIANASCBRORJWILFMHMIA`** ("9-Day Caribbean Round-Trip Miami: Aruba,
  Jamaica & Domincan Republic", Norwegian Joy), kept exactly as recorded, and its **`total` is
  1**, the one change to a value. Every other field is as recorded: `offset` 0, `limit` 24,
  `filterConfig`, `extraParams` and the four filters, **whose option counts are still those of
  the 13 itineraries**, and whose `sort` filter echoes `duration_desc`, which the rehearsal's
  request does not ask for (the adapter checks a filter's echo only when the URL gives it, so
  this is never read). The other 12 itineraries are cut.
- **`steps-1-to-4-sailings-JOY9MIANASCBRORJWILFMHMIA.json`**, from
  `recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.json`: **a byte copy**, with the same
  sha256. The recorded file already holds only the one sailing, `sailId` 63721 (2028-01-31 to
  2028-02-09), its 6 rows as recorded.
- **`steps-1-and-2-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json`**, from
  `recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json`: **a byte copy**, with
  the same sha256. All 15 events of the 10 days, as recorded.
- **`steps-3-and-4-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json`**, from the same recorded
  file: **one change, to one port's time**. **Oranjestad, Aruba's `DEPARTURE` event
  (`eventOrder` 8) has `date` `2028-02-04T22:00`, not `2028-02-04T20:00`: the ship leaves at
  10:00pm, not 8:00pm** (the line's local time, D57). Its arrival, 11:00am, is the recorded
  one, and no other event, field or byte differs.

**The steps, each of which the rehearsal's tests pin** (`crates/rehearsal-lambda`):

| Step | The search's response | The sailings' | The events' | What the adapter reads, against the step before |
| --- | --- | --- | --- | --- |
| 1 | `steps-1-to-4-search.json` | `steps-1-to-4-sailings-...` | `steps-1-and-2-events-...` | Joy's one sailing, 2028-01-31, 10 days: the baseline |
| 2 | The same | The same | The same | The same sailing: no change |
| 3 | The same | The same | `steps-3-and-4-events-...` | The same sailing with Oranjestad departing 10:00pm, was 8:00pm: one change |
| 4 | The same | The same | The same as step 3's | The same as step 3: no change |

**The rehearsal's Norwegian search is
`https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14`**, the
recorded search's filters, with no `sort`. Its canonical form is
`norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14`, so its id is the SHA-256 of
that text, `2ff0fe2a8d5c7d6911d7be25685ca8c843055344f397d19ad4ea4810d62b2dfe`. **The adapter
makes three requests for it, in this order, and the rehearsal's fetch answers exactly these**:

1. `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&filterConfig=search-filters-configuration&limit=24&offset=0`
2. `https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028`
3. `https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624`

**The secret check above MUST find nothing in the folder**, and it does not: the files hold what
the recorded ones hold, and the one change adds no word it searches for.

## Search URL cases

**`search-urls.json` is constructed, not recorded**: a table of Norwegian search URLs, each with the
canonical form `norwegian:destinations=...&dates=...&durations=...` that `canonical_search` gives it,
or `null` where the reader refuses it, and a reason (E0.5-T01-S02). It holds no response, and **no
cookie, token or key**; the check before a commit above covers it.

- **Two tests run it, one on each side of `cdk synth`'s check of the checker's searches**:
  `crates/norwegian/tests/search_urls.rs` through `canonical_search`, and
  `infra/tests/test_searches.py` through `infra/itinerarywatch_infra/searches.py`, the Python
  mirror of the reader's URL rules, so that the two cannot drift without a test failing.
- **A case marked `"synth": "refused"` is one the reader reads and synth's check refuses**, since
  that check MUST be the stricter of the two (`infra/README.md`, "The checker").
- **A change to the reader's URL rules MUST add its cases here**, and change the Python mirror in
  the same pull request. Unlike the recorded files, this file MAY be edited by hand, and its
  reasons MUST NOT use the words the secret check above searches for.

## The script

**The files here are the reference, and the script is kept as the record of how they were cut.**
Its output was formatted with Prettier afterwards, so a rerun does not reproduce these bytes. A
rerun's output MUST NOT replace a file here. A new recording MUST be new files, with its own date
and its own entry in this file.

```python
"""Trims the recorded Norwegian responses into fixtures/norwegian/ and writes the
constructed ones.

Usage: python3 -I trim-norwegian-fixtures.py <capture-dir> <fixtures-dir>

The capture dir holds ncl.json, ncl.headers, ncl-sail.json and ncl-sail.headers, as recorded on
2026-11-29 at 10:54am EST (15:54Z). Only the headers on the allow list below are copied, so no
cookie, token or key value reaches a fixture.
"""
import copy
import json
import sys
from pathlib import Path

cap, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)

ALLOWED_HEADERS = ["server", "content-type", "x-nclh-country"]
ITINERARY_FIELDS = [
    "objectId", "bundleType", "code", "packageId", "title", "startingLocation", "destinations",
    "embarkationPort", "disembarkationPort", "ship", "duration", "currencyCode",
]
FILTERS = ["destinations", "dates", "durations", "sort"]
OPTION_FIELDS = ["code", "title", "count", "isSelected", "isAvailable"]
ROW_FIELDS = ["sailId", "sailStartDate", "sailEndDate", "stateroomType", "status"]


def write(name, value):
    (out / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def meta(headers_file):
    lines = Path(headers_file).read_text().splitlines()
    status = int(lines[0].split()[1])
    headers = {}
    for line in lines[1:]:
        name, _, value = line.partition(":")
        if name.strip().lower() in ALLOWED_HEADERS:
            headers[name.strip().lower()] = value.strip()
    return {"status": status, "headers": headers}


# The recorded search.
search = json.loads((cap / "ncl.json").read_text())
trimmed = {
    "itineraries": [{k: i[k] for k in ITINERARY_FIELDS} for i in search["itineraries"]],
    "filters": {
        f: {
            "code": search["filters"][f]["code"],
            "title": search["filters"][f]["title"],
            "options": [{k: o[k] for k in OPTION_FIELDS if k in o} for o in search["filters"][f]["options"]],
        }
        for f in FILTERS
    },
    "extraParams": search["extraParams"],
    "filterConfig": search["filterConfig"],
    "total": search["total"],
    "offset": search["offset"],
    "limit": search["limit"],
}
write("recorded-search.json", trimmed)
write("recorded-search.meta.json", meta(cap / "ncl.headers"))

# The recorded sailings.
sail = json.loads((cap / "ncl-sail.json").read_text())
code = sail["itineraryCode"]
rows = [{k: r[k] for k in ROW_FIELDS} for r in sail["pricingStateRooms"]]
write(f"recorded-sailings-{code}.json", {"itineraryCode": code, "pricingStateRooms": rows})
write("recorded-sailings.meta.json", meta(cap / "ncl-sail.headers"))

# Constructed: the empty search, as the research observed it (200, total 0, itineraries [], the
# requested filters marked selected).
empty = copy.deepcopy(trimmed)
empty["itineraries"] = []
empty["total"] = 0
write("constructed-search-empty.json", empty)

# Constructed: the echo does not match; the destination selected is Alaska, not the Caribbean.
mismatch = copy.deepcopy(trimmed)
for o in mismatch["filters"]["destinations"]["options"]:
    o["isSelected"] = o["code"] == "ALASKA"
write("constructed-search-echo-mismatch.json", mismatch)

# Constructed: the site says 30 itineraries and holds 13.
incomplete = copy.deepcopy(trimmed)
incomplete["total"] = 30
write("constructed-search-incomplete.json", incomplete)

# Constructed: no `total`.
no_total = copy.deepcopy(trimmed)
del no_total["total"]
write("constructed-search-no-total.json", no_total)


# Constructed: sailings for the second and third itineraries, made from the recorded rows with
# other sailIds and dates. The third has two sailings.
def sailings(itinerary_code, sailings_made):
    made = []
    for sail_id, start, end in sailings_made:
        for r in rows:
            row = dict(r)
            row["sailId"], row["sailStartDate"], row["sailEndDate"] = sail_id, start, end
            made.append(row)
    return {"itineraryCode": itinerary_code, "pricingStateRooms": made}


second = trimmed["itineraries"][1]["code"]
third = trimmed["itineraries"][2]["code"]
write(
    f"constructed-sailings-{second}.json",
    sailings(second, [("61910", "2028-01-27T00:00", "2028-02-08T00:00")]),
)
write(
    f"constructed-sailings-{third}.json",
    sailings(
        third,
        [("62001", "2028-01-04T00:00", "2028-01-16T00:00"), ("62002", "2028-01-16T00:00", "2028-01-28T00:00")],
    ),
)

# Constructed: HTML bodies.
(out / "constructed-akamai-403.html").write_text(
    "<HTML><HEAD>\n<TITLE>Access Denied</TITLE>\n</HEAD><BODY>\n<H1>Access Denied</H1>\n\n"
    "You don't have permission to access this resource on this server.\n<P>\n"
    "Reference&#32;&#35;18&#46;0&#46;constructed&#46;fixture\n</BODY>\n</HTML>\n"
)
(out / "constructed-200-html.html").write_text(
    "<!doctype html>\n<html><head><title>NCL</title></head>\n"
    "<body><div id=\"app\">A page shell with no search results.</div></body></html>\n"
)
(out / "constructed-500.html").write_text(
    "<!doctype html>\n<html><head><title>Server Error</title></head>\n"
    "<body><h1>Server Error</h1><p>Try again later.</p></body></html>\n"
)
```

## The script for the 2026-11-30 recording

**It is kept as the record of how those files were cut**, and its output was not formatted by
anything else, so a rerun on the same captures reproduces the bytes. A rerun's output MUST NOT
replace a file here, and a new recording MUST be new files with its own date, as above.

```python
"""Trims the Norwegian responses recorded on 2026-11-30 into fixtures/norwegian/.

Usage: python3 -I trim-norwegian-days-fixtures.py <capture-dir> <fixtures-dir>

The capture dir holds a1-search.json, a2-sailings-JOY9-jan.json, a3-events-JOY9-27216624.json and
a6-sailings-PEARL12-nodates.json, each with a .headers file, as recorded on 2026-11-30 from
7:51pm to 7:54pm UTC. Only the headers on the allow list below are copied, so no cookie, token or
key value reaches a fixture. Every file written is new, with "recorded-2026-11-30-" in its name.
"""
import json
import sys
from pathlib import Path

cap, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)

PREFIX = "recorded-2026-11-30-"
ALLOWED_HEADERS = ["server", "content-type", "x-nclh-country"]
# From the server-timing header, only its cdn-cache entry is copied, as the header's own text.
ALLOWED_SERVER_TIMING_ENTRY = "cdn-cache"

ITINERARY_FIELDS = [
    "objectId", "bundleType", "code", "packageId", "title", "startingLocation", "destinations",
    "embarkationPort", "disembarkationPort", "ship", "duration", "currencyCode",
]
FILTERS = ["destinations", "dates", "durations", "sort"]
OPTION_FIELDS = ["code", "title", "count", "isSelected", "isAvailable"]

ROW_FIELDS = [
    "sailId", "packageId", "sailingEventSequence", "sailStartDate", "sailEndDate", "stateroomType",
    "status", "currencyCode",
]
SAILING_DETAIL_FIELDS = ["code", "title", "ship", "duration"]

EVENTS_DETAIL_FIELDS = [
    "code", "bundleType", "title", "ship", "duration", "startingLocation", "embarkationPort",
    "disembarkationPort", "portsOfCall", "destinations",
]
# Every field an event has, but its images. The script stops if an event has a field not named
# here, so that a new field is never dropped unseen.
EVENT_FIELDS = [
    "eventOrder", "date", "relativeCalendarDay", "cruisingDay", "event", "title", "images",
    "description", "portCode", "portTag", "isTender", "isEmbarkation", "isDisembarkation",
    "isIdlCrossing",
]
EVENT_FIELDS_DROPPED = ["images"]


def write(name, value):
    (out / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def meta(headers_file):
    lines = Path(headers_file).read_text().splitlines()
    status = int(lines[0].split()[1])
    headers = {}
    for line in lines[1:]:
        name, _, value = line.partition(":")
        name, value = name.strip().lower(), value.strip()
        if name in ALLOWED_HEADERS:
            headers[name] = value
        elif name == "server-timing" and value.startswith(ALLOWED_SERVER_TIMING_ENTRY + ";"):
            headers[name] = value
    return {"status": status, "headers": headers}


def subset(source, fields):
    return {k: source[k] for k in fields if k in source}


# The search (request 1).
search = json.loads((cap / "a1-search.json").read_text())
write(
    PREFIX + "search.json",
    {
        "itineraries": [{k: i[k] for k in ITINERARY_FIELDS} for i in search["itineraries"]],
        "filters": {
            f: {
                "code": search["filters"][f]["code"],
                "title": search["filters"][f]["title"],
                "options": [
                    {k: o[k] for k in OPTION_FIELDS if k in o} for o in search["filters"][f]["options"]
                ],
            }
            for f in FILTERS
        },
        "extraParams": search["extraParams"],
        "filterConfig": search["filterConfig"],
        "total": search["total"],
        "offset": search["offset"],
        "limit": search["limit"],
    },
)
write(PREFIX + "search.meta.json", meta(cap / "a1-search.headers"))


# Two sailings calls: Joy with dates=Jan-2028 (request 2) and Pearl with no query (request 8).
def sailings(body_file, headers_file):
    sail = json.loads((cap / body_file).read_text())
    code = sail["itineraryCode"]
    write(
        f"{PREFIX}sailings-{code}.json",
        {
            "itineraryCode": code,
            "itineraryDetails": subset(sail["itineraryDetails"], SAILING_DETAIL_FIELDS),
            "pricingStateRooms": [subset(r, ROW_FIELDS) for r in sail["pricingStateRooms"]],
        },
    )
    write(f"{PREFIX}sailings-{code}.meta.json", meta(cap / headers_file))


sailings("a2-sailings-JOY9-jan.json", "a2-sailings-JOY9-jan.headers")
sailings("a6-sailings-PEARL12-nodates.json", "a6-sailings-PEARL12-nodates.headers")

# The events (request 5): the days.
events = json.loads((cap / "a3-events-JOY9-27216624.json").read_text())
code, package_id = events["itineraryCode"], events["packageId"]
kept = []
for event in events["events"]:
    unknown = set(event) - set(EVENT_FIELDS)
    if unknown:
        sys.exit(f"An event has a field this script does not name: {sorted(unknown)}")
    kept.append({k: event[k] for k in EVENT_FIELDS if k in event and k not in EVENT_FIELDS_DROPPED})
write(
    f"{PREFIX}events-{code}-{package_id}.json",
    {
        "itineraryCode": code,
        "packageId": package_id,
        "itineraryDetails": subset(events["itineraryDetails"], EVENTS_DETAIL_FIELDS),
        "events": kept,
    },
)
write(f"{PREFIX}events-{code}-{package_id}.meta.json", meta(cap / "a3-events-JOY9-27216624.headers"))
```

## The script for the rehearsal's derived responses

**It is kept as the record of how the files in `rehearsal/` were made**, and its output was not
formatted by anything else, so a rerun on the recorded files reproduces the bytes. It checks that
the recorded sailings and events are written back unchanged before it uses them, and stops if the
one event it changes is not the one described above. A rerun's output MAY replace the files in
`rehearsal/` only, with the table's hashes updated in the same commit.

```python
"""Derives the Norwegian rehearsal's responses from the recordings of 2026-11-30.

Usage: python3 -I derive-norwegian-rehearsal-fixtures.py <fixtures-norwegian-dir>

Reads the three recorded bodies the rehearsal needs from <fixtures-norwegian-dir>, and writes four
files into <fixtures-norwegian-dir>/rehearsal/. Nothing in the folder it reads from is changed, and
no request is made. Each file is written as the 2026-11-30 trimming script wrote its output
(indent 2, UTF-8 as is, one newline at the end), so a file this script leaves unchanged is
byte for byte the recorded one, which the script checks.
"""
import json
import sys
from pathlib import Path

source = Path(sys.argv[1])
out = source / "rehearsal"
out.mkdir(exist_ok=True)

PREFIX = "recorded-2026-11-30-"
JOY = "JOY9MIANASCBRORJWILFMHMIA"
PACKAGE = "27216624"
SAIL_ID = "63721"
# Step 3's one change: Oranjestad's DEPARTURE event, from 8:00pm to 10:00pm on the same day.
CHANGED_TITLE_START = "Oranjestad"
CHANGED_FROM = "2028-02-04T20:00"
CHANGED_TO = "2028-02-04T22:00"


def read(name):
    return (source / name).read_bytes().decode("utf-8")


def dump(value):
    return json.dumps(value, indent=2, ensure_ascii=False) + "\n"


def write(name, value):
    (out / name).write_text(dump(value), encoding="utf-8")


# The search: the one itinerary, and a total of 1. Everything else is as recorded.
search = json.loads(read(PREFIX + "search.json"))
kept = [i for i in search["itineraries"] if i["code"] == JOY]
if len(kept) != 1:
    sys.exit("The recorded search does not list the one itinerary exactly once")
search["itineraries"] = kept
search["total"] = 1
write("steps-1-to-4-search.json", search)

# The sailings: the recorded file, which holds only sailId 63721, with its rows as recorded.
sailings_text = read(f"{PREFIX}sailings-{JOY}.json")
sailings = json.loads(sailings_text)
if {row["sailId"] for row in sailings["pricingStateRooms"]} != {SAIL_ID}:
    sys.exit("The recorded sailings are not of the one sailId")
if dump(sailings) != sailings_text:
    sys.exit("The recorded sailings do not round-trip byte for byte")
write(f"steps-1-to-4-sailings-{JOY}.json", sailings)

# The events: steps 1 and 2 as recorded; steps 3 and 4 with one port's time changed.
events_text = read(f"{PREFIX}events-{JOY}-{PACKAGE}.json")
events = json.loads(events_text)
if dump(events) != events_text:
    sys.exit("The recorded events do not round-trip byte for byte")
write(f"steps-1-and-2-events-{JOY}-{PACKAGE}.json", events)
matches = [
    e
    for e in events["events"]
    if e["event"] == "DEPARTURE" and e["title"].startswith(CHANGED_TITLE_START)
]
if len(matches) != 1 or matches[0]["date"] != CHANGED_FROM:
    sys.exit("The event to change is not the one recorded")
matches[0]["date"] = CHANGED_TO
write(f"steps-3-and-4-events-{JOY}-{PACKAGE}.json", events)
```
