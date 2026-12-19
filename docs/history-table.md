# The history table

RFC 2119 keywords; the capitals are load-bearing.

**This is the item layout of `itinerarywatch-data`**, the one DynamoDB table (D37) that holds each
search's checks, listings and changes and each sailing's versions (D10, D11), as epic v0.4 sets it
out in "The design calls in this epic" (D66), and, since epic v0.6 (D96), the watches, the owner
(retired in v0.9), each watch's days, the owner's days (the admins' days from v0.9) and each
search's alert state; since v0.7 the users and their identities, since v0.9 the admins and the
instance's settings (D147), and since v0.12 the list of users (D252). It is for the stories
that read and write the table: E0.4-T02-S01's store and E0.4-T03's functions. The table itself is
made by the application stack (E0.4-T01-S03); [infra/README.md](../infra/README.md), "The tables",
says how.

- **The table is keyed by two strings, `pk` (partition) and `sk` (sort), and has no index.** Every
  read in this epic is a `GetItem` or a `Query` on one `pk`, so none is needed. The one `Scan` is
  the rehearsal's step 1, which empties its own table. (E0.8-T06-S01's sailing ids' backfill was
  a second, and E0.9-T01-S02 removed it, D147, 9.)
- **The rehearsal's table, `itinerarywatch-rehearsal`, MUST have the same layout**, so that the
  same store code reads and writes both. The rehearsal's step 1 empties it by deleting every item.
- **v0.6's watches, owner and days go into the same table** (E0.6-T01-S03, D96), and so do v0.7's
  accounts (E0.7-T01-S02, D104), under prefixes of their own; **v0.7 changes a watch to an owned
  one** (D104). **No item MAY use a `pk` other than `SEARCH#<id>` and `SAILING#<sailing key>`
  (v0.4), `WATCHES`, `WATCH#<id>` and `OWNER` (v0.6), `USER#<uuid>` and
  `IDENTITY#<provider>|<id>` (v0.7), `SAILINGID#<uuid>` (v0.8, E0.8-T06-S01, D143), and
  `ADMINS` and `SETTINGS` (v0.9, E0.9-T01-S03 and E0.9-T01-S04, D147), and `USERS` (v0.12,
  E0.12-T02-S05, D252)**; a later epic adds its own prefix here before it writes one.

## The items

| Item | `pk` | `sk` | Holds |
| --- | --- | --- | --- |
| A search | `SEARCH#<id>` | `META` | Its cruise line and its search URL, put by the checker before each check (E0.4-T03-S01) |
| A check | `SEARCH#<id>` | `CHECK#<YYYY-MM-DD>` | The UTC day, when it was read, how many requests, and `read` with the count of sailings, or `failed` with its D9 reason and detail |
| A search's attempt | `SEARCH#<id>` | `ATTEMPT#<YYYY-MM-DD>` | The UTC day, the search's cruise line and when the attempt was claimed, before the search is read (E0.7-T01-S04) |
| A listing | `SEARCH#<id>` | `LISTED#<sailing key>` | When the search first and last listed the sailing, the version it last saw, and each span it was listed, so a sailing removed and listed again keeps both |
| A change | `SEARCH#<id>` | `CHANGE#<YYYY-MM-DD>#<sailing key>` | `new`, `changed` or `removed`, with the versions before and after, for v0.6's summary |
| A version | `SAILING#<sailing key>` | `V#<nnnnnn>` | One version of the sailing's record (D57, D59) in the `sailing` crate's JSON, when it was first and last read |
| A sailing's id | `SAILING#<sailing key>` | `ID` | The sailing's UUIDv4 id and its key; the commit point of making the id (E0.8-T06-S01, D140, D143) |
| A sailing's lookup | `SAILINGID#<uuid>` | `META` | The same id and key, so that a sailing is found by its id; read only through its id item (D143) |
| A search's alert state | `SEARCH#<id>` | `ALERT` | Whether the search's last decided day was failing, and the facts the admins' alert needs the next day (E0.6-T01-S03, E0.9-T02-S02) |
| A watch | `WATCHES` | `WATCH#<watch id>` | Its title, its searches, and its recipients (v0.6, put by Terry, D96) or its owner (v0.7, put by the API, D104) |
| The owner, retired | `OWNER` | `META` | Retired by E0.9-T02-S02 (D147, 3): nothing reads it, and Terry deletes it after that story's deploy. It held the owner's address, time zone and `userId` (D96, D104) |
| A user | `USER#<uuid>` | `META` | Its id, its address and its time zone, or none, and from v0.9 `admin` while the user is an admin; made by the API (E0.7-T01-S02, D104; E0.9-T01-S03, D147) |
| An admin | `ADMINS` | `USER#<uuid>` | The admin's user id, so that one `Query` finds every admin; put and deleted by `POST /login` (E0.9-T01-S03, D147) |
| A listed user | `USERS` | `USER#<uuid>` | The user's id and nothing else, so that one `Query` finds every user who has signed in since v0.12; put by every `POST /login` (E0.12-T02-S05, D252) |
| An identity | `IDENTITY#<provider>\|<id>` | `META` | The provider, the caller's id there and the user it points at; **the only item that holds a provider's id**, and the commit point of making a user (D104) |
| A watch's day | `WATCH#<watch id>` | `DAY#<YYYY-MM-DD>` | Who claimed the watch's UTC day and when, and what the notifier did, once it recorded it (D96) |
| The admins' day | `OWNER` | `DAY#<YYYY-MM-DD>` | When the notifier claimed the admins' UTC day, and what it did with the day's alert email to each admin, once it recorded it (E0.6-T02-S01's owner's day, E0.9-T02-S02) |
| The settings | `SETTINGS` | `META` | How often the admins are reminded while a search keeps failing, and which cruise lines are paused; one item for the instance, with defaults when it is absent (E0.9-T01-S04, D147) |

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
- **`<watch id>` is the watch's id: a slug of 1 to 64 characters, each `a` to `z`, `0` to `9` or
  `-`.** It holds no `#`. **It is the only form any code MAY assume**: a store MUST refuse to read
  a watch whose `id` breaks it. **An owned watch's id is a UUIDv4 the API makes** (D104), written
  in lowercase with hyphens, 36 characters, which fits the rule; **a v0.6 watch's is a slug Terry
  picks, and MUST NOT be a UUIDv4**, so that the id says which form the item is.
