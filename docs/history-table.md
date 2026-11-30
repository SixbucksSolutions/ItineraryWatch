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
|---|---|---|---|
| A search | `SEARCH#<id>` | `META` | Its cruise line and its search URL |
| A check | `SEARCH#<id>` | `CHECK#<YYYY-MM-DD>` | The UTC day, when it was read, how many requests, and `read` with the count of sailings, or `failed` with its D9 reason and detail |
| A listing | `SEARCH#<id>` | `LISTED#<sailing key>` | When the search first and last listed the sailing, the version it last saw, and each span it was listed, so a sailing removed and listed again keeps both |
| A change | `SEARCH#<id>` | `CHANGE#<YYYY-MM-DD>#<sailing key>` | `new`, `changed` or `removed`, with the versions before and after, for v0.6's summary |
| A version | `SAILING#<sailing key>` | `V#<nnnnnn>` | One version of the sailing's record (D57, D59) in the `sailing` crate's JSON, when it was first and last read |

- **`<id>` is the search's id**: a hash of the search's canonical form, which its adapter gives
  (E0.4-T02-S02). It MUST hold no `#`; its exact text is E0.4-T02-S02's to set, and that story
  MUST write it here.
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
|---|---|---|
| `<line>` | The cruise line's name in the `sailing` crate's JSON, which is snake case | `celebrity`, `norwegian` |
| `<ship>` | The ship's name as the adapter gives it, with its case and spaces kept, and only `%`, `#` and `\|` percent-encoded, as `%25`, `%23` and `%7C` | `Celebrity Eclipse` |
| `<YYYY-MM-DD>` | The departure date, as the `sailing` crate writes a date | `2028-01-17` |

- **So the sailing key `celebrity|Celebrity Eclipse|2028-01-17` is Celebrity Eclipse's departure
  on 2028-01-17.**
- **It holds no `#`**, since a ship's `#` is written `%23`, and its `|` separators can be told from
  a ship's own `|`, which is written `%7C`. `%` is encoded first, so that decoding is exact.
- **It sorts by line, then ship, then departure date**, so one ship's departures are in date order.
  Where one ship's name begins with another's whole name, such as "Eclipse" and "Eclipse II", the
  two ships' keys MAY interleave, since `|` sorts after a space; no reader MAY rely on the order of
  different ships' keys.
- **The ship's name MUST NOT be empty**, and the key MUST NOT be changed in any other way: no case
  folding and no trimming. A line that changes how it writes a ship's name makes a new sailing,
  like D11's known limit for a departure moved to another ship.
- **DynamoDB limits a sort key to 1,024 bytes and a partition key to 2,048**, which a ship's name
  is far from reaching; the store SHOULD refuse a sailing key over 900 bytes rather than fail
  inside DynamoDB.

**This encoding is proposed by E0.4-T01-S03 and the architect MUST confirm it**, since the epic
leaves its exact text open and E0.4-T01-S01's `history` crate is written at the same time. A crate
that writes or parses a sailing key MUST do so in one function, tested against the examples above.

## What each item holds

**Beside `pk` and `sk`, each item holds the attributes below.** The names are proposed here for
E0.4-T02-S01's store; that story MAY change them, and MUST then change this document in the same
pull request. A time is a machine value, RFC 3339 in UTC, such as `2026-12-01T10:00:03Z`, and is
formatted for display only where it is shown (D67).

| Item | Attribute | Holds |
|---|---|---|
| A search | `line` | The cruise line, as in the sailing key |
| A search | `url` | The search URL as configured |
| A check | `day` | The UTC day, as in its `sk` |
| A check | `readAt` | The time the read started |
| A check | `requests` | The number of requests the read made, a number |
| A check | `outcome` | `read` or `failed` |
| A check | `sailings` | With `read`: the number of sailings read, a number |
| A check | `reason`, `detail` | With `failed`: the D9 reason, in the `sailing` crate's snake case, and its detail |
| A listing | `firstListed`, `lastListed` | The UTC days of the first and the last successful check that listed the sailing |
| A listing | `version` | The number of the version the search last saw, a number |
| A listing | `spans` | Each span the sailing was listed, in order, each with its first and last UTC day; a sailing listed again after its removal starts a new span (D6) |
| A change | `kind` | `new`, `changed` or `removed` |
| A change | `before` | The number of the version the search saw before, absent for `new` |
| A change | `after` | The number of the version the search sees now, absent for `removed` |
| A version | `record` | The sailing's record as the `sailing` crate's JSON, in one string, so that it reads back exactly |
| A version | `firstRead`, `lastRead` | The times of the first and the last check that read this record |

## How a check is written

- **At most one check per search per UTC day.** The check item MUST be written last, with a
  `PutItem` whose condition is `attribute_not_exists(pk)`, so that it is refused when that day
  already has a check. It is the commit point: a day with a check item is checked.
- **Every write before it MUST be safe to repeat**, so that a check cut off before its check item
  is finished by the next one with no duplicate version or change: a listing or a change is put at
  a key fixed by the search, the day and the sailing, and a version is added only when the record
  differs from the latest version, which a repeat finds already written.
- **A failed check writes its check item and nothing else** (D9, D10).
- **A same record read again writes no version**: it only moves the latest version's `lastRead`.

## The reads

| To read | How |
|---|---|
| A search's checks, oldest first | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHECK#` |
| Whether a day is checked | `GetItem` of `SEARCH#<id>`, `CHECK#<YYYY-MM-DD>` |
| A search's listings | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `LISTED#` |
| A search's changes on one day | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHANGE#<YYYY-MM-DD>#` |
| A sailing's latest version | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#`, newest first, limit 1 |
| A sailing's versions, oldest first | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#` |
