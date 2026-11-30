# Rehearsal responses

RFC 2119 keywords; the capitals are load-bearing.

These are the four Celebrity `cruiseSearch` responses of the v0.4 rehearsal (E0.4-T01-S04, epic
`docs/epics/v0.4.md`), one for each of its steps. **Every file here is derived, not recorded**: it
is an edit of `../recorded-graph-days-response.json` by the script below, and **MUST NOT** be named
`recorded-*` or described as a recording. The rules of `../README.md` hold here:

- **A file MUST NOT hold a cookie, token or key value.**
- **No formatter MAY be run over this folder**, and **a file MUST NOT be edited by hand.** A change
  is made in the script below, which is run again, and each hash in this file is then updated.
- **The files keep the recorded file's own formatting**: compact JSON with no spaces, UTF-8, and
  one newline at the end.

The rehearsal reads them with the Celebrity adapter through a `Fetch` that never reaches the
network, for the search of `../README.md`'s recordings (Terry's Jan 2028 Caribbean search, D2).
`crates/celebrity/tests/rehearsal.rs` reads each file through the real adapter and pins what it
reads as, which is what each step MUST show below.

## The files

| Step | File | Bytes | SHA-256 |
| --- | --- | --- | --- |
| 1 | `step-1-baseline.json` | 30151 | `3f386ca6c2a84033b885cc0afdf42631d9b0fb6d16b6e5c2f6cef2907c763688` |
| 2 | `step-2-changed-added-removed.json` | 27013 | `26b1a10704c0e347a1c44b73b8a1fc37bccf5d75aadebf275e4bf6b964d0c5b2` |
| 3 | `step-3-other-market.json` | 27013 | `8d8cf4a3bc7ea88ac08382f3c6cbca333598568f846ea7cebbbf56701d9a45d1` |
| 4 | `step-4-same-as-step-2.json` | 27013 | `26b1a10704c0e347a1c44b73b8a1fc37bccf5d75aadebf275e4bf6b964d0c5b2` |

### Step 1: `step-1-baseline.json`

- **How it was derived:** **it is a byte copy of `recorded-graph-days-response.json`**, with the
  same sha256, and nothing in it is edited.
- **What the step MUST show:** the baseline. The adapter reads 6 sailings, and none is reported
  as new, since a search's first successful check is its baseline.
- **The six sailings**, in the response's order, as `ship departure itinerary`:
  Celebrity Eclipse 2028-01-17 `EC12D059`; Celebrity Eclipse 2028-01-05 `EC12D058`; Celebrity
  Ascent 2028-01-24 `AT11D098`; Celebrity Ascent 2028-01-03 `AT11C026`; Celebrity Ascent
  2028-01-14 `AT10D099`; Celebrity Eclipse 2028-01-29 `EC09D138`.

### Step 2: `step-2-changed-added-removed.json`

It is step 1 with three edits, and `total` set to the cruises it then holds.

- **Changed: Celebrity Eclipse, `EC12D059`, departing 2028-01-17.** Day 4's stop, Oranjestad,
  Aruba, now departs at `22:00:00` (10:00pm), where the recording has `23:00:00` (11:00pm); its
  arrival, 8:00am, stays. Only the sailing's own `itinerary.days` is edited: **the master sailing's
  days stay as recorded**, as the site says a sailing's ports and times may vary by sail date, and
  the adapter reads the sailing's own days (D61).