- **`<uuid>` is a user's id, or in `SAILINGID#<uuid>` a sailing's: a UUIDv4 (version 4, RFC
  9562's variant) in lowercase with hyphens**, as the `account` crate's `UserId` writes it, such
  as `3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13`. It holds no `#`. **`<provider>`
  is `clerk`, and `<id>` is the caller's id at that provider**, 1 to 128 of `A` to `Z`, `a` to `z`,
  `0` to `9`, `_`, `-` and `.`, so it holds no `#` and no `|`; another identity provider adds its
  own `<provider>` and its own rule for `<id>` in this document before it writes one.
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

**Each item's attributes are the `history` crate's stored types (E0.4-T01-S01), in their serde
JSON form, as E0.4-T02-S01's store writes them.** Each item holds `pk` and `sk`, and each field of
its type as a top-level attribute under the field's JSON name, which is camel case. A JSON string
is stored as `S`, a number as `N`, a boolean as `BOOL`, a null as `NULL`, a list as `L` and an
object as `M`, by one function each way in the `store` crate.

- **A version's `sailing` is the one exception**: one `S` holding the `sailing` crate's JSON of
  the record, so that the version's condition compares the record exactly.
- **Every field is stored, those the key also holds too**, such as a check's `day` and a
  listing's `key`. **A store MUST refuse to read an item whose fields do not give back its own
  `pk` and `sk`**, rather than read it as another item.
- A `day`, `first`, `last` or `departure` is a UTC day or a date, written `YYYY-MM-DD`; a
  `readAt`, `firstRead` or `lastRead` is a UTC instant in whole seconds since the Unix epoch.

### A search

| Attribute | Type | Holds |
| --- | --- | --- |
| `cruiseLine` | `S` | The cruise line, by its name in the `sailing` crate's JSON, such as `celebrity` |
| `searchUrl` | `S` | The search's URL |

### A check

| Attribute | Type | Holds |
| --- | --- | --- |
| `day` | `S` | The UTC day the check is for, as in its `sk` |
| `readAt` | `N` | When the search was read |
| `requests` | `N` | How many requests the adapter made |
| `elapsedMs` | `N` | How long the search's read took, in whole milliseconds, from E0.9-T02-S03 (D147, 5); **absent on a check stored before v0.9**, and left out when the checker's clock cannot time a read |
| `result` | `M` | `outcome`, an `S`: `read`, with `sailings`, an `N`, the count of sailings; or `failed`, with `reason`, an `S`, its D9 reason in snake case, and `detail`, an `S` |

- **`elapsedMs` is optional, and every reader of a check MUST read a check without it.** A store
  leaves it out when it is none, and **MUST refuse to read a check whose `elapsedMs`, when
  present, is not a whole number from 0 up** (`NULL` included), as it refuses any malformed field.
- **The checker times the adapter's read, and only that**, as the difference of two readings of
  its clock's monotonic time (`checker::Clock::monotonic`), so that a failed read is timed as well
  as one that listed sailings. A time a line used on a day is the sum of its searches' `elapsedMs`
  (E0.9-T02-S01).

**A check is put on the condition `attribute_not_exists(pk)`**, so that it is written only if no
check exists for its day. A failed condition writes nothing, and is no error: the day was
already checked.

### A search's attempt

**A search's attempt is claimed before the search is read, once a UTC day** (E0.7-T01-S04, D104),
so that a check delivered twice never reads a cruise line twice in one day. It is the `history`
crate's `Attempt`, which `checker::claim_attempt` writes.

| Attribute | Type | Holds |
| --- | --- | --- |
| `search` | `S` | The search's id, as in its `pk` |
| `day` | `S` | The UTC day, as in its `sk` |
| `cruiseLine` | `S` | The search's cruise line, as a search's |
| `claimedAt` | `N` | When the attempt was claimed |

- **An attempt is put on the condition `attribute_not_exists(pk)`**, and never written again. A
  failed condition writes nothing, and is no error: the day was already attempted, and the search
  MUST NOT be read again that day.
- **It does not replace the check**: the check is written after the read, on its own condition,
  and stays the commit point; a day already checked is still refused, and a failed read is still
  a check (D9). An attempt with no check is a read still running, or one that stopped before its
  check was stored.
- **The day's last search is done when each of the day's searches has its check for the day**
  (`checker::all_checked`), and attempts do not count: the attempt only stops a second read, and
  the lines are read in parallel, so a later claim can finish first. A check made by hand, with no
  attempt, counts.
- **No read of a search's history picks it up**: its sort key begins with none of `CHECK#`,
  `LISTED#` and `CHANGE#`, as the alert state's does not.

### A listing

| Attribute | Type | Holds |
| --- | --- | --- |
| `key` | `M` | The sailing, as in its `sk`: `cruiseLine`, `ship` and `departure`, each an `S` |
| `versionSeen` | `N` | The version the search last saw |
| `spans` | `L` | Each span of days the search listed the sailing, oldest first, never empty: an `M` of `first` and `last`, each an `S` |
| `listed` | `BOOL` | Whether the search's last successful check listed the sailing |
| `lastChange` | `M` or `NULL` | The change the listing's last write reported, with a change's attributes below, or `NULL` when it reported none |

### A change

| Attribute | Type | Holds |
| --- | --- | --- |
| `day` | `S` | The UTC day of the check that reports it, as in its `sk` |
| `key` | `M` | The sailing, as in its `sk`, as a listing's `key` |
| `kind` | `S` | `new`, `changed` or `removed` |
| `before` | `N` or `NULL` | The version the search saw before, `NULL` for `new` |
| `after` | `N` or `NULL` | The version the search sees now, `NULL` for `removed` |

### A version

| Attribute | Type | Holds |
| --- | --- | --- |
| `number` | `N` | The version's number, as in its `sk` |
| `sailing` | `S` | The record, in the `sailing` crate's JSON, as one string; its key is the one in the `pk` |
| `firstRead` | `N` | When a check first read this record |
| `lastRead` | `N` | When a check last read this record |

**A version is put on the condition `attribute_not_exists(pk) OR #sailing = :sailing`**,
`#sailing` naming the attribute `sailing` and `:sailing` being the version's own `sailing` string,
so that a number is never reused for another record: a repeated write of the same version passes,
and moves its `lastRead`. A failed condition is an error. The condition compares the JSON text, so
**a change to how the `sailing` crate writes a record MUST come with a plan for the versions
already stored**, or the next write of their latest version fails its condition.

### A sailing's id and its lookup

**A sailing has exactly one id, a random UUIDv4 the service makes the first time a search lists
it, which never changes after** (E0.8-T06-S01; D140, D141, D143). It MUST NOT be derived from the
line, ship and date. It is two items, which hold the same attributes:

| Item | `pk` | `sk` |
| --- | --- | --- |
| The id item | `SAILING#<sailing key>` | `ID` |
| The lookup | `SAILINGID#<uuid>` | `META` |

| Attribute | Type | Holds |
| --- | --- | --- |
| `id` | `S` | The sailing's id, a UUIDv4 in lowercase with hyphens, as `<uuid>` above |
| `key` | `M` | The sailing, as a listing's `key`: `cruiseLine`, `ship` and `departure`, each an `S` |

- **The id item sits beside the sailing's versions**, under the same `pk`. Its `sk`, `ID`, does
  not begin with `V#`, so no read of the versions picks it up.
- **A store MUST refuse to read either item** when its fields do not give back its own `pk` and
  `sk`, when it has a field this table does not list, or when its `id` is not a UUIDv4 in lowercase
  with hyphens, checked by the one parser D108 names (`watch::parse_uuid_v4`).
- **The id is made by D104's identity pattern, the id item the commit point**, by the `history`
  crate's `ensure_sailing_id`, over a store's calls, each one call:

  | Step | Call | Condition |
  | --- | --- | --- |
  | 1. Read the id item | `GetItem`, consistent | None; **if it is there, its id is the sailing's, and nothing is written** |
  | 2. Put the lookup, for a random UUIDv4 made now | `PutItem` | `attribute_not_exists(pk)` |
  | 3. Put the id item, naming the same id | `PutItem` | `attribute_not_exists(pk)` |
  | 4. Only when step 3's condition fails: read the id item again | `GetItem`, consistent | None |
  | 5. Only when step 4 reads another id: delete this call's own lookup | `DeleteItem` | None; its failure is ignored |

  - **When step 2's condition fails**, the lookup is read back: one naming the same id and key is
    this call's own put, landed and refused when the SDK sent it again, and the call goes on;
    any other is an error, and nothing more is written.
  - **When step 4 reads this call's own id**, step 3 landed and the SDK's retry of it was refused:
    the id is made, and nothing is deleted. **When it reads another id, this call lost the race**
    to another first writer: it deletes its own lookup (step 5) and gives the winner's id. When it
    reads no item, it is an error.
  - **So exactly one id item exists for a sailing**, however many writers race on it, and the id
    it names never changes. A lookup left by a call cut off between steps 2 and 3, or by a failed
    step 5, names an id no id item names, and **is never read as the sailing's**: a read by id
    checks the id item ("The reads", below).
- **`history::record_check` makes the ids**: for every sailing a read check lists, before the
  check's other writes, in the live table and the rehearsal's alike. **An id that cannot be read
  or made fails that check's write like any other store error**, before its versions, listings,
  changes and check are written, so that the next check makes it, and **a listed sailing never
  lacks an id**. Each step above is safe to repeat, as "How a check is written" requires.
- **No link MAY name a rehearsal table's id** (D141, 3): a summary's link reads the data table's
  id item, for a day's run and a rehearsal step alike, and a sailing the data table does not hold
  gets no link.

### A search's alert state

**One for each checked search: the `alert` crate decides it and the `watch` crate stores it**
(E0.6-T01-S02, E0.6-T01-S03, D96), each as its own `AlertState`. **This section is the one reference
for the state**, and both crates MUST write and read the same JSON, which a test in each pins byte
for byte. A search with no item is a healthy one. Its sort key, `ALERT`, begins with none of
`CHECK#`, `LISTED#` and `CHANGE#`, so **no read of a search's history picks it up: each is a `Query`
on a `begins_with` of its own prefix, and a read of `SEARCH#<id>` items MUST stay one.** The state
names no key of its own, so a read is of the item asked for by key.

| Attribute | Type | Holds |
| --- | --- | --- |
| `failing` | `BOOL` | Whether the search's last decided day was failing |
| `reason` | `S` or `NULL` | While failing, the D9 reason in snake case, or `no_check`; `NULL` otherwise |
| `since` | `S` or `NULL` | While failing, the first failing day of this run of failures, `YYYY-MM-DD` |
| `lastTold` | `S` or `NULL` | While failing, the last day the admins were emailed about it, `YYYY-MM-DD`; before E0.9-T02-S02, the owner |
| `lastDay` | `S` | The last UTC day the state was decided for, failing or not |

**Not failing is exactly `failing` false with the other three `NULL`; failing is `true` with all
three set**, `reason` one of D9's names or `no_check`, and `since` no later than `lastTold`, which
is no later than `lastDay`, and a store MUST refuse to read any other combination or any other
attribute. A write puts the item whole, with no condition, and always writes the three as `NULL`
or a string; a read also accepts them absent.

### A watch

**A watch is one of two forms, and a store MUST refuse to read any mix** (E0.7-T01-S03, D104):

| Form | Id | `owner` | `recipients` | Put by |
| --- | --- | --- | --- | --- |
| An owned watch, from v0.7 | A UUIDv4 | The user's UUID, a UUIDv4 | None | The API, through the conditional writes below |
| A v0.6 watch | A slug that is not a UUIDv4 | None | At least one | Terry, with `aws dynamodb put-item` from `infra/watch.example.json` (D96). Terry's, the only one, was moved to his user on 2026-12-05 (E0.7-T05-S01), and none is left |

**An owned watch emails its owner only**, at the address in the owner's user item (E0.7-T03-S02);
the notifier still reads a v0.6 watch, though none is left since Terry's was moved to his user on
2026-12-05 (E0.7-T05-S01), and a later epic MAY drop it. **Both forms
sit at `WATCHES`, `WATCH#<watch id>`**, so that a store reads every watch with one `Query` of
`pk = WATCHES`, `sk` beginning with `WATCH#`, every page. `infra/owned-watch.example.json` shows an
owned watch's item, with placeholder UUIDs.

| Attribute | Type | Holds |
| --- | --- | --- |
| `id` | `S` | The watch's id, as in its `sk` |
| `title` | `S` | The title, not empty |
| `searches` | `L` | At least one search, and at most one for each cruise line (D2): an `M` of `cruiseLine`, an `S`, the line in the `sailing` crate's JSON, `celebrity` or `norwegian`, and `url`, an `S`, an `https` URL on that line's own site, `www.celebritycruises.com` or `www.ncl.com`, with no user name, password or port |
| `owner` | `S`, or absent | An owned watch's user's UUID, a UUIDv4 in lowercase with hyphens; absent in a v0.6 watch, and `NULL` is read as absent |
| `recipients` | `L` | A v0.6 watch's at least one recipient, in the order the emails go: an `M` of `email`, an `S`, an address, and `timeZone`, an `S` holding an IANA name, or `NULL` or absent for none (UTC, labelled); absent in an owned watch |

- **A store MUST refuse to read a watch** whose `id` breaks the rule above or does not give back
  its `sk`, whose title is empty, that has no search, two searches for one line or a URL off its
  line's site, that has a field this table does not list, or whose `timeZone` is empty. **It MUST
  also refuse a watch of neither form**: with both `owner` and `recipients`, with neither, with an
  `owner` that is not a UUIDv4 in lowercase with hyphens, with an `owner` and an id that is not a
  UUIDv4, with `recipients` and an id that is a UUIDv4, or with `recipients` and none in the list.
  **A time zone's name is checked no further than that** when it is read.
- **Each watch's item MUST be read on its own** (E0.6-T02-S01, D99): an item a store refuses is
  given back in its place, as unreadable, with its id as its `sk` holds it after `WATCH#` and why,
  every `@` word of both hidden, and **the other watches MUST still be read**, so that one item
  typed wrong never silences the rest. Only a failure of the `Query` itself fails the read.
- **The API's writes of an owned watch** (E0.7-T01-S03, D104), each one call and each
  conditional, so that a user makes a watch, or replaces or removes their own, and never
  another's:

  | Write | Call | Condition |
  | --- | --- | --- |
  | Make a watch | `PutItem` | `attribute_not_exists(pk)`; **its id MUST be one the API made**, a random UUIDv4, never one a caller chose |
  | Replace a watch, whole | `PutItem` | `attribute_exists(pk) AND #owner = :owner`, `:owner` the watch's own `owner`, the caller's UUID |
  | Remove a watch | `DeleteItem` | `attribute_exists(pk) AND #owner = :owner`, `:owner` the caller's UUID |
  | Read one watch by its id | `GetItem`, consistent | None; an item whose `owner` is not the caller's is not read as a watch |

  **A failed condition is told apart from success and from an error, and writes nothing.** It is
  one answer for a key nothing holds, another user's watch and a v0.6 watch, which has no `owner`,
  so **the API answers 404 for each and never 403**, and never confirms that another's watch
  exists. Since a make takes only an id the API made, no route makes a watch at an id a caller
  chose, or tells a free id from another's. **A v0.6 watch is never written by code.** `owner` is
  a reserved word in `DynamoDB`'s expressions, so a condition names it through `#owner`. **No new
  action is needed** (D47).
- **An address MUST NOT be committed, logged or shown** (D92). A store's error text for an
  unreadable item hides every word that holds an `@`.

### The owner, retired

**Retired by E0.9-T02-S02** (D147, 3, D154): **the notifier no longer reads `OWNER`, `META`**, and
emails every admin instead ("An admin" below). No code reads or writes the item, and no store has
a record for it. **Terry deletes it after E0.9-T02-S02's deploy**, one step at a time, as the epic
sets out; until then it stays in the table unread. It held the owner's `email`, `timeZone` and,
from v0.7, `userId`, put by Terry from a file `infra/` no longer holds (D96, D104).

### A watch's day

| Attribute | Type | Holds |
| --- | --- | --- |
| `watch` | `S` | The watch's id, as in its `pk` |
| `day` | `S` | The UTC day, as in its `sk` |
| `claimedAt` | `N` | When the day was claimed, in whole seconds since the Unix epoch |
| `result` | `M` or `NULL` | `NULL` until the notifier records what it did, then `outcome`, an `S`: `sent`, `send_failed`, `quiet` or `failures_only`; `subject`, an `S` or `NULL`: the email's subject where one was made; and `sends`, an `L` with one `M` for each recipient it tried, of `recipient`, an `N`, the recipient's position in the watch's list counted from 1, `ok`, a `BOOL`, and `error`, an `S` or `NULL`: SES's error text where the send failed |

- **The outcome says what became of the day's summary** (E0.7-T03-S02, D103, D104):

  | Outcome | Means |
  | --- | --- |
  | `sent` | A summary was made and tried for each recipient, and **at least one send worked** |
  | `send_failed` | A summary was made and tried for each recipient, and **no send worked**, so nothing reached anyone; `sends` holds each try, each with `ok` false |
  | `quiet` | No search changed and every one was read: nothing was sent (D7) |
  | `failures_only` | No search changed and some search was not read: nothing was sent (D9) |

  **A watch's recipients are its own `recipients` for a v0.6 watch, and for an owned watch the one
  user its `owner` names: position 1, the address in the user's item** (`USER#<uuid>`, `META`,
  read with one `GetItem`; "A user" below). **A reader MUST accept all four words.** A day
  recorded before E0.7-T03-S02 holds `sent` even where every send failed, and **is not
  rewritten**: it reads as `sent`, and the send's own `ok` is the truth.
