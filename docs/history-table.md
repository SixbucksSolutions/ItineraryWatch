# The history table

RFC 2119 keywords; the capitals are load-bearing.

**This is the item layout of `itinerarywatch-data`**, the one DynamoDB table (D37) that holds each
search's checks, listings and changes and each sailing's versions (D10, D11), as epic v0.4 sets it
out in "The design calls in this epic" (D66). It is for the stories that read and write the table:
E0.4-T02-S01's store and E0.4-T03's functions. The table itself is made by the application stack
(E0.4-T01-S03); [infra/README.md](../infra/README.md), "The tables", says how.

- **The table is keyed by two strings, `pk` (partition) and `sk` (sort), and has no index.** Every
  read in this epic is a `GetItem` or a `Query` on one `pk`, so none is needed.
- **The rehearsal's table, `itinerarywatch-rehearsal`, MUST have the same layout**, so that the
  same store code reads and writes both. The rehearsal's step 1 empties it by deleting every item.
- **v0.7's accounts and watches go into the same table** under prefixes of their own. No item in
  this epic MAY use a `pk` prefix other than `SEARCH#` and `SAILING#`.

## The items

| Item | `pk` | `sk` | Holds |
| --- | --- | --- | --- |
| A search | `SEARCH#<id>` | `META` | Its cruise line and its search URL |
| A check | `SEARCH#<id>` | `CHECK#<YYYY-MM-DD>` | The UTC day, when it was read, how many requests, and `read` with the count of sailings, or `failed` with its D9 reason and detail |
| A listing | `SEARCH#<id>` | `LISTED#<sailing key>` | When the search first and last listed the sailing, the version it last saw, and each span it was listed, so a sailing removed and listed again keeps both |
| A change | `SEARCH#<id>` | `CHANGE#<YYYY-MM-DD>#<sailing key>` | `new`, `changed` or `removed`, with the versions before and after, for v0.6's summary |
| A version | `SAILING#<sailing key>` | `V#<nnnnnn>` | One version of the sailing's record (D57, D59) in the `sailing` crate's JSON, when it was first and last read |

- **`<id>` is the search's id: the SHA-256 of its canonical form's UTF-8 bytes, written as 64
  lowercase hexadecimal digits** (E0.4-T02-S02), which the `checker` crate's `search_id` computes.
  It holds no `#`. The canonical form is text that two search URLs share exactly when their
  adapter reads them as the same search, and the adapter gives it (`canonical_search`), starting
  with a prefix that is its cruise line's alone, so that two lines' searches never share an id. **A
  canonical form's text for a given search MUST NOT change once ids are stored**, or that search's
  history is split under two ids.
  - **Celebrity's is `celebrity:country=USA&currency=USD&search=` followed by the search's
    filters**: the `search=` value after percent-decoding, as the adapter sends it to
    `cruiseSearch`, never reordered or rewritten. An absent `country` or `currency` is the US
    market the adapter assumes. The `sort`, the fragment, the case of the scheme and host, and
    every parameter the adapter ignores, such as `utm_source`, are left out. The adapter's rustdoc
    gives the rules in full.
  - **Terry's search (D2)**, `https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD`,
    has the canonical form
    `celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI`
    and the id `3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4`, so its check of
    2026-12-01 is `SEARCH#3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4`,
    `CHECK#2026-12-01`.
- **`<YYYY-MM-DD>` is a UTC day**, written as ISO 8601's date, so that the days sort in order.
- **`<nnnnnn>` is a version's number**: the first version of a sailing is 1, and each new one is
  the latest plus 1. It MUST be written in decimal, zero-padded to 6 digits, so that the versions
  sort in order: `V#000001`, `V#000002`, up to `V#999999`. The store MUST refuse to write a version
  past `V#999999` rather than write a seventh digit.
- **A `#` separates the parts of a key**, and the sailing key holds none of its own, so a key MAY
  be split at each `#`: `CHANGE#2026-12-01#celebrity|Celebrity Eclipse|2028-01-17` is `CHANGE`, the
  day and the sailing key.

## The sailing key

**A sailing is identified by its cruise line, ship and departure date (D11)**, the fields of the
`sailing` crate's `SailingKey`. In a key it is written as those three, in that order, separated by
`|`:

```text
<line>|<ship>|<YYYY-MM-DD>
```