- **Added: Celebrity Eclipse, `EC09D138`, departing 2028-01-08.** It is a copy of the recorded
  `EC09D138` sailing of 2028-01-29, as a second sailing, listed first, of the same cruise, since a
  cruise holds a list of `sailings`. Its `id` is `EC09D138_2028-01-08`, and its
  `sailDate` and `startDate` are 2028-01-08 and its `endDate` 2028-01-17 (9 nights, as the recorded
  one's 2028-01-29 to 2028-02-07). Its days carry no dates, only numbers, so the adapter's dates for
  them follow from the new `startDate`. Its key, Celebrity Eclipse and 2028-01-08, is not one of
  step 1's. **It is a rehearsal sailing, not one Celebrity lists.** It was placed so that the ship
  is free: it ends on the day the 2028-01-17 sailing starts, and the removed sailing was the
  ship's 2028-01-05 one.
- **Removed: Celebrity Eclipse, `EC12D058`, departing 2028-01-05**: the whole cruise, whose only
  sailing it was, is taken out of `cruises`.
- **What else changed:** `total` is 5, from 6, as the response then holds 5 cruises. Nothing else
  differs: every price's currency is still `USD`, and no other sailing's days are touched. The
  response holds 6 sailings in 5 cruises, and `total` counts cruises, as the adapter reads it, so
  it reads as a complete search of 1 page.
- **What the step MUST show**, against step 1: **exactly one sailing changed**, Celebrity Eclipse
  2028-01-17 (`EC12D059`), whose Oranjestad, Aruba departure moved from 11:00pm to 10:00pm;
  **exactly one new**, Celebrity Eclipse 2028-01-08 (`EC09D138`); and **exactly one removed**,
  Celebrity Eclipse 2028-01-05 (`EC12D058`). The 4 other sailings are the same, and the search
  lists 6.

### Step 3: `step-3-other-market.json`

- **How it was derived:** step 2, with **every `price.currency.code` changed from `USD` to `CAD`**:
  36 codes, 6 on each of 6 sailings. Nothing else differs from step 2.
- **What the step MUST show:** **a failed read, `other_market`** (D33, D50), after the adapter's
  one request: the adapter reads no sailings from it, so the check records a failure, with that
  reason and its detail, and **adds nothing**: no version, no listing and no change (D9, D10). The
  last successful check, step 2's when the steps are run in order, stays the one the next check is
  compared with.

### Step 4: `step-4-same-as-step-2.json`

- **How it was derived:** **it is a byte copy of `step-2-changed-added-removed.json`**, with the
  same sha256.
- **What the step MUST show:** no change. The adapter reads the same 6 sailings as in step 2, and
  against the search's last successful check, step 2's, none is new, changed or removed (step 3's
  failure does not count as a check to compare with). The same records read again only move each
  version's last-read time.

## How they were made

**A file here MUST be made again only with the script below**: save it outside the repository
and run `python3 -I /path/to/derive_rehearsal.py` from the repository's root. It writes this
folder's four files, replacing any that are there. Its steps are:

1. Step 1 is a byte copy of the recorded file.
2. Read the recorded file as JSON and copy it for step 2.
3. In the `EC12D059` cruise's sailing of 2028-01-17, set day 4's `departureTime`, Oranjestad
   (`AUA`), from `23:00:00` to `22:00:00`.
4. Copy the `EC09D138` sailing of 2028-01-29, give the copy the `id` `EC09D138_2028-01-08` and the
   dates 2028-01-08 (`sailDate` and `startDate`) and 2028-01-17 (`endDate`), and insert it before
   the original in that cruise's `sailings`.
5. Remove the whole `EC12D058` cruise, and set `total` to the number of cruises left.
6. Write step 2 as compact JSON, as the recorded file is, with one newline at the end.
7. Copy step 2 and set every `price.currency.code` of every sailing to `CAD`, for step 3.
8. Step 4 is a byte copy of step 2.

After a run, `sha256sum` MUST give the hashes above, `cmp` MUST find step 1 equal to the recorded
file and step 4 equal to step 2, and `cargo test -p celebrity --test rehearsal`, from `crates/`,
MUST pass.

```python
"""Derives the rehearsal's four responses from the recorded days response (E0.4-T01-S04).

Run from the repository root with: python3 -I /path/to/derive_rehearsal.py
"""

import copy
import json
import pathlib
import shutil

FOLDER = pathlib.Path("fixtures/celebrity")
RECORDED = FOLDER / "recorded-graph-days-response.json"
OUT = FOLDER / "rehearsal"


def write(path, value):
    # The recorded file's own style: compact separators, UTF-8, one newline at the end.
    text = json.dumps(value, separators=(",", ":"), ensure_ascii=False) + "\n"
    path.write_bytes(text.encode("utf-8"))


def cruise_of(cruises, code):
    return next(c for c in cruises if c["masterSailing"]["itinerary"]["code"] == code)


OUT.mkdir(exist_ok=True)

# Step 1: a byte copy of the recorded response.
shutil.copyfile(RECORDED, OUT / "step-1-baseline.json")

recorded = json.loads(RECORDED.read_bytes())

# Step 2: one sailing changed, one added, one removed.
step2 = copy.deepcopy(recorded)
results = step2["data"]["cruiseSearch"]["results"]
cruises = results["cruises"]

# Changed: Eclipse's EC12D059 sailing of 2028-01-17 leaves Oranjestad at 22:00, not 23:00. Only the
# sailing's own days change; the master sailing's days stay as recorded.
eclipse = cruise_of(cruises, "EC12D059")["sailings"][0]
assert eclipse["startDate"] == "2028-01-17"
oranjestad = eclipse["itinerary"]["days"][3]["ports"][0]
assert oranjestad["port"]["code"] == "AUA" and oranjestad["departureTime"] == "23:00:00"
oranjestad["departureTime"] = "22:00:00"

# Added: EC09D138's sailing of 2028-01-29 is copied and moved to 2028-01-08, as a second sailing of
# the same cruise, ahead of the recorded one.
nine = cruise_of(cruises, "EC09D138")
added = copy.deepcopy(nine["sailings"][0])
assert added["startDate"] == "2028-01-29"
added["id"] = "EC09D138_2028-01-08"
added["sailDate"] = "2028-01-08"
added["startDate"] = "2028-01-08"
added["endDate"] = "2028-01-17"
nine["sailings"].insert(0, added)

# Removed: the whole EC12D058 cruise, whose only sailing starts on 2028-01-05.
before = len(cruises)
gone = cruise_of(cruises, "EC12D058")
assert [s["startDate"] for s in gone["sailings"]] == ["2028-01-05"]
cruises.remove(gone)
assert len(cruises) == before - 1
results["total"] = len(cruises)
write(OUT / "step-2-changed-added-removed.json", step2)

# Step 3: step 2 priced in Canadian dollars, on every sailing.
step3 = copy.deepcopy(step2)
for cruise in step3["data"]["cruiseSearch"]["results"]["cruises"]:
    for sailing in cruise["sailings"]:
        for entry in sailing["stateroomClassPricing"]:
            entry["price"]["currency"]["code"] = "CAD"
write(OUT / "step-3-other-market.json", step3)

# Step 4: a byte copy of step 2.
shutil.copyfile(
    OUT / "step-2-changed-added-removed.json", OUT / "step-4-same-as-step-2.json"
)
```