- **A day is claimed on the condition `attribute_not_exists(pk)`**, with `result` `NULL`, before
  anything is sent: the one that wins decides the day. A failed condition writes nothing, and is
  no error: the stored item says what the day holds. **A claim with no result is reported, never
  sent again by itself** (D96).
- **A result is written by putting the whole item again with its `result`**, read first, on the
  condition that the item exists, still holds the `claimedAt` read, and its `result` is `NULL` or
  absent (`attribute_exists(pk) AND claimedAt = <the one read> AND (attribute_not_exists(result)
  OR attribute_type(result, "NULL"))`), so that it is written once, never invents a claim, and
  never lands on a claim deleted and made again since the read. A claim's other attributes never
  change. The write is a `PutItem`, not an `UpdateItem`, so that no role needs another action than
  the history's four (D47). A failed condition is told apart by reading the item: none is no
  claim, one with a result is already recorded, and one with neither is a claim made again, which
  is an error and writes nothing.
- **No attribute of a day holds an address** (D92): a recipient is its position, and an error text
  has every word that holds an `@` replaced by `<address>` before it is stored, the full stops that
  end such a word kept after it, since they end the sentence.

### The admins' day

**The notifier claims it before it sends the admins' alert email, so that each admin is emailed at
most once a UTC day** (E0.6-T02-S01's owner's day, E0.9-T02-S02, D96, D147). **It keeps the owner's
key, `OWNER`, `DAY#<YYYY-MM-DD>`**, so that the days before E0.9-T02-S02 and after it are one
series. It is a watch's day without the watch, and **holds no address** (D92).