| Part | Written as | Example |
| --- | --- | --- |
| `<line>` | The cruise line's name in the `sailing` crate's JSON, which is snake case | `celebrity`, `norwegian` |
| `<ship>` | The ship's name as the adapter gives it, with its case and spaces kept, and only `%`, `#` and `\|` percent-encoded, as `%25`, `%23` and `%7C` | `Celebrity Eclipse` |
| `<YYYY-MM-DD>` | The departure date, as the `sailing` crate writes a date | `2028-01-17` |

- **So the sailing key `celebrity|Celebrity Eclipse|2028-01-17` is Celebrity Eclipse's departure
  on 2028-01-17.** A ship named `Ship #1` would be written `celebrity|Ship %231|2028-01-17`, and
  one named `Ship %23` would be written `celebrity|Ship %2523|2028-01-17`.
- **It holds no `#`**, since a ship's `#` is written `%23`, and its `|` separators can be told from
  a ship's own `|`, which is written `%7C`.
- **Encoding and decoding MUST each be one pass, left to right.** Encoding replaces each `%`, `#`
  and `|` as it meets it. Decoding turns each `%` and the two characters after it into the one
  character they stand for, and goes on after them, so `%2523` decodes to `%23`, never to `#`. A
  `%` that is not followed by `25`, `23` or `7C` is not a sailing key, and MUST be refused.
- **Each ship's keys form one contiguous block, sorted by departure date within it**, because `|`
  never occurs in an encoded ship's name, so the first `|` after the line always ends the ship.
  **The blocks are not in plain alphabetical order of the ship's name**: `|` sorts after a space,
  so `Eclipse II` comes before `Eclipse`. No reader MAY rely on the order of different ships'
  blocks, and **a prefix query for one ship's keys MUST end its prefix with `|`**, as in
  `LISTED#celebrity|Eclipse|`, or it also matches `Eclipse II`.
- **The ship's name MUST NOT be empty**, and the key MUST NOT be changed in any other way: no case
  folding and no trimming. A line that changes how it writes a ship's name makes a new sailing,
  like D11's known limit for a departure moved to another ship.
- **DynamoDB limits a sort key to 1,024 bytes and a partition key to 2,048**, which a ship's name
  is far from reaching; the store SHOULD refuse a sailing key over 900 bytes rather than fail
  inside DynamoDB.

**This encoding was proposed by E0.4-T01-S03 and confirmed by the architect in D75.** A crate
that writes or parses a sailing key MUST do so in one function, tested against the examples above.

## What each item holds

**This document owns the layout only: the keys above. Each item's attributes are the `history`
crate's stored types (E0.4-T01-S01), in their serde JSON form**, and E0.4-T02-S01's store persists
them. **That story MUST record here, in its own pull request, the attributes each item is stored
with.** Until then, what each item holds is what the epic gives:

- **A search:** its cruise line and its search URL.
- **A check:** its UTC day, when it was read, how many requests it made, and its result: read, with
  the count of sailings, or failed, with its D9 reason and detail.
- **A listing:** each span in which the search listed the sailing, so that a sailing removed and
  listed again keeps both (D6), whether the search lists it now, and the version it last saw.
- **A change:** `new`, `changed` or `removed`, with the versions before and after, for v0.6's
  summary.
- **A version:** one version of the sailing's record (D57, D59), in the `sailing` crate's JSON, with
  when it was first and last read.

## How a check is written

- **At most one check per search per UTC day.** The check item MUST be written last, on the
  condition that no check item exists for that day, so that it is refused when the day is already
  checked. It is the commit point: a day with a check item is checked.
- **Every write before it MUST be safe to repeat**, so that a check cut off before its check item
  is finished by the next one with no duplicate version or change. **Some of those writes are
  deletes**, of a change or a listing that a cut-off check left behind.
- **Which writes a check makes, and their order, are the `history` crate's**, as its rustdoc says;
  this document does not restate them. A store MUST make them in the order the crate gives.

## The reads

| To read | How |
| --- | --- |
| A search's checks, oldest first | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHECK#` |
| Whether a day is checked | `GetItem` of `SEARCH#<id>`, `CHECK#<YYYY-MM-DD>` |
| A search's listings | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `LISTED#` |
| A search's changes on one day | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHANGE#<YYYY-MM-DD>#` |
| A sailing's latest version | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#`, newest first, limit 1 |
| A sailing's versions, oldest first | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#` |