| Attribute | Type | Holds |
| --- | --- | --- |
| `day` | `S` | The UTC day, as in its `sk` |
| `claimedAt` | `N` | When the day was claimed, in whole seconds since the Unix epoch |
| `result` | `M` or `NULL` | `NULL` until the notifier records what it did, then a watch's day's result: `outcome` `sent` with `sends` holding one send for each admin, at positions 1 to n in the order of the admins' user ids, **at least one of which worked**, and `subject` the email's; `outcome` `send_failed`, with the same, **none of which worked**, each holding SES's error text (D103, D113); or `outcome` `quiet`, with `subject` `NULL` and `sends` empty, on a day with no alert. A day recorded before E0.9-T02-S02 holds one send, recipient 1, the owner; one recorded before E0.7-T03-S02 holds `sent` for a send that failed too, and the notifier reads each send's `ok`, not the outcome, to answer |

- **It is claimed and its result written with exactly a watch's day's conditions**: the claim on
  `attribute_not_exists(pk)` with `result` `NULL`, every day there is an admin, whether or not
  there is an alert, and the result by a conditioned `PutItem` of the whole item, so that no role
  needs another action than the history's four (D47). **With no admin, the day is not claimed**,
  nothing is sent and no search's alert state is stored, so the next day's run alerts again.
- **Only the run that claims the day MAY send the email**, and only when the day has an alert. A
  run that finds the day claimed MUST send nothing, and reports the stored result, or that there is
  none: **a claim with no result is reported, never sent again by itself.**
- **Each admin is emailed in their own time zone**, at the address in their user item. **An admin
  whose user item cannot be read keeps their position, and their send is recorded as failed** with
  a fixed sentence that holds no address, so that the day records every admin it meant to tell.
- **A search's alert state MUST NOT record an alert as told until every admin was told** (D100,
  D153): the notifier stores an alerting search's new state only when its run claimed this day and
  SES accepted the email to every admin. After any failed send or a claim lost, the state stays as
  it was, and the next day's run alerts every admin again: a duplicate is accepted, a loss is not.
  A state that alerts no one, such as a healthy search's, is stored whatever became of the email
  (`crates/README.md`, "`notifier-lambda`").
- **A read refuses an item whose fields do not give back its `pk` and `sk`.** It sits under the
  `OWNER` `pk` beside the retired `META` item, which `GetItem` reads by its own key, so neither is
  read as the other.

### A user

**Made by the API** (E0.7-T01-S02, D104), by the `account` crate's `AccountStore` over `store`'s
`DynamoStore`. It is read with one `GetItem` of `USER#<uuid>`, `META`. **It holds no provider's id**:
the identity item points at the user, and the user does not point back.

| Attribute | Type | Holds |
| --- | --- | --- |
| `id` | `S` | The user's id, as in its `pk` |
| `email` | `S` | The user's address, from a claim in the identity provider's session token; refreshed on each login. **From v0.10 it is lower-cased at sign-in** (E0.10-T01-S04, D200): `POST /login` stores the claim in lower case, and **a stored address with a capital is rewritten in lower case at that user's next sign-in** |
| `timeZone` | `S`, `NULL` or absent | An IANA name the user sets, or none: a time is then shown in UTC, labelled (D96). Its shape is checked, 1 to 64 of `A` to `Z`, `a` to `z`, `0` to `9`, `/`, `_`, `-` and `+`; **the API checks the name against its compiled-in database** (D99) before it writes one |
| `admin` | `BOOL` `true`, or absent | From v0.9 (E0.9-T01-S03, D147, 3): `true` while the user is an admin, copied by `POST /login` from the session token's `admin` claim; **absent for every other user**, as on every user item written before v0.9. A store reads it absent or `false` as not an admin, and refuses any other value |

- **The notifier reads a user to find an owned watch's recipient** (E0.7-T03-S02, D104): one
  `GetItem` of `USER#<the watch's owner>`, `META`, in the run's read-only steps, before the
  watch's day is claimed, **and only for an owned watch**: **a v0.6 watch's decision MUST NOT read
  any user item** (D110). The user's `email` is the watch's one recipient, position 1, and its
  `timeZone` is not read for the summary, which takes none (D99). **A user that is not stored, or
  whose item cannot be read, makes the watch an error in the answer, not claimed**, and the other
  watches go on. `GetItem` is in the notifier's deployed role (D101), so no role changes.
- **A store MUST refuse to read a user** whose `id` is not a version 4 UUID in lowercase with
  hyphens or does not give back its `pk`, whose address is not one, whose `timeZone` is empty or
  breaks the shape, or that has a field this table does not list. Its error text hides every word
  that holds an `@` (D92).
- **A write to an existing user is a `PutItem` of the whole item** on the condition that it exists
  and still holds the `email`, `timeZone` and `admin` read (`attribute_exists(pk) AND #email =
  :email`, the `timeZone` as read, `NULL` or absent for none, and `admin` `true` as read, or absent
  or `false` for a user who is not an admin), so that it never makes a user with no identity and
  one write never loses another's field. A failed condition reads the user again,
  at most 4 times in all. The store makes no `UpdateItem` call.

### An identity

**The only item that holds an identity provider's id** (D104): `IDENTITY#clerk|<Clerk user id>`,
`META`. **No response, path, log, error text or other item MAY hold it.** It is read with one
`GetItem`.

| Attribute | Type | Holds |
| --- | --- | --- |
| `provider` | `S` | The provider, as in its `pk`: `clerk` |
| `subject` | `S` | The caller's id at the provider, as in its `pk` |
| `userId` | `S` | The id of the user it points at |

- **A store MUST refuse to read an identity** whose fields do not give back its `pk` and `sk`,
  whose `subject` breaks the rule above, whose `userId` is not a version 4 UUID, or that has a
  field this table does not list. **Its error text names its key as `IDENTITY#..`, never as
  stored, and holds no attribute's name or value**, so that an item typed wrong by hand never
  echoes a provider's id.
- **A user is made in two puts** (D66, D104): the user item on `attribute_not_exists(pk)`, then the
  identity item last, on `attribute_not_exists(pk)`, as the commit point. **An identity that exists
  always has its user**; a user item with no identity, which a call cut off between the puts
  leaves, is never reached from an identity and nothing reads it. A call whose identity put fails
  its condition reads the identity again. **When it points at another user, the call lost the
  race**: it deletes its own user item, with a `DeleteItem` that may fail harmlessly, and gives the
  winner's user id. **When it points at the call's own user, the put landed and the SDK's retry of
  it was refused**, and the call MUST NOT delete that user. A call that finds the identity first
  writes nothing.
- **No item but the identity holds a provider's id, and no item but a user, a watch and the
  retired owner holds an address.**

### An admin

**Written by the API's `POST /login`** (E0.9-T01-S03, D147, 3), by the `account` crate's
`AccountStore::set_admin` over `store`'s `DynamoStore`: `ADMINS`, `USER#<uuid>`, one item for each
user whose last login's session token carried the `admin` claim `true`. **It holds no address and
no provider's id.**

| Attribute | Type | Holds |
| --- | --- | --- |
| `userId` | `S` | The admin's user id, as in its `sk` |

- **Every admin is found with one `Query` on `pk = ADMINS`, `sk` beginning with `USER#`, every
  page** (`AccountStore::admins`), in no promised order, and no scan of the users is made. **The
  notifier reads them from E0.9-T02-S02**, once a run, then each admin's user item for their
  address and time zone, with one `GetItem` each, in the order of their user ids. **It skips an
  entry whose user item is not stored, or whose user is not an admin** (its `admin` cleared, a
  login cut off between the two writes), and counts each one skipped. An admin whose user item
  cannot be read is an error for that admin alone ("The admins' day" above). The rehearsal's watch
  has every readable admin as a recipient, and with none it sends nothing.
- **On every login, the user item's `admin` is written first, and only when it changed; the admin's
  item is then put, with no condition, while the claim is `true`, and deleted, with no condition,
  while it is not**, whether or not the flag changed, so that a login cut off between the two, or
  an item put or deleted by hand, is put right by the user's next login. Deleting one that is not
  stored is no error. A login cut off between them leaves, until the next, the flag set with no
  admin's item, or the flag cleared with the item still stored. **An admin's item is put only once
  its user item is read as stored.**
- **A store MUST refuse to read an admin's item** whose `userId` is not a version 4 UUID in
  lowercase with hyphens or does not give back its `sk`, or that has a field this table does not
  list.
- **An admin whose claim is removed in Clerk keeps their item until their next sign-in** (D147,
  3), and so keeps getting the admins' alerts until then. The API's admin routes decide from the
  token alone, never from this item or the flag.
- `GetItem`, `PutItem`, `DeleteItem` and `Query` are in the API function's deployed role (D47), so
  no role changes.

### A listed user

**Written by the API's `POST /login`** (E0.12-T02-S05, D212, D252), by the `account` crate's
`AccountStore::list_user` over `store`'s `DynamoStore`: `USERS`, `USER#<uuid>`, one item for each
user who has signed in since v0.12, an admin included. **It holds no address and no provider's
id**: a user's address is read from their own user item.

| Attribute | Type | Holds |
| --- | --- | --- |
| `userId` | `S` | The user's id, as in its `sk` |

- **It is put last on every login, with one `PutItem` and no condition**, after the user, the
  identity and the admin's flag and item, so that putting it again changes nothing and a login cut
  off before it is put right by the user's next login. It is never deleted.
- **Every listed user is found with one `Query` on `pk = USERS`, `sk` beginning with `USER#`,
  every page** (`AccountStore::users`), in no promised order, and **no scan of the users is made**.
  **So a user from before v0.12 is listed only after their next sign-in.**
- **`GET /admin/users` reads it**, for an admin who is not acting (D252): the `Query`, then each
  listed user's own item with one `GetItem` each, at most 8 at once, leaving out a user whose item
  is not stored and one whose item marks them an admin.
- **A store MUST refuse to read a listed user's item** whose `userId` is not a version 4 UUID in
  lowercase with hyphens or does not give back its `sk`, or that has a field this table does not
  list.
- `PutItem` and `Query` are in the API function's deployed role (D47), so no role changes.

### The settings

**One item for the instance** (E0.9-T01-S04, D147, 4 and 5): `SETTINGS`, `META`, in the `store`
crate's `settings` module. **It is written only by the API's `PATCH /admin/settings`, from
E0.9-T02-S01**, which replaces it whole with what an admin sent, once the body is checked.

**It is read by the API's admin routes from E0.9-T02-S01, and, from E0.9-T02-S03 (D147, 5, D152),
by three functions more**, each through `SettingsStore::settings`, which is one consistent
`Query`, and none of them writes it:

- **The dispatcher reads it before the watches**, and does not queue a search whose cruise line is
  paused. **When it cannot be read, the dispatcher queues nothing and fails its invocation**,
  logging that and none of the item's content, since queuing every search would un-pause a paused
  line.
- **The API's `POST` and `PATCH /watches` read it once, and only when the write has a new search
  to queue** (the queue-at-once, D113), and do not queue a paused line's search. **When it cannot
  be read, that write queues nothing**, logs it by a code, and answers as it would have; the write
  stays the commit point, and the next day's dispatcher decides.
- **The notifier reads it once a run**, and a summary notes a search with no check whose line is
  paused as not checked because the line is paused (D9). **When it cannot be read, the summaries
  are decided and sent as before**, and the run warns. **The admins' alert reads it too, from
  E0.9-T02-S02** (D147, 4, D152): `reminderDays` sets how often a search that keeps failing is
  told again, and a paused line's search is not decided for the alert at all, so its alert state
  is left as it was. A search's first failing day, a change of its reason and its recovery are
  told whatever `reminderDays` holds, `NULL` too. **When the settings cannot be read, the admins'
  alert is held**: the day is not claimed, nothing is sent to the admins, and no search's alert
  state is stored, so that a paused line's failure is not told as if it were not paused.

| Attribute | Type | Holds |
| --- | --- | --- |
| `reminderDays` | `N` or `NULL` | While a search keeps failing, how often the admins are reminded: a whole number from 1 to 30, where 1 is every day and 2 to 30 is every N days, or `NULL` for never |
| `pausedLines` | `L` of `S` | The names of the paused cruise lines, each as the API writes a line's name, in the `sailing` crate's JSON: `celebrity` or `norwegian`. An empty list when none is paused |

- **No item means the defaults**: `reminderDays` 7 and no line paused, so a fresh instance needs no
  setup step.
- **It is read with one consistent `Query`** on `pk = SETTINGS` and `sk = META`, so that the
  dispatcher's, the API's and the notifier's roles need no action they lack, and **written whole
  by one `PutItem` with no condition**: a write replaces the item, and the last write wins.
- **Both attributes are always written.** A read **MUST refuse, and MUST NOT fall back to the
  defaults for**, an item whose `reminderDays` is not a whole number from 1 to 30 or `NULL`,
  whose `pausedLines` is not a list of strings, that holds an entry that is not a supported line
  or one line twice, that lacks either attribute, or that has an attribute this table does not
  list. A write refuses the same values before any call. Lines are written in the `sailing`
  crate's order of lines.
- **No error text holds the item's content** beyond an attribute's name from this table or a
  supported line's name.
- **The item holds no address**, and no other item is under `SETTINGS`.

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
| A search's latest check | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHECK#`, newest first, limit 1 |
| Whether a day is checked | `GetItem` of `SEARCH#<id>`, `CHECK#<YYYY-MM-DD>` |
| A search's attempt on a day | `GetItem` of `SEARCH#<id>`, `ATTEMPT#<YYYY-MM-DD>` |
| A search's listings | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `LISTED#` |
| A search's listing of one sailing | `GetItem` of `SEARCH#<id>`, `LISTED#<sailing key>` |
| A search's changes on one day | `Query` on `pk = SEARCH#<id>`, `sk` beginning with `CHANGE#<YYYY-MM-DD>#` |
| A search's changes from one day on (E0.12-T02-S03, D247) | `Query`, consistent, on `pk = SEARCH#<id>` and `sk BETWEEN CHANGE#<first day> AND CHANGE$`, every page (`history::Store::changes_since`). **`CHANGE$` is the first key after every `CHANGE#` key**, because `$` (0x24) is the byte after `#` (0x23) in DynamoDB's byte order of the sort key, so the range holds exactly the change items from that day on, and nothing of `CHECK#`, `LISTED#`, `ATTEMPT#`, `ALERT` or `META` |
| A sailing's latest version | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#`, newest first, limit 1 |
| A sailing's versions, oldest first | `Query` on `pk = SAILING#<sailing key>`, `sk` beginning with `V#` |
| A sailing's versions from one number on, oldest first (E0.12-T04-S01, D269) | `Query`, consistent, on `pk = SAILING#<sailing key>` and `sk BETWEEN V#<first, six digits> AND V#999999`, every page (`history::Store::versions_from`). **Six digits sort as their numbers**, so the range holds exactly the versions numbered `first` or higher, and not the `ID` item; a `first` past 999,999 reads nothing |
| A sailing's id, by its key | `GetItem`, consistent, of `SAILING#<sailing key>`, `ID` |
| A sailing, by its id | `GetItem` of `SAILINGID#<uuid>`, `META`, for the key it names; then `GetItem` of that key's `SAILING#<sailing key>`, `ID`. **The sailing is found only when the id item names the same id**, so a leftover lookup never resolves (D143, 2) |
| Every watch | `Query` on `pk = WATCHES`, `sk` beginning with `WATCH#`, every page |
| One watch by its id | `GetItem` of `WATCHES`, `WATCH#<watch id>` |
| A user | `GetItem` of `USER#<uuid>`, `META` |
| The user an identity points at | `GetItem` of `IDENTITY#<provider>\|<id>`, `META`, then `GetItem` of the user it names |
| Every admin | `Query` on `pk = ADMINS`, `sk` beginning with `USER#`, every page |
| Every listed user (E0.12-T02-S05, D252) | `Query`, consistent, on `pk = USERS`, `sk` beginning with `USER#`, every page |
| A watch's day | `GetItem` of `WATCH#<watch id>`, `DAY#<YYYY-MM-DD>` |
| The admins' day | `GetItem` of `OWNER`, `DAY#<YYYY-MM-DD>` |
| A search's alert state | `GetItem` of `SEARCH#<id>`, `ALERT` |
| The settings, for the dispatcher, the API's queue-at-once, and the notifier's summary and admins' alert (E0.9-T02-S02, E0.9-T02-S03) | `Query`, consistent, on `pk = SETTINGS` and `sk = META`; no item is the defaults |
| The caller's watches, for `GET /watches` (E0.7-T03-S01; E0.12-T02-S03, D247) | The user the caller's identity points at (two `GetItem`s, or one when it has none); every watch (the one `Query`, every page), kept to the caller's own; and **the instance's checks, below**, from the same `Query`'s watches |
| A sailing's history, for `GET /sailings/{id}?user={user id}` (E0.8-T01-S02, D125; E0.8-T06-S01, D140) | The user the caller's identity points at, which the query's id MUST name; the sailing by its id, as above; every watch, kept to the caller's own; for each distinct search of theirs on the sailing's line, its listing of the sailing (`history::Store::listing`); and, only if one is found, the sailing's versions, oldest first |
| A watch's sailings, for `GET /sailings?watch={id}` (E0.8-T01-S02, E0.8-T06-S01; E0.12-T02-S03, D247; E0.12-T04-S01, D269) | The user the caller's identity points at (two `GetItem`s); the watch by its id (`GetItem`); **the instance's checks, below**; and for each of its searches, at once with the others: its latest check (`history::Store::latest_check`, **not read again when the instance's checks read it**), **only when that check failed, its checks whole (`history::Store::checks`), for its last read day**, its listings (`history::Store::listings`), each listed sailing's latest version, **or, for one with a `new` or `changed` change in the window, its versions from the oldest that change names on (`history::Store::versions_from`, one bounded `Query`), which give its latest version and its changes' words, and its latest version as well only when that range holds none, which only a corrupt store gives**, each listed sailing's id, by its key (`history::SailingIds::sailing_id`), or none, **and its changes of the last 7 UTC days (`history::Store::changes_since`, one bounded `Query`)**. A sailing's last day of change is its listing's `last_change`, which that read already holds |
| The instance's checks, for `GET /watches` and `GET /sailings?watch={id}` (E0.12-T02-S03, D247) | The settings, as above; every watch, which `GET /watches` reads anyway and `GET /sailings?watch={id}` reads for this alone, for its distinct searches (`checker::days_searches_of`); and for each search whose line is not paused, its latest check (`history::Store::latest_check`), at once, at most 8 at a time. The newest day among them is `lastCheckDay`. No scan, no alert state and no write |
| Every search's standing, for `GET /admin/searches` (E0.9-T02-S01, D152) | The settings, as above; every watch, for its distinct searches (`checker::days_searches`); and for each search, its checks, oldest first (`history::Store::checks`), from which its latest check, whether it is failing, since when, and its last read day are decided. No alert state is read |
| Each line's use today, for `GET /admin/lines` (E0.9-T02-S01, D152) | The settings, as above; every watch, for its distinct searches; and for each search, its latest check (`history::Store::latest_check`), counted when its day is the function's current UTC day |
| The settings, for `GET /admin/settings` (E0.9-T02-S01) | The settings, as above, alone |
| The users who are not admins, for `GET /admin/users` (E0.12-T02-S05, D252) | Every listed user, as above; then each one's user item (`GetItem` of `USER#<uuid>`, `META`), at once, at most 8 at a time. No identity and no admin's item is read |
| The check of `X-Act-As` (E0.12-T02-S05, D252) | Only for an admin's token and a value that is one user id: the user the admin's identity points at (two `GetItem`s), then the named user's item (one `GetItem`). The route then reads as the acted user, as above, with no read of an identity of theirs |

**The API's sailings' routes only read** (E0.8-T01-S02, D120): each of their reads is one of the
`GetItem`s and `Query`s above, which the API function's role already holds, and they MUST NOT
write an item. **A sailing's versions MUST be read only once the caller's own listing of it is
found**, so that no read is made for a sailing the caller may not see. **The sailing key in a
sailing's reads is the one its id's lookup names**, once the id item names the same id; an id that
is not a UUIDv4 in lowercase with hyphens is answered the one 404 (D113) before any read of the
history. **`GET /sailings/{line}/{ship}/{date}` is no longer a route** (D140, 3): it is answered
the one 404, with no redirect.

**The API's admin routes only read, but for `PATCH /admin/settings`** (E0.9-T02-S01, D147): each of
their reads is one of the `Query`s above, which the API function's role already holds, and
`PATCH /admin/settings` makes one write, the settings' `PutItem`, and no read. **Each reads only
once the caller is found an admin**, from the token alone, and none reads an identity, an admin's
item or a search's alert state; only `GET /admin/users` (E0.12-T02-S05) reads the listed users and
their user items. **While an admin acts as another user, every admin route is the one 404 and
reads nothing beyond the check of `X-Act-As`** (D252).
