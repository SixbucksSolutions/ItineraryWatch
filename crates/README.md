# The Rust workspace

RFC 2119 keywords; the capitals are load-bearing.

**ItineraryWatch's backend is written in Rust (D35) and runs on AWS Lambda (D34)**, on the
`provided.al2023` runtime on arm64. This Cargo workspace holds its crates.

| Crate | What it holds |
| --- | --- |
| `account` | The users and their identities (E0.7-T01-S02, D17, D66, D92, D104), with no AWS dependency: `UserId`, a version 4 UUID of RFC 9562's variant in lowercase with hyphens, checked by the `watch` crate's `parse_uuid_v4` and `is_uuid_v4` (`random` makes one, `parse` refuses any other version or variant, uppercase, braces, a URN and no hyphens, and it converts to and from `uuid::Uuid`); `User`, its id, its `watch::EmailAddress` (whose `Debug` hides it), a `TimeZone`, an IANA name checked for its shape only, or none (a time is then shown in UTC, labelled, D96), and since E0.9-T01-S03 its admin flag (`is_admin`, `with_admin`; D147), the attribute `admin` written only while `true`, a user item without it read as not an admin; `Identity`, a `Provider` (`clerk`) and a `Subject`, the caller's id at it, **held in the identity item only**, whose `Debug` is `Subject(..)`, which has no `Display` and which is read only through `expose()`, and which holds no `#` or `\|`; and `IdentityRecord`, the identity item. The `AccountStore` trait holds `user_for_identity`, `user`, `make_user` (the user first and the identity item last, as the commit point; `MadeUser::Existing` gives the id of an identity that already has a user), `refresh_email`, `set_time_zone`, `set_admin` (the user's flag first, then the admins' item `ADMINS`, `USER#<uuid>` put or deleted on every call, so that the next call puts right one cut off between them), `admins` (the ids the admins' items name, from one `Query`), and since E0.12-T02-S05 (D252) `list_user` (the users' item `USERS`, `USER#<uuid>`, holding the user's id only, put with no condition, last on every login) and `users` (the ids the users' items name, from one `Query`), whose reads MUST be strongly consistent and whose writes to a user never make one. `MemoryAccountStore` is the in-memory one, where a users' item counts as one write, which a test can cut off after n writes to leave a user item with no identity, and whose `remove_user` leaves an identity pointing at a missing user, which `user_for_identity` answers with an error, as the table's store does (D108) |
| `alert` | The admins' alert (E0.6-T01-S02, E0.9-T02-S02, D9, D96, D147): `AlertState`, a search's alert state in the JSON `docs/history-table.md` gives for it, which the `watch` crate stores (`failing`, `reason`, `since`, `lastTold`, `lastDay`, every field always written, any other field refused; any combination of them but not failing with the other three `null`, or failing with all three set and in order, is refused on read), and `AlertReason`, a D9 reason or `no_check`. `decide` takes one UTC day, a search's line and URL, its stored state (`None` is a healthy search never decided) and its check for the day (`None` is no check, which counts as failing, `no_check`), and gives `Decision::Decided`, the new state and an `Alert` or none, or `Decision::AlreadyDecided` with the stored state unchanged when the day is equal to or before its `lastDay`, so a second run of the notifier sends nothing; a check for another day than the day is an error. It takes a `Reminders` too, from the settings' `reminderDays` (`Reminders::from_days`, E0.9-T02-S02, D147, 4): `Every(n)`, 1 every day and 2 to 30 every n days, or `Never`, `Reminders::DEFAULT` being every 7 days, D96's rule: an alert on the first failing day, on a day the reason changes, every n days after the admins were last told while it keeps failing (with 7, told on 2026-12-03, reminded on 2026-12-10, 8 days failing, both counted, and not on 2026-12-09), and on recovery, with how long it failed; under `Never`, the first failing day, a change of reason and the recovery are still told. `render` makes one email of a day's alerts, a subject (`ItineraryWatch: 2 search alerts on 2026-12-03`) and a plain-text body, or `None` for no alert, with each check's time as `2026-12-03 11:00am CET` in an admin's `Zone`, or `2026-12-03 10:00am UTC`, labelled, for `None` (D67). A failure's `detail` goes in that email only, and MUST NOT reach a log or a function's answer (D92). **Its time zones come from `jiff` with the IANA database compiled in** and none of its features that read the system's zone database, which Lambda's runtime may lack; the workspace's `Cargo.toml` says how, and a test fails if one is turned on, in any crate of the build. It is pure: no request, store, clock or environment |
| `api-lambda` | The API Lambda function (E0.7-T02-S01, E0.7-T03-S01, E0.8-T01-S02, E0.8-T04-S01, E0.8-T06-S01, E0.9-T02-S01, D104, D106, D108, D112, D120, D139, D143), behind an API Gateway HTTP API with payload format 2.0 (`ApiRequest::from_event`, `ApiResponse::to_event`): `POST /login`, the caller's user, found through its identity or made, its address brought up to the claim's address in lower case (E0.10-T01-S04, D200), and marked an admin or not from the token's `admin` claim (E0.9-T01-S03, D147), answered with `admin`, a boolean; `GET` and `PATCH /users/{id}`, the caller's own user and its time zone, checked against jiff's compiled-in IANA database; and `GET` and `POST /watches` and `GET`, `PATCH` and `DELETE /watches/{id}`, the caller's own watches as `watch::OwnedWatchStore` keeps them, each URL checked by its line's adapter (`checker::line_search_id`), and a search no watch held before queued at once through `dispatcher-lambda`'s `Queue`, **unless its cruise line is paused** (E0.9-T02-S03, D152: the settings are read with one call, and only when a search is new; unreadable, they queue nothing and the write stands); and, read from the history alone, `GET /sailings/{id}?user={id}`, a sailing by its `UUIDv4` id (D140), found through its lookup only when its id item names the same id, the caller's own user id in the query so that the browser caches each user's answer apart (D125), the sailing's id, its versions, what changed between each and the one before in `summary::differences`' words, and the caller's listings of it, answered only to a caller one of whose watches holds a search that has listed it and cached by the browser until the next 12:00 UTC, and `GET /sailings?watch={id}`, each of the caller's watch's searches with its latest check and the sailings it has listed, each with its id or `null`; `/sailings/{line}/{ship}/{date}` is no route since E0.8-T06-S01, the one 404 with no redirect; and, for an admin only, each after `Api::admin`'s check (E0.9-T02-S01, D147, D152), `GET /admin/searches`, every search the watches hold, failing first, with its standing from its checks, `GET /admin/lines`, each line's checks, requests and time today with its adapter's caps, `GET` and `PATCH /admin/settings`, the instance's settings, read and replaced whole, and `GET /admin/users` (E0.12-T02-S05, D252), the users who are not admins, by id and address, sorted by address. **`X-Act-As: <user id>` lets an admin act as a user who is not one** (E0.12-T02-S05, D212, D252), checked in one place on every request (`Api::acting`): anything else is the one 404, the admin routes and `POST /login` are the one 404 while acting, every other route answers as the acted user, and the log line names the two user ids. `Verifier` checks Clerk's session token from the `Authorization` header with no network call: RS256 by the configured PEM key through `jsonwebtoken` on aws-lc-rs, the issuer exactly, 5 seconds' leeway on `exp`, `nbf` and `iat`, `azp` one of the configured origins and `sts` `active`; its `admin` claim makes an admin only when it is the JSON value `true` (`Caller::is_admin`), and no value of it refuses a token. Its configuration is `ITINERARYWATCH_TABLE`, three `ITINERARYWATCH_CLERK_` variables and `ITINERARYWATCH_QUEUE_URL` (`config_from`), its stores `store::DynamoStore` as the `account::AccountStore`, the `watch::OwnedWatchStore`, the `history::Store` it only reads and, since E0.9-T02-S03, the `store::SettingsStore` (`Api::handle`'s `settings`, after the queue), and its queue `dispatcher_lambda::SqsQueue`, all five held to one deadline a request, 20 seconds from its start (`REQUEST_DEADLINE`). `OPTIONS` on every path, an unknown one included, is the CORS preflight's 204, before anything else (D127, D152). It serves no page: `/` is no route, so every method on it but `OPTIONS` is the one 404 an unknown path gets (D139). The warming ping, exactly `{"warm":true}` (`WARMING_PING`, `Payload::read`), which the stack's schedule sends every 3 minutes, is answered at once after the configuration's check and is not logged as a request (D129). The application stack deploys it as `itinerarywatch-api` (E0.7-T04-S02, `infra/README.md`) |
| `celebrity` | The Celebrity adapter (E0.3-T02-S01): a Celebrity search URL in, its `cruiseSearch` GraphQL query (D24) asked one page of 24 cruises after another, at most 5 pages (D57), with the search's sort and the market stated in headers (D33, D50), and every sailing out as a `sailing::Sailing` with its days and their stops (D59), or a failure with its reason (D9), with the market checked on every sailing, each sailing's own itinerary code checked against its cruise's, and its cruise's `sailingNights` checked against its days less one, a day of several stops counting as one (D61, E0.5-T01-S03). A search of more than 120 cruises is `incomplete`. A search's canonical form (E0.4-T02-S02) is `celebrity:country=USA&currency=USD&search=` and the filters as sent, from the same parse as the read: the `sort`, ignored parameters such as `utm_*`, and an absent market's spelling are left out, and the filters are never reordered. `examples/read_once.rs` reads one search through the adapter with one real request per page, and MUST NOT be run in a loop |
| `checker` | The check routine (E0.4-T02-S02): `check_search` checks one search for a given UTC day, with the time from a `Clock` (`SystemClock` for the Lambda function), through its line's adapter and a `Fetch`, and records it with `history::record_check` in any `history::Store`. It is refused before any request when the day is already checked or is not after the last successful check; a failed read is recorded as a check (D9). **Since E0.9-T02-S03 (D147, 5) it times the adapter's read, and records the time in whole milliseconds as the check's `elapsedMs`, read or failed**, from the `Clock`'s new `monotonic` reading, which `SystemClock` gives and a closure clock, as the tests and the rehearsal use, does not, leaving the check with none. `search_id` is the search's id, the SHA-256 of its adapter's canonical form in lowercase hex (`docs/history-table.md`). Since E0.7-T01-S04 (D104) it also gives the day's searches from the watches: `days_searches` reads every watch through a `watch::WatchStore` and gives every distinct search, by id, with its line and URL, in the order of its id, the least URL in byte order kept where two watches hold one search, beside each URL its adapter refuses (named by its watch's id) and each unreadable watch, neither of which stops the rest; `claim_attempt` claims a search's attempt for a UTC day before its read, a claim lost being no error; and `all_checked` is true only when every one of the day's searches has its check for the day stored, attempts not counting, so that a check finishing while another line's read runs never starts the notifier early. `adapter_of` and `line_search_id` are the one place a URL is mapped to its adapter and id, which `checker-lambda` uses too. It makes no request of its own and reads no clock but the `Clock` it is given `days_searches_of` (E0.12-T02-S03) is `days_searches` for the watches a caller has read already, so that the API reads the one `WATCHES` query once. |
| `checker-lambda` | The checker Lambda function (E0.4-T03-S01, E0.5-T03-S01, E0.7-T02-S02, E0.7-T04-S01): each invocation checks one search of the watches, inside `spawn_blocking` (D50), through `checker::check_search` with the adapter of the search's line, `CelebrityAdapter` or, through `NorwegianAdapter::read_with_cache`, the Norwegian adapter, with that line's real `ReqwestFetch` (`LineFetch`), `checker::SystemClock` and `store::DynamoStore`, for the UTC day the clock reads as the invocation starts, after putting the search's `META` item. **Three payloads.** **An SQS event**, `{"Records": [one record]}` whose body is `{"searchId": "<64 hex>"}`, from the checks queue: a message sent on an earlier UTC day is dropped unread (`stale`), the day's searches are read from the watches, **a message naming an id no watch holds is dropped unread and unclaimed**, else the search's attempt is claimed (a claim lost reads nothing more), its `META` item put and the check made with the check item last, and **only when that invocation stored the day's check**, `checker::all_checked` is asked and, when true, the notifier is invoked asynchronously (`InvocationType::Event`, payload `{}`) **only while the UTC day is still the one checked** (D113); a failed invoke is logged and answered, never an error. It returns `{"day", "searchId", "outcome", "search", "error", "notifier"}` and an `error` outcome fails the invocation, for the dead-letter queue, **after setting its message's visibility to 0** through `ITINERARYWATCH_QUEUE_URL` (D117), as a refused event or configuration does, so that its line's FIFO group is free at once. **`{"list": "searches"}`** returns the day's searches' ids and cruise lines, and no URL. **`{"searchId": "<64 hex>"}`**, a run by hand, checks that search of the watches with no claim and no notifier (D108), and returns `{"day", "searchId", "searches": [...]}`, its one search `checked` with its check and changes, `already_checked`, `not_after_last_success` or an `error` with its kind and sentence, and, for a Norwegian read, each response's cache values as `responses` and `droppedOutsideMonths` (D90). Any other payload is refused before any check. The stack deploys it as `itinerarywatch-checker`, triggered by the checks queue, and `.github/workflows/check-run.yml` invokes it by hand, once for each of the day's searches |
| `dispatcher-lambda` | The dispatcher Lambda function (E0.7-T02-S02, E0.7-T04-S01, D104, D112), deployed as `itinerarywatch-dispatcher` and run once a day by its schedule: its payload is exactly `{}`, and for the UTC day the clock reads it sends one FIFO message a distinct search of the watches (`checker::days_searches`), body `{"searchId":"<64 hex>"}`, `MessageGroupId` the cruise line's name (`celebrity`, `norwegian`) and `MessageDeduplicationId` `<YYYY-MM-DD>-<search id>`, in batches of at most 10 behind the `Queue` trait, which `api-lambda` shares with `queue_searches` and `is_fifo_queue_url` (E0.7-T03-S01); `SqsQueue` is the real one, SQS's `SendMessageBatch` through `aws-sdk-sqs`, bounded by the checker's constants, and by a deadline when it is given one (`with_deadline`, `DEADLINE_CODE`). A failed entry or batch is reported by search id and error code and the rest are sent. It needs `ITINERARYWATCH_TABLE` and `ITINERARYWATCH_QUEUE_URL`, returns `{"day", "searches", "paused", "queued", "failed", "refusedUrls", "unreadableWatches"}`, and fails when it queued fewer than the searches it meant to queue (D112), or when a watch item could not be read or a watch's search URL was refused (D117), in either case after sending every one it can. **Since E0.9-T02-S03 (D147, 5, D152) it reads the instance's settings first, and does not queue a search whose cruise line is paused**, counting it in `paused` and not as a failure; **when the settings cannot be read it queues nothing and fails**, logging only that |
| `history-lambda` | The history Lambda function (E0.4-T03-S02, E0.7-T02-S02): each invocation reads one page of the day's searches' history with `history_view::history_of` from `store::DynamoStore` over the data table, on the blocking pool, and returns it in `history-view`'s JSON with `"next"`. The searches are every distinct search the watches hold (`checker::days_searches`, in the order of their ids), at most 10 a page (`PAGE_SIZE`), from the payload `{}` (the first page) or `{"after": "<search id>"}` (the page after that id); `next` is the page's last id when more follow, else `null`. Its table comes from `ITINERARYWATCH_TABLE` alone, read by `checker_lambda::table_config`; `ITINERARYWATCH_SEARCHES` is no longer required. It writes nothing, and reads with `Query` only. The stack deploys it as `itinerarywatch-history`, and `.github/workflows/history-show.yml` invokes it |
| `history-view` | The history as the rehearsal and the history function return it (E0.4-T03-S02): `history_of` reads, through four of `history::Store`'s methods only, each a `Query` over `DynamoDB`, each search's last successful day, checks, listings (with their first and last listed days, D76) and changes, and every sailing those searches listed, once, with its versions, in one JSON shape. It writes nothing, and its tests run over `history::MemoryStore` |
| `history` | The sailing history and its comparison (E0.4-T01-S01, D10, D11, D66, D75): `compare`, a pure function from a search's state (the day of its last successful check and its listings, each with the version it last saw and the spans it was listed), the latest versions of the sailings a check read, the versions the search saw where they are not the latest, and the check's outcome, to the writes that record it: new versions, listings, changes `new`, `changed` or `removed`, and the check, last, which `check_record` builds for a caller that returns it. A sailing is `changed` for a search only when its record differs by content from the version that search saw (D75), and `compare` returns an error rather than guess when that version is missing. A search's first successful check is its baseline and reports nothing; a failed check stores only its check (D9). The `Store` trait holds the reads and writes, whose reads of a search's state and of versions MUST be strongly consistent; `MemoryStore` is the in-memory one, which a test can cut off after a given number of writes; `Store::changes_since` (E0.12-T02-S03, D247) reads a search's changes from one day on, with a default built on `changes`, and `Store::versions_from` (E0.12-T04-S01, D269) a sailing's versions from one number on, with a default built on `versions`, each of which a store over a table SHOULD override with one bounded `Query`, as `store::DynamoStore` does and `MemoryStore` reads its range; and `record_check` refuses a day already checked, then writes in order, the check only if none exists for its day. `AttemptStore`, a `Store` that also claims a search's attempt for a UTC day once (`Attempt`, `AttemptClaim`, E0.7-T01-S04), is implemented by `MemoryStore`, where a claim counts as a write, and by `store::DynamoStore`. Its rustdoc says how the writes' order and keys let the next check finish one cut off halfway, on the same UTC day or a later one, with no duplicate version or change. `Store` also has three narrower reads for `api-lambda`'s sailings' routes (E0.8-T01-S02): `listing`, one search's listing of one sailing; `listings`, a search's listings without its checks; and `latest_check`, its check of the latest day; each with a default built on `search_state` or `checks`, which `MemoryStore` and `store::DynamoStore` override. Since E0.8-T06-S01 (D140, D143) each sailing has one random `UUIDv4` id, made once by `ensure_sailing_id`, D104's identity pattern over a `SailingIdStore` (the id item read consistently, a new id's lookup put on `attribute_not_exists(pk)`, then its id item on the same condition as the commit point, and a writer that loses using the winner's id and deleting its own lookup), and found by `sailing_by_id` only when the id item names the same id, so that a leftover lookup never resolves; `record_check` makes the ids of every sailing a read check lists before its other writes, so that an id that cannot be made fails the check's write; `MemoryStore` implements `SailingIds` and `SailingIdStore`, and its `race_next_sailing_id` (`IdRace`) lets a test interleave a second first writer. It makes no request and reads no clock |
| `http-check` | A binary of one-request checks of the Rust HTTP client (D35, E0.2-T02-S02): a TLS fingerprint echo, Akamai's echo, and one search per cruise line, each on a chosen TLS backend. Its record, with the client chosen and why: [`docs/research/rust-http-client.md`](../docs/research/rust-http-client.md) |
| `norwegian` | The Norwegian adapter (E0.5-T02-S01, D89): a `/vacations` search URL in, the search, a sailings call for each itinerary and an events call for each of its sailings in the search's months out, one after another, at most 49 requests within a 780-second deadline, and every sailing of the search, with its days from its events, out as the common record (D57, D59), or a failure with its reason (D9). The market (D33) is checked on every response, the filters' echo, the durations and each sailing's nights, dates and `sailingEventSequence` are checked, a sailing outside the search's months is dropped and counted, and `read_with_cache` reports every response's `cdn-cache` and `x-envoy-upstream-service-time`, which a failure's detail also ends with. v0.2's reader (E0.2-T03-S02), `read`, its `Fetch` trait and its tests were removed in E0.5-T03-S02 when the probe moved to the adapter: the crate's one way to read a search is the adapter, and it uses `sailing`'s `Fetch`, `FetchError`, `HttpRequest` and `HttpResponse`, which it re-exports as `celebrity` does. A search's canonical form (E0.5-T01-S02), from `canonical_search`, is `norwegian:destinations=<D>&dates=<T>&durations=<U>` in that order, each value as the URL gives it, encoded as the request encodes it, from the same parse as the request: the `sort`, ignored tracking parameters such as `utm_*`, the fragment and the parameters' order are left out, and the values are never reordered, split or changed in case. `fixtures/norwegian/search-urls.json` is run by its test and by `infra/`'s Python mirror. `examples/read_once.rs` reads one search live through the adapter |
| `notifier-lambda` | The notifier Lambda function (E0.6-T02-S01, E0.7-T03-S02, D6, D7, D9, D92, D96, D99, D103, D104): its payload, exactly `{}` for the day's run or `{"rehearsal": n}`, `n` from 1 to 4, and nothing else (`mode`), refused before anything is read; `notify` decides each watch on its own, matching each of its URLs to one of the day's searches by id (its line's adapter's canonical form, then `checker::search_id`) or noting it not checked, reading the day's checks, changes and the versions they name, making the summary with `summary::summarize_with_links` (each sailing's history page URL, by its id read from the data table's id item, after its line when `ITINERARYWATCH_WEB_ORIGIN` is set, in a rehearsal too, and none for a sailing with no id there, which the run warns of, E0.8-T06-S01, D141, D143), then claiming the watch's day and sending to each recipient in order through the `Mailer` trait, and recording `sent`, `send_failed` (a summary tried and no send worked), `quiet` or `failures_only`, **an owned watch's one recipient being its owner's user, read through `account::AccountStore` (one `GetItem`), and a v0.6 watch's own recipients with no user read**; **since E0.9-T02-S03 (D152) it reads the instance's settings once a run and takes them as a `Result<store::Settings, String>`, noting a paused line's search with no check as paused in a summary; with settings it could not read, it decides and sends as before and warns**; then the admins' alert (E0.9-T02-S02, D147, D152, D153): the admins read once (`read_admins`, one `Query` on `ADMINS`, then each admin's user item, skipping a missing or non-admin user), each of the day's searches but a paused line's decided with `alert::decide` at the settings' reminder interval, the day's alerts rendered in each admin's own zone, the admins' day claimed, the email sent to each admin at most once a UTC day, and each search's state stored, an alerting one only once SES accepted the email to every admin; with no admin, or with settings it could not read, the alert is held, nothing is claimed or sent to the admins, and no state is stored. `SesMailer` is the real `Mailer`, SES v2's `SendEmail` with the AWS SDK for Rust (`aws-sdk-sesv2`), plain text from `ITINERARYWATCH_SENDER`, bounded by the checker's constants. Since E0.7-T02-S02 the day's run reads the day's searches from the watches (`days_run`, `checker::days_searches`) and no longer needs `ITINERARYWATCH_SEARCHES`. A rehearsal reads `itinerarywatch-rehearsal` for the step's day and decides one watch fixed in code, sending to every admin only, and to no one with no admin, every subject starting with `Rehearsal:` and a space. Its answer, `NotifierResponse`, and its log lines hold no address, no body and no failure's detail. The application stack deploys it (E0.6-T03-S01), and `summary-run.yml` runs it by hand |
| `rehearsal-lambda` | The rehearsal Lambda function (E0.4-T03-S02, E0.6-T01-S04): each invocation runs one step, `{"step": n}` with `n` from 1 to 4 and nothing else, as one check of each of two fixed searches, Terry's Celebrity search (`REHEARSAL_CELEBRITY_URL`, D2) and then his Norwegian one (`REHEARSAL_NORWEGIAN_URL`), through `checker_lambda::check_one_reporting`, with a `Fetch` for each that answers the adapter's expected requests from the step's responses, Celebrity's in `fixtures/celebrity/rehearsal/` and Norwegian's, derived from the recordings of 2026-11-30, in `fixtures/norwegian/rehearsal/`, compiled into the binary, and never reaches the network, on a simulated UTC day (step `n` on 2026-12-0`n`, Celebrity read at 10:00 UTC and Norwegian at 10:15 UTC, D91), into `itinerarywatch-rehearsal` only, fixed in code. Step 1 empties that table first. It returns the step, its day, how many items step 1 deleted, each search's outcome in the checker's JSON as `outcomes` (Celebrity's first), and the searches' history in `history-view`'s JSON. The stack deploys it as `itinerarywatch-rehearsal`, and `.github/workflows/rehearsal-run.yml` invokes it |
| `report` | The vocabulary the crates share, ported from v0.1's `report.ts` (removed with v0.1's Worker in E0.2-T02-S03) with its JSON wire format unchanged: `CruiseLine`, the D9 `FailureReason` and `redirect_sentence`, which the adapters use, and v0.1's `ProbeReport`, which no crate makes since the probe's Norwegian half moved to the adapter (E0.5-T03-S02), kept so that v0.1's wire format still reads |
| `sailing` | The common sailing record and the adapter interface (E0.3-T01-S02, D57), in D5's terms and no cruise line's: a sailing's cruise line, ship, departure date, itinerary and days. Each day holds an ordered list of one or more stops (E0.3-T01-S03, D59): a port with its local arrival and departure times, scenic cruising with its local start and end times, each time absent when the line does not list it, or a day at sea, which MUST be the day's only stop and is refused beside another, on build and on read. Two records with the same days and stops, in the same order, compare equal (D10), a sailing is identified by its line, ship and departure date (D11), and an adapter returns every sailing of a search or a failure with its reason (D9), and gives a search's canonical form, which two URLs share exactly when it reads them as the same search (E0.4-T02-S02). It holds no cruise line's code and makes no request |
| `store` | The history's and the watches' DynamoDB store (E0.4-T02-S01, E0.6-T01-S03, D37, D66, D75, D96): `DynamoStore`, the `history` crate's `Store` and the `watch` crate's `WatchStore` over one table in [`docs/history-table.md`](../docs/history-table.md)'s layout, through a client its caller builds, so that it holds no credential of its own and never builds one, and the search's `META` item, and `delete_every_item` (which empties every kind of item, a sailing's id and its lookup included), its one `Scan`, with which the rehearsal's step 1 empties its own table and which MUST NOT be called on another. Every read is consistent and every query reads every page but the one for the latest version, which asks for one item; a version is put on the condition that its number holds no other record, and the check only if none is stored for its day. `encode_sailing_key` and `decode_sailing_key` write and parse a sailing key in a table key, one pass each. Its methods run the SDK on a Tokio runtime's handle, and MUST be called from outside that runtime's async context, such as from `spawn_blocking`. A store given a deadline (`with_deadline`, E0.7-T04-S02) makes no call once it has passed, and cuts a call still running at it, each as the SDK's timeout error (`DEADLINE_PASSED`). It reads the watch items (`WATCHES`, `WATCH#<id>`, a v0.6 watch's or an owned one's), each on its own, giving one whose id or fields break the `watch` crate's rules or do not give back its keys as an `UnreadableWatch` in its place, with every `@` word hidden, and the others still read (the retired owner's item, `OWNER`, `META`, is no longer read, E0.9-T02-S02); implements `OwnedWatchStore` in `store/src/watch_writes.rs` (E0.7-T01-S03): a `PutItem` that makes a watch on `attribute_not_exists(pk)`, with an id the API made, a `PutItem` that replaces one and a `DeleteItem`, each on `attribute_exists(pk) AND #owner = :owner`, and a consistent `GetItem`, no other action; claims a watch's day (`WATCH#<id>`, `DAY#<YYYY-MM-DD>`) and the admins' day (`OWNER`, `DAY#<YYYY-MM-DD>`, E0.6-T02-S01's owner's day, E0.9-T02-S02) with `attribute_not_exists(pk)` and writes each one's result once by a conditioned `PutItem`, through the same two helpers, so that the store still makes only the history's four calls; and keeps each search's alert state at `SEARCH#<id>`, `ALERT`, which no history read picks up. Since E0.7-T01-S04 it claims a search's attempt (`src/attempts.rs`) at `SEARCH#<id>`, `ATTEMPT#<YYYY-MM-DD>`, with `attribute_not_exists(pk)`, reading the stored one back when the claim is lost, which no history read picks up either. It is also the `account` crate's `AccountStore` (E0.7-T01-S02, `src/accounts.rs`): a user at `USER#<uuid>`, `META` and an identity at `IDENTITY#<provider>\|<id>`, `META`, each put on `attribute_not_exists(pk)`, the identity last as the commit point, a write to a user a conditioned `PutItem` of the whole item, its condition holding the address, time zone and admin flag read, an admin's item at `ADMINS`, `USER#<uuid>` put with no condition and deleted with none, the admins read with one `Query` (E0.9-T01-S03, D147), a listed user's item at `USERS`, `USER#<uuid>`, holding the user's id only, put with no condition and the listed users read with one `Query` (E0.12-T02-S05, D252), and no error text holding an address or a provider's id. Its `Store::listing` is one `GetItem` of `LISTED#<sailing key>`, and `Store::latest_check` one `Query` on `CHECK#` newest first with a limit of 1, as a sailing's latest version is (E0.8-T01-S02). **`Store::changes_since` (E0.12-T02-S03, D247, D249) is one consistent, paged `Query` on `pk = SEARCH#<id>` and `sk BETWEEN CHANGE#<first day> AND CHANGE$`**, in place of every change a search has reported. **`CHANGE$` is the first key after every `CHANGE#` key**, because `$` (0x24) is the byte after `#` (0x23) in DynamoDB's byte order of the sort key, so the range holds exactly the change items from that day on, and nothing of `CHECK#`, `LISTED#`, `ATTEMPT#`, `ALERT` or `META`. Its unit test (`the_changes_since_range_holds_every_change_from_its_day_and_no_other_item`) holds the bounds against each of those keys, and its store test (`a_dynamodb_stores_changes_since_agree_with_its_changes`, in `tests/store_api/reads.rs`) holds the answer against `Store::changes` over DynamoDB Local, which CI's Rust job runs (`.github/workflows/rust.yml`: its `dynamodb` service and `ITINERARYWATCH_DYNAMODB_LOCAL`, a value `CI` makes required, so the test cannot be skipped there). **`Store::versions_from` (E0.12-T04-S01, D269) is one consistent, paged `Query` on `pk = SAILING#<sailing key>` and `sk BETWEEN V#<first, six digits> AND V#999999`**, in place of every version a sailing has had: six digits sort as their numbers, so the range holds exactly the versions numbered `first` or higher and not the sailing's `ID` item, and a `first` past `MAX_VERSION` reads nothing and makes no request. Its unit test (`the_versions_from_range_holds_every_version_from_its_number_and_no_other_item`) holds the bounds, and its store test (`a_dynamodb_stores_versions_from_agree_with_its_versions`) holds the answer against `Store::versions` over DynamoDB Local, a `first` above every version and one above `MAX_VERSION` among them. Since E0.8-T06-S01 (`src/sailing_ids.rs`, D143) it implements `history::SailingIds` and `history::SailingIdStore` over a sailing's id item (`SAILING#<sailing key>`, `ID`) and its lookup (`SAILINGID#<uuid>`, `META`), each read by a consistent `GetItem` and refused unless its keys, its key and its id, a `UUIDv4` in lowercase with hyphens, agree, each put on `attribute_not_exists(pk)` and a lookup deleted with no condition. Since E0.9-T01-S04 (`src/settings.rs`, D147) it holds the instance's settings, one item at `SETTINGS`, `META`: `Settings`, whose `reminder_days` is `Some(1..=30)` or `None` for never and whose paused lines are `CruiseLine`s, valid by construction (`Settings::new` and `Settings::from_json` refuse a reminder out of range or not whole, an unsupported or repeated line, and a missing, mistyped or unlisted field, with a `SettingsError` that holds none of the input); the `SettingsStore` trait, whose `settings` is the stored item or `Settings::default()` (7 days, none paused) when none is stored and an error, never the defaults, when it is invalid, and whose `put_settings` replaces it whole; `DynamoStore` implements it with one consistent `Query` on `pk = SETTINGS` and `sk = META` and one `PutItem` with no condition; and `MemorySettingsStore` is the in-memory one, which keeps the item and so tests its shape and its checks. Since E0.9-T02-S01 to S03 it is read by the dispatcher, the API's queue-at-once and admin routes, and the notifier, and written by the API's `PATCH /admin/settings` alone |
| `summary` | A watch's daily summary (E0.6-T01-S01, D6, D7, D9, D67, D96): `summarize`, a pure function from a watch's title, a UTC day and, for each of the watch's searches in order, its line, its URL and what the day holds for it (not a search the checker checks, no check, a failed check with its D9 reason, or a read with the day's changes, each with the records of the versions it names), to the email's subject and plain text, or `None` when no search was read with a change, so that a quiet day or a failure alone emails no user (D7, D9). `summarize_with_links` takes `SailingLinks` as well (E0.8-T01-S03, E0.8-T06-S01, D120, D141): a `WebOrigin` and each sailing's id; each sailing's line, a removed one's included, is then followed by its history page's URL on a line of its own, `<origin>/sailings/<id>`, the id a `UUIDv4` in lowercase with hyphens, and a sailing whose id it does not hold gets no URL; `WebOrigin::parse` accepts only an `https` origin, dropping one trailing `/`; with no origin the text is exactly `summarize`'s. Each read search gets a section headed by its line and the watch's own search URL, written out in full, its changes in words, changed, then new, then removed: a new or removed sailing with its dates and itinerary, and a changed one's itinerary, days and stops added or removed, each time changed with its old and new, and stops reordered, a day of several stops (D59) stop by stop; each search not read is listed under "Not checked today:" with a few words for why, never a failure's detail; **a search with no check whose cruise line is paused (`SearchStatus::Paused`, E0.9-T02-S03, D152) is listed as "not checked today (checks of this cruise line are paused)."**. Dates are `YYYY-MM-DD` and times `h:mm` then `am` or `pm` (D67); it shows no check's time, only the UTC day, so that it takes no time zone and one text serves every recipient. It refuses, with a `SummaryError`, input that does not hold together, such as two searches of one line, a title or URL holding a control character such as a newline, or a change's record missing. Its words for a changed sailing's differences are public too (`differences`), so that `api-lambda`'s sailing history says a change as a summary does. It makes no request and reads no store, clock or environment |
| `utc` | The one UTC formatter (E0.4-T01-S02): `utc::iso8601` writes a `SystemTime` as `YYYY-MM-DDTHH:MM:SSZ` in whole seconds, without a time crate, for `http-check`'s request times. It depends on nothing, so any crate MAY use it |
| `watch` | The watches and what the notifier keeps about them (E0.6-T01-S03, D2, D9, D92, D96), with no AWS dependency: `Watch` (an id of 1 to 64 of `a-z`, `0-9` and `-`, a title, at least one search and at most one for a line, each `https` on the line's own site, and an `Audience`: **an owned watch, from E0.7-T01-S03 (D104), has a `UUIDv4` id (`WatchId::random` makes one) and an `owner` UUID and emails its owner, and a v0.6 watch has a slug id and at least one recipient, and a read refuses any mix**), `OwnedWatch` and the `OwnedWatchStore` trait (the API's conditional make, replace and delete of an owned watch, and the read of one by its id, `WatchWrite::NotTheCallers` for every refusal), and `EmailAddress`, whose `Debug` is `EmailAddress(..)`, which has no `Display` and which is read only through `expose()`, so that no log or panic holds an address. A watch's day is claimed once (`Claim`) and its `DayResult`, an `outcome` of `sent`, `send_failed`, `quiet` or `failures_only`, the email's subject and each send by recipient position with SES's error text, never an address (`hide_addresses`, which keeps a sentence's full stop after the `<address>` it puts in), is written once on that claim (`ResultWrite`); the admins' day, for the admins' alert email, is claimed (`OwnerClaim`, `OwnerDayRecord`, which keep the owner's names) and its result written the same way, one send for each admin (E0.6-T02-S01, E0.9-T02-S02). The instance owner's record, `Owner`, is gone (E0.9-T02-S02). `AlertState` is a search's alert state, in the JSON `docs/history-table.md` gives for it, which the `alert` crate decides and this crate stores. Every record is checked on read as on build, and an unknown field is refused. The `WatchStore` trait holds the reads and writes, whose reads MUST be strongly consistent; its `watches` gives each watch's item on its own, a `Watch` or an `UnreadableWatch` (its id as stored and why, `@` words hidden), so that one malformed item never hides the others (D99). `MemoryWatchStore` is the in-memory one, with the same owner-conditional writes, which a test can cut off, and whose `put_unreadable_watch` stands in for an item typed wrong. It makes no request and reads no clock |

## `store`'s tests

- **`store`'s tests in `store/tests/` run against DynamoDB Local only**, at the endpoint in
  `ITINERARYWATCH_DYNAMODB_LOCAL`, which MUST be on `localhost` or `127.0.0.1`: a test refuses any
  other, with static dummy credentials, so that it can never reach AWS. CI starts DynamoDB Local
  as a service container (`.github/workflows/rust.yml`).
- **Where the variable is not set, as on the agentspace host, which has no Docker, each such test
  skips and says so** on stderr. **Under CI (`CI` set) a missing variable MUST fail the test**, so
  that a broken service container is never read as a pass. The crate's unit tests in `store/src/`
  need no DynamoDB, and run everywhere.
- **The owned watches' tests are `store/tests/store_api/owned_watches.rs`** (E0.7-T01-S03): the
  conditional make, replace and delete, and another user's and a v0.6 item's refusal.
- **The watch items' tests are `store/tests/store_api/watches.rs`** (E0.6-T01-S03): they put the
  watch items behind the store's back, as Terry's `put-item` does, and check the claim, the
  result, the alert state and that no history read picks up the `ALERT` item. **The unit tests in
  `store/src/` read `infra/watch.example.json` and `infra/owned-watch.example.json`** and require
  that each is a valid record and exactly the item the code writes, so that none can drift.
- **The attempts' tests are `store/tests/store_api/attempts.rs`** (E0.7-T01-S04): an attempt
  claimed once a search and UTC day, a second claim lost with the stored one, its attributes, an
  item that breaks its keys refused, and that no history read picks it up.
- **The sailing ids' tests are `store/tests/store_api/sailing_ids.rs`** (E0.8-T06-S01, D143): the
  items' keys and attributes as `docs/history-table.md` gives them, two first writers racing to
  one id and one lookup, a leftover lookup that never resolves, an item typed wrong refused, a
  check that makes its sailings' ids. The parity and cut-off tests check the ids too.
- **The user and identity items' tests are `store/tests/store_api/accounts.rs`** (E0.7-T01-S02):
  they put the items behind the store's back, as the layout gives them, and check the commit
  point, the unreached user item, many calls for one identity, writes made at once, and that only
  the identity item holds a provider's id. The unit tests in `store/src/accounts.rs` need no
  `DynamoDB`.

- **The settings' tests** are the unit tests in `store/src/settings.rs`, over `MemorySettingsStore`
  and needing no DynamoDB (the defaults, a round trip, `reminderDays` never, 1, 30, 0, 31 and not
  whole, an unsupported and a repeated line, a stored item that breaks the layout, and a whole
  replace), and `store/tests/store_api/settings.rs` (E0.9-T01-S04), which puts the item behind
  the store's back and checks the `Query`, the replace and the refusals against DynamoDB Local.

## The toolchain

- **The toolchain is pinned exactly in `rust-toolchain.toml`**, to Rust 1.100.1 with `rustfmt`,
  `clippy` and the `aarch64-unknown-linux-gnu` target. `rustup toolchain install`, run in this
  folder, installs it.
- **`cargo-lambda` 1.9.2 builds for Lambda.** It is on PyPI as `cargo-lambda`, which brings the Zig
  linker it cross-compiles with: `uv tool install cargo-lambda==1.9.2`.

## The checks

**Each of these MUST pass, run from this folder, before a pull request that changes Rust is
merged**; CI runs them on each pull request (`.github/workflows/rust.yml`).

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo lambda build --release --arm64 --locked
```

- **Clippy's `pedantic` group is an error**, as are its default lints (D35). **A lint MAY be
  allowed only in `[workspace.lints]` in `Cargo.toml` with a one-line comment giving its reason, or
  in one place with an `#[expect]` whose comment names the lint and the reason** (D30).
- **Every crate MUST take the workspace's lints**, with `[lints] workspace = true`.
- **`cargo lambda build` packages the workspace's seven binaries**: `checker-lambda`,
  `rehearsal-lambda`, `history-lambda`, `notifier-lambda`, `api-lambda` and `dispatcher-lambda`,
  each as `target/lambda/<name>/bootstrap`, which are Lambda functions, and the application stack
  deploys all six, the notifier since E0.6-T03-S01, `dispatcher-lambda` since E0.7-T04-S01 and
  `api-lambda` since E0.7-T04-S02. The seventh is `http-check`, as
  `target/lambda/http-check/bootstrap`. **`http-check` is a check run by hand, not a Lambda
  function: it has no Lambda handler, and MUST NOT be deployed.** The deploy builds the six
  deployed, each through `cargo-lambda-cdk` with its own `--bin` (`infra/README.md`).
- **On the agentspace host each worktree MUST build into its own target directory** (D73),
  such as `CARGO_TARGET_DIR=/data/itinerarywatch-git-repo/build/itinerarywatch-target-<story>`, and
  so MUST the `cargo lambda build` that `cdk synth` runs. Two worktrees MUST NOT share one.

## `checker-lambda`

- **Three payloads, and nothing else** (E0.7-T04-S01, D110): an SQS event from the checks queue,
  and `{"list": "searches"}` and `{"searchId": "<id>"}` from `check-run.yml`, a run by hand. An SQS
  event is told apart by its `Records` key (`is_queue_event`). The schedules' `{"search": n}` and
  `ITINERARYWATCH_SEARCHES` are gone: every payload's searches are the watches'.
- **An SQS event MUST be exactly `{"Records": [one record]}`** (`queued_search`): the record's
  `eventSource` is `aws:sqs` and its `body` is exactly `{"searchId": "<64 lowercase hex>"}`, so a
  message names its search by its id only. Batch size 1: a list of two records, a body with
  another key, an id that is not 64 lowercase hex digits and any other event are refused before
  any read, with a sentence that repeats nothing the event holds. The envelope is read with
  `serde_json`, not `aws_lambda_events`, since the function reads two fields of it.
  **The queue's path needs `ITINERARYWATCH_TABLE` only** (`queue_config_from`), and
  `ITINERARYWATCH_NOTIFIER`, the notifier's function name, where it is set, as the stack sets it.
- **A message sent on an earlier UTC day than the clock reads MUST be dropped unread and
  unclaimed** (`stale`, E0.7-T04-S01), by the record's `attributes.SentTimestamp`, before the
  watches are read: a day's message that was not handled within its day checks nothing on the
  next, whose own message the dispatcher queues. A record with no `SentTimestamp` is checked.
- **The queue's order, for the UTC day the clock reads as the invocation starts, MUST be**: the
  day's searches are read from the watches (`checker::days_searches`); **a message naming an id
  none holds is dropped unread and unclaimed** (`dropped`, no write at all); else the attempt is
  claimed (`checker::claim_attempt`), and **a lost claim reads nothing more**
  (`already_attempted`), so a message delivered twice never reads a line twice in a UTC day; else
  the search's `META` item is put and the check made (`check_one_reporting`), **the check item
  last, as the commit point** (D66). **Only when that invocation stored the day's check**,
  whether a read or a failed read (D9), `checker::all_checked` is asked, where
  `ITINERARYWATCH_NOTIFIER` is set, over **the day's searches read afresh from the watches after
  the check is stored**, so that a search added to a watch during the read keeps
  the day from being done; when it is true, **and the clock still reads the UTC day the check was
  for** (D113, `day_over` otherwise, with nothing invoked: the day after's run would decide the
  wrong day), the notifier is invoked **asynchronously**
  (`InvocationType::Event`, payload `{}`) through the `Invoker` trait, whose real one,
  `LambdaInvoker`, is Lambda's `Invoke` through `aws-sdk-lambda`, bounded by the same constants as
  the `DynamoDB` client and run from `spawn_blocking`. **Unset, it invokes nothing** and the answer
  says `not_configured` (D110). **A failed invoke MUST NOT fail the invocation**: it is logged and
  answered with the AWS error code, and the notifier's 12:00 UTC backstop schedule covers the day.
- **The queue's answer is `{"day", "searchId", "outcome", "search", "error", "notifier"}`**:
  `outcome` is `stale`, `dropped`, `already_attempted`, `checked`, `already_checked`,
  `not_after_last_success` or `error`; `search` is the search's outcome in the checker's own JSON
  (above) when a check ran, else `null`; `error` is `{"kind", "error"}` for an `error`, else `null`;
  `notifier` is `not_asked`, `not_configured`, `not_done`, `day_over`, `invoked`, `invoke_failed`
  or `read_failed`, with `notifierError` (an AWS error code, never a message) after a failed call.
  **An invocation whose outcome is `error` MUST return an error**, so that its message goes to the
  dead-letter queue (D104); every other outcome is an answer. Its log lines follow the rule below,
  and name the search by its id alone.
- **Before an SQS invocation returns any error, it MUST set its message's visibility to 0**
  (D117, `release.rs`, `settle`): an `error` outcome, and a refused event or configuration alike.
  The release is SQS's `ChangeMessageVisibility` with `VisibilityTimeout` 0 on the record's
  `receiptHandle`, through the queue at `ITINERARYWATCH_QUEUE_URL` (an `https` URL whose path ends
  in `.fifo`, checked; `queue_url_from`), with an `aws-sdk-sqs` client bounded by the same
  constants as the others (`sqs_config`), behind the `Releaser` trait, whose real one is
  `SqsReleaser`. SQS then hands the message out at its next poll and, with `maxReceiveCount` 1,
  moves it to the dead-letter queue, so the line's FIFO group is free within seconds rather than
  the queue's 5,400. **An answer that does not fail, `stale` and `dropped` included, never touches
  the visibility**, and Lambda's trigger deletes its message. **A release that fails is logged by
  its AWS error code alone, and the invocation still fails**; where the variable is unset or
  malformed, or the event has no receipt handle, nothing is released and it still fails. **The
  receipt handle and the queue's address MUST NOT be logged.** An invocation that dies without
  returning, such as on its timeout, releases nothing: its message holds its line's group for the
  visibility timeout, up to 90 minutes.
- **Its role MUST NOT call an action it lacks** (D110): every path reads the watches with `Query`,
  and its attempt, `META` and check items with `GetItem` and `PutItem`; the queue's path invokes
  the notifier, by its function name, with `lambda:InvokeFunction` on the notifier alone, Lambda's
  trigger receives and deletes its message with the role's SQS actions, and a failed invocation
  releases its message with the role's `sqs:ChangeMessageVisibility` on the checks queue.
- **`{"list": "searches"}` MUST only read the watches** (`list_searches`): it answers
  `{"searches": [{"searchId", "cruiseLine"}]}`, the day's searches in the order of their ids, with
  no URL, so that `check-run.yml` learns which searches to run with no right beyond invoking the
  checker.
- **`{"searchId": "<id>"}` MUST check that search of the watches, by the URL they hold for it, with
  no claim and no notifier** (`check_by_hand`, D108): a run by hand is not the day's message, so
  its claim would make that message read nothing, and only the notifier's schedule, the day's last
  check and `summary-run.yml` MAY start the notifier. Its check counts toward the day being done
  as any check does; a search checked that day already is refused by the check routine with no
  request. **A search no watch holds is refused**, with nothing read but the watches, so that no
  caller can make it read another URL or write another table (D66, D86). The answer is
  `{"day", "searchId", "searches": [one outcome]}`, the shape `check-run.yml` renders.
- **A missing or malformed configuration or payload refuses the whole invocation before any
  check**: no item is written and no request made. The table's name MUST be one DynamoDB allows.
  The DynamoDB client's region and credentials are Lambda's own variables, read for each
  invocation; a missing one refuses it too.
- **One search is checked an invocation**, on the blocking pool, where its line's HTTP client is
  built and dropped and `DynamoStore`'s calls run on the runtime's handle. A check that panics is
  an `error` of kind `stopped`. The stack triggers it from a FIFO queue grouped by cruise line, so
  each line's searches are checked one at a time and the lines in parallel, with a reserved
  concurrency of 5: the trigger's 2, one run by hand and a margin of 2 against throttling
  (`infra/README.md`, "The day's checks", D117).
- **A Celebrity search is read by `CelebrityAdapter` exactly as before v0.5**: its id, line, URL,
  `META` item, stored check and answer are unchanged, and a test pins Terry's search's id,
  `3068bd77...`. **A Norwegian search is read through `NorwegianAdapter::read_with_cache`**, with
  the real monotonic clock, and its outcome adds `responses`, each response's `url`, `cdnCache` and
  `upstreamServiceTime` in request order, and `droppedOutsideMonths`, so that a stale copy from
  Akamai's cache can be spotted (D89, D90). The stored check is what `check_search` stores for any
  line; a failed read's detail still ends with D90's cache sentence.
- **Each search's `META` item, its cruise line and URL (`docs/history-table.md`), is put before its
  check**, whole, so that putting it again changes nothing. Nothing else writes it.
- **Every DynamoDB call is bounded**: the client connects within 3 s, each attempt takes at most
  5 s, and each call at most 15 s with at most 3 attempts, the SDK's standard retry
  (`DYNAMODB_CALL_TIMEOUT` and its neighbours in `src/lib.rs`). The stack sizes the function's
  timeout on them, and `infra/tests/test_checker.py` pins the call's timeout.
- **A log line names the search by its id, its outcome, the check's result and reason,
  and its counts of sailings, requests, changes and, for Norwegian, responses, or an error's
  kind**, and MUST NOT hold a secret, a credential, a response's headers or body, a line's failure
  detail, a cache value, the payload or an error's sentence; those are in the answer only.
- **Its tests run over `history::MemoryStore` and a fake `Fetch` serving the rehearsal's recorded
  responses and Norwegian's responses recorded on 2026-11-30**, so they make no request and reach
  no AWS. One of them pins an answer with every outcome, six searches, the last a Norwegian failed
  read with its cache values, in `infra/tests/data/checker-answer.json`, which
  `scripts/history_summary.py`'s tests render; `ITINERARYWATCH_WRITE_ANSWER=1` writes it again
  after a change to the answer's shape. **It MUST NOT be invoked from the host**, or in a loop: an
  invocation is a live read of the search it names. The checks queue triggers it once a UTC day for
  each search, and `check-run.yml` invokes it by hand, once for each search a run; a search whose
  check was written that day is refused as `already_checked`, with no request made, and a search
  that came back `error` is read again.
- **`check-run.yml`'s job summaries show its answers through `scripts/history_summary.py`'s `check`
  mode**, one a search: the UTC day, the search's id, then its outcome, with its count of
  sailings, requests and a table of its changes on a read, its D9 reason and detail on a failed
  read, the refusal on `already_checked` or `not_after_last_success`, the kind and sentence on an
  `error`, and a table of each response's cache values for a Norwegian read. A search's job fails on
  an `error`, whose search has no check, so that a re-run reads it again; a refusal or a failed read
  raises a warning.

## `dispatcher-lambda`

- **The application stack deploys it as `itinerarywatch-dispatcher`** (E0.7-T04-S01), run once a
  UTC day by its schedule at `checkerScheduleTime` (`infra/README.md`, "The day's checks").
- **Its payload MUST be exactly `{}`**, refused before anything is read otherwise, with a sentence
  that repeats nothing the payload holds. **Its configuration is `ITINERARYWATCH_TABLE` and
  `ITINERARYWATCH_QUEUE_URL`**, an `https` SQS queue URL whose path ends in `.fifo`, checked at
  start: a refusal names the variable and **MUST NOT hold its value**, and the queue's address
  is hidden in the configuration's `Debug`.
- **For the UTC day the clock reads as the invocation starts, it sends one message for each
  distinct search the watches hold whose cruise line is not paused** (`checker::days_searches`, in
  the order of the searches' ids), and nothing else: the body is `{"searchId":"<64 hex>"}` and
  never a URL, `MessageGroupId` is the cruise line's name as the `sailing` crate writes it in JSON
  (`celebrity`, `norwegian`), so that the lines are checked in parallel and each line one search at
  a time, and `MessageDeduplicationId` is `<YYYY-MM-DD>-<search id>`, so that a second run within SQS's
  five-minute window queues nothing twice.
- **Messages MUST be sent in batches of at most 10** (`BATCH_SIZE`, SQS's most) behind the `Queue`
  trait, which sends one batch and gives each entry's success or failure by its id. `SqsQueue` is
  the real one, `SendMessageBatch` through `aws-sdk-sqs`, bounded by the checker's constants (a
  connection within 3 s, an attempt within 5 s, a call within 15 s, at most 3 attempts) and, like
  `DynamoStore`, run on the runtime's handle from `spawn_blocking`. **A failed entry or a failed
  batch MUST be reported and the rest still sent**; an entry the queue's answer omits counts as
  failed.
- **The settings are read before the watches** (E0.9-T02-S03, D147, 5, D152), with one
  `store::SettingsStore::settings` call: no item is the defaults, no line paused. **A search whose
  cruise line they pause MUST NOT be queued**; it is counted in `paused` and in no other count, and
  **it is no failure to queue**. **When the settings cannot be read, the call failing or the item
  malformed, the invocation MUST queue nothing and fail**, and its error and its log say only that
  the settings could not be read, none of their content: queuing every search was refused, since it
  would un-pause a paused line. Its role's `dynamodb:Query` already covers the read.
- **Its answer is `{"day", "searches", "paused", "queued", "failed", "refusedUrls",
  "unreadableWatches"}`**: the number of the day's searches, those of them skipped as paused, the
  number SQS accepted, each failed entry as
  `{"searchId", "code"}` with its AWS error code, and the counts of watch URLs their adapter
  refuses and of watch items that cannot be read, neither of which stops the rest being queued.
  **No answer and no log line MAY hold a URL, the queue's address, a body or an error's
  message**: one log line gives the counts, and each failed search is a warning with its id and
  its code.
- **An invocation that queued fewer messages than the searches it meant to queue, the day's
  searches but the paused ones, MUST fail, after sending every one it can** (D112,
  `DispatchResponse::short`): the answer is logged first, then the
  function returns an error naming the counts, so that a search left unqueued shows as the
  function's error, never as a success.
- **An invocation that found an unreadable watch item or a refused search URL MUST fail too, but
  only after every readable watch's searches are queued** (D117, `DispatchResponse::incomplete`):
  one bad item MUST NOT cost the other watches their day. `DispatchResponse::failure` gives the
  error, which names how many were short, unreadable or refused, and **MUST NOT name a URL, a
  watch's id or an address**.
- **Its role holds** `dynamodb:Query` on the data table and `sqs:SendMessage` on the checks queue,
  which `SendMessageBatch` is authorized by, and nothing else but its logs.
- **Its tests run over `watch::MemoryWatchStore` and a fake `Queue`**, with 0, 1, 10, 11 and 25
  searches, and one `SqsQueue` test calls a local port nothing listens on, so that they reach no
  AWS. **It MUST NOT be invoked from the host.**

## `rehearsal-lambda`

- **Its payload MUST be `{"step": n}`, `n` a whole number from 1 to 4, and nothing else.** The
  Lambda runtime reads it into `StepRequest` before the handler runs, so a payload with another
  field, a repeated one, no step, a step of another type (`"2"`, `2.0`, `null`) or out of range is
  a function error with its reason, and nothing is read or written.
- **It MUST make no request.** It holds no HTTP client, and has two `Fetch`es. `RecordedFetch`
  answers one request, a `POST` to Celebrity's `/cruises/graph` for page 1 of the rehearsal
  search's filters, with the step's recorded response, and refuses any other, such as a second
  page, which it has no recording of. `RecordedNorwegianFetch` answers the three requests the
  Norwegian adapter makes for the rehearsal's Norwegian search, **in the adapter's order and once
  each**, each a `GET` of exactly its URL with no body and `Cookie: ak_country=USA` (D33): the
  search, Joy's sailings call and Joy's events call. It answers them with the step's derived
  responses from `fixtures/norwegian/rehearsal/` and the status and headers of the recorded
  responses they come from, and refuses any other request, one out of its turn or a fourth. The
  adapter reads a refusal as a failed read, so it would be recorded as a failed check (D9); the
  responses are made to be asked for exactly, so it never is.
- **The rehearsal's two search URLs are `pub` constants**, for the notifier's rehearsal watch
  (E0.6-T02-S01), in the order of each step's checks, of the answer's `outcomes` and of its
  history's `searches`: `REHEARSAL_CELEBRITY_URL`, Terry's search, and `REHEARSAL_NORWEGIAN_URL`,
  `https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14`, the
  filters of the recorded search with no `sort`, whose search id is
  `2ff0fe2a8d5c7d6911d7be25685ca8c843055344f397d19ad4ea4810d62b2dfe`. `REHEARSAL_URLS` holds both,
  and `infra/`'s tests check that synth's mirror accepts each.
- **Each step is two checks on its own simulated UTC day**, fixed so that every run shows the same
  days and times: step `n` is checked for 2026-12-0`n`, Celebrity's search read at 10:00 UTC that
  day and Norwegian's at 10:15 UTC, 15 minutes apart, as the checker's schedules were until
  E0.7-T04-S01 (D91).
- **Step 1 empties `itinerarywatch-rehearsal` first**, every item, with
  `store::DynamoStore::delete_every_item`, so the rehearsal MAY be run again from the start. Its
  sailings' ids and their lookups go with the rest (E0.8-T06-S01), and each step's checks make the
  ids again; **no link MAY name one** (D141, 3): a rehearsal's summary links by the data table's
  ids.
- **A step is an ordinary check of each search, so the check routine decides each one run out of
  order or twice**, and each step returns the history as it then stands: a step run again is
  `already_checked` for both searches; a step whose day has no check, run after a later step that
  read, is `not_after_last_success` for both; a step after a skipped one is compared with each
  search's last successful check; and a later step on an empty table is each search's baseline,
  or, for Celebrity's step 3, a failed check alone. Nothing is fetched for a refusal, and nothing
  is written but the searches' items, unchanged.
  **The demo is steps 1 to 4 in order**, which show:
  1. Both searches' baselines.
  2. Celebrity's one sailing changed (a port's time), one new and one removed; Norwegian's one
     sailing unchanged.
  3. Celebrity's failed read (another market: reason `other_market`, "The sailings read are priced
     in CAD, not only USD."), which adds nothing; Norwegian's sailing with one
     port's time changed: Oranjestad's departure 10:00pm, was 8:00pm
     (`fixtures/norwegian/README.md`).
  4. No change on either.
- **Its answer is `{"step", "day", "emptied", "outcomes", "history"}`.** `outcomes` is a list of
  each search's outcome in the checker's JSON (`checker_lambda::SearchOutcome`), Celebrity's first
  and Norwegian's second; a Norwegian outcome also has `responses` and `droppedOutsideMonths`,
  exactly as a Norwegian search's outcome in the checker's answer does, and a Celebrity outcome
  has neither. Before E0.6-T01-S04 the answer held one `search` object, which is now the first of
  `outcomes`, unchanged. `history` is `history-view`'s JSON for the two searches, in the same
  order.
- **Its tests run over `history::MemoryStore` and the recorded and derived responses**, so they
  make no request and reach no AWS. One of them pins step 4's answer, run in order, in
  `infra/tests/data/rehearsal-step-4.json`, which `scripts/history_summary.py`'s tests render;
  `ITINERARYWATCH_WRITE_ANSWER=1` writes it again after a change to the answer's shape. **It MUST
  NOT be invoked from the host**: `rehearsal-run.yml` invokes it.

## `notifier-lambda`

- **Its payload MUST be exactly `{}` or `{"rehearsal": n}`, `n` a whole number from 1 to 4, and
  nothing else** (`mode`). Any other payload, such as one with another key, a `rehearsal` of
  another type (`"2"`, `2.0`, `null`) or out of range, is refused before anything is read or
  sent, with a sentence that repeats nothing the payload holds. So are a missing or malformed
  configuration (`ITINERARYWATCH_TABLE`, read by `checker_lambda::table_config`, and
  `ITINERARYWATCH_SENDER`, the sender, checked as a `watch::EmailAddress`) and missing Lambda
  variables for the region and credentials. **`ITINERARYWATCH_SEARCHES` is no longer required**
  (E0.7-T02-S02), and is ignored if set.
- **`ITINERARYWATCH_WEB_ORIGIN` is optional** (E0.8-T01-S03, D120), and read by
  `web_origin_from`. **Unset or empty, a summary carries no sailing links.** Set, **it MUST be an
  `https` origin**: the scheme `https`, a host, an optional port, no userinfo, no path but one
  trailing `/` (dropped), no query and no fragment. Any other value fails the invocation, and the
  log names the variable and never its value. **A day's run and a rehearsal step read it alike**,
  and render the same links. **Each link is `<origin>/sailings/<id>`, the id read from the data
  table's id item** (`history::SailingIds::sailing_id`, one `GetItem` a sailing of the day's
  changes; E0.8-T06-S01, D141, D143), **for a rehearsal step too**, whose own table's ids no link
  MAY name. **A sailing with no id there gets no link, and the run logs a warning** with the count
  of such sailings and no sailing's details; no id is ever made up. **An id that cannot be read
  leaves its sailing unlinked too, and the summary MUST still be sent** (a link is optional, D141,
  4): the run logs a warning of its own, with the count of such sailings, that says the ids could
  not be read, so that a read failure is told apart from a missing id. **The application stack
  sets it to the instance's `webOrigin` since E0.8-T03-S02**, the story that made
  the sailing's history page, so that no real summary linked to a page that did not exist yet;
  synthesis refuses a `webOrigin` this check could refuse (`infra/README.md`, D124).
- **The settings are read once a run, from the data table** (E0.9-T02-S03, D152), in a day's run;
  **a rehearsal uses the defaults.** `notify` takes them as `settings: Result<store::Settings,
  String>`, the error a short sentence with no content. **A search with no check whose cruise line
  is paused is noted in its watch's summary as "not checked today (checks of this cruise line are
  paused)."**, in place of "no check ran today."; **one that was checked that day is summarised
  from its check as usual.** **When the settings cannot be read, the users' summaries are decided
  and sent exactly as before**, and the run logs a warning that holds no content. **The admins'
  alert reads them too** (E0.9-T02-S02), below.
- **`{}` is the day's run**: the UTC day the clock reads as the invocation starts, **the day's
  searches, read from the watches** (`days_run`, `checker::days_searches`: every distinct search
  they hold, in the order of its id), and every watch and the admins from the data table. **A
  watch's URL its line's adapter refuses is not one of the day's searches**, so the watch lists
  it as not checked as it lists any URL that matches none; a search that no other watch holds is
  still decided. **A day's run that cannot read the watches at all MUST be refused**
  (`Refused::Watches`) before any claim or send, since it could not know the day's searches. The
  answer's shape is unchanged (`scripts/history_summary.py` checks its keys); **a search's `index`
  is its place among the day's searches**, not in a configured list. **`{"rehearsal": n}`
  reads `itinerarywatch-rehearsal`, fixed in code, for step `n`'s day**, with the rehearsal's two
  searches and one watch fixed in code, id `rehearsal`, holding `REHEARSAL_CELEBRITY_URL` and
  `REHEARSAL_NORWEGIAN_URL`, **whose recipients are every admin whose user can be read**, in the
  order of their user ids, read from the data table (E0.9-T02-S02). **With no such admin the
  rehearsal sends nothing and says so** in its watch's error. Every rehearsal subject starts with
  `Rehearsal:` and a space, and its claims, the admins' day and its alert states are in the
  rehearsal's table, which the rehearsal's step 1 empties.
- **Each watch is decided on its own** (D99): an unreadable item, a store error, a summary that
  cannot be made or a failed send for one watch MUST NOT stop another, and the answer names the
  failed one by its position and id. For each, it reads the day's checks, changes and versions and
  makes the summary first, with no write; **then claims the watch's day**, and on a claim lost
  sends nothing and reports what the first run recorded, or `no_result`; then sends to each
  recipient in order; then records `sent`, `send_failed`, `quiet` or `failures_only`. A watch that
  cannot be decided is not claimed, so a later run decides it.
- **An owned watch emails its owner's user only** (E0.7-T03-S02, D104): **its one recipient,
  position 1, is the address in the user item** (`USER#<the watch's owner>`, `META`), read through
  `account::AccountStore::user` with one `GetItem`, in the read-only steps and so before the claim.
  It is never sent to an admin's address, unless that is the user's, nor to any other
  user. **A user that is not stored, or cannot be read, makes the watch an `error` in the
  answer, not claimed**, whose sentence is fixed and holds no address and no user id (never the
  store's error text, which names the item), and the other watches are decided. **A v0.6 watch's
  decision MUST NOT read any user item** (D110): it goes to the recipients it holds, as before,
  and a test fails every user read to prove it. **Terry's own v0.6 watch was moved to his user on
  2026-12-05, in E0.7-T05-S01** (`docs/runs/v0.7-accounts.md`), and no v0.6 watch is
  left; the v0.6 form is still read, and a later epic MAY drop it. The user's time zone is not
  read, since a summary takes none (D99). The binary builds the account store over the same
  `DynamoStore` and data table as the watches are read from; `GetItem` is in the notifier's deployed
  role (D101), so **no role changes**.
- **A watch's day is `sent` when at least one send worked and `send_failed` when a summary was
  tried and no send worked** (E0.7-T03-S02, D103), with its sends as before. One recipient of two
  failing is `sent`; the answer and the stored day say the same.
- **The admins, not the instance owner, are alerted** (E0.9-T02-S02, D147, 3): **the admins are
  read once a run**, one `Query` on `ADMINS` and then each admin's user item with one `GetItem`
  (`read_admins`), in the order of their user ids. **An entry whose user item is not stored, or
  whose user is not an admin, is skipped** and counted; **an admin whose user item cannot be read
  is an error for that admin alone**: they keep their position, and their send is recorded as
  failed with a fixed sentence that holds no address. **The retired owner's item, `OWNER`,
  `META`, is no longer read.** The admins' `ADMINS` `Query` and their `GetItem`s are in the
  notifier's deployed role, so **no role changes**.
- **The admins' alert, in this order**: (1) each of the day's searches decided with
  `alert::decide` from its stored state and the day's check, at the settings' reminder interval
  (`alert::Reminders::from_days` of `reminderDays`; every 7 days by default), with no write; **a
  search whose cruise line the settings pause is not decided at all**, reported `paused`, and its
  state left as it was (D152); (2) **the admins' day claimed, every day there is an admin**; (3)
  only by the run that claims it, the day's alerts rendered as one email for each admin, in that
  admin's zone, or in UTC, labelled, for none or a zone the compiled-in database does not hold,
  and **sent to each admin in order**, then its result recorded, one send for each admin at
  positions 1 to n: `sent` when at least one admin's email was accepted, `send_failed` when none
  was (D103, D113), or `quiet`; (4) each decided state stored as below. **Each admin is emailed at
  most once a UTC day**, and a second run sends nothing to anyone.
- **No alert MAY be lost; one MAY be sent again the next day** (the architect, on PR #63; D100,
  D153). **A search's new state MUST be stored only when no alert is due for it, or when this run
  claimed the admins' day and SES accepted the email that carries its alert to every admin.** So
  after any failed send, recorded with SES's error, and on a claim lost, the alerting searches'
  states are not stored, and the next day decides them again from the old state and tells every
  admin then; a claim with no result is still never sent again by itself (D96). **No state at all
  is stored, nothing is claimed and nothing is sent to the admins when there is no admin
  (`no_admin`, a warning), when the admins cannot be listed (`error`), or when the settings cannot
  be read (`no_settings`, D152)**, so that a paused line's failure is never told as if it were
  not paused; the users' summaries are still sent.
- **A day recorded before E0.7-T03-S02 holds `sent` even where every send failed** (the T04 demo's
  first attempt, D102), and **is not rewritten**: a reader takes the send's own `ok` as the truth.
  **A second run that day cannot resend a failed send**, since the day is claimed and recorded.
  In a rehearsal, only step 1, which empties the rehearsal's table and its claims, lets the day be
  decided again; **for the day's run nothing resends it**: the watch's day stays `send_failed`
  with its failed sends. `summary-run.yml` fails the run for a failed send, whatever the outcome
  reads.
- **Its answer is `{"day", "mode", "step", "watches", "searches", "admins"}`**: each watch's
  position, id, `alreadyClaimed`, outcome (`sent`, `send_failed`, `quiet`, `failures_only`,
  `no_result` or `error`), subject, sends by recipient position and error sentence; each of the
  day's searches' index, id, decision (`decided`, `already_decided`, `paused` or `error`), state,
  reason and alert kind; and the admins' email's outcome (`sent`, `send_failed`, `quiet`,
  `no_admin`, `no_settings`, `no_result` or `error`), `alreadyClaimed`, subject, count of alerts,
  `admins` (how many were read, the unreadable included), `skipped`, `sends` by admin position
  with SES's error text, `ok` (every send accepted, or `null` when none was tried) and error. **An
  admin is named by position only, never by address or user id.** The crate's rustdoc gives an
  example.
- **No answer and no log line MAY hold an email address, an email's body or a check's failure
  detail** (D92). A recipient is its position; SES's error text is stored and answered with every
  `@` word hidden and every run of 12 digits, an account id's length, hidden; a failure's detail
  goes into the admins' email only. A log line names a watch by its position and id with its
  outcome and counts of sends, a search by its index and id with its decision, state, reason and
  alert kind, and the admins' email by its outcome and count of alerts, with a warning for each
  admin position whose send failed.
- **Every DynamoDB and SES call is bounded by the checker's constants**: a connection within 3 s,
  an attempt within 5 s, a call within 15 s with at most 3 attempts. **`SesMailer` sends plain
  text only**, SES v2's `SendEmail` with `Simple` content and a `Text` body, both UTF-8, from the
  sender, in the Region Lambda gives, and like `DynamoStore` runs the SDK on the runtime's handle,
  from `spawn_blocking`.
- **Its tests run over `history::MemoryStore`, `watch::MemoryWatchStore`,
  `account::MemoryAccountStore` and a fake `Mailer`**, and the rehearsal's own steps, so they send
  no email and reach no AWS; one `SesMailer` test calls a local port nothing listens on. **It MUST
  NOT be invoked from the host**: its schedule and `summary-run.yml` invoke it, from E0.6-T03-S01.

## `history-lambda` and `history-view`

- **The history function only reads**: `history_view::history_of` calls `search_state`, `checks`,
  `changes` and `versions` and nothing else, each a `Query` over `DynamoDB`, which
  `history-view`'s test pins; the searches it shows are read from the watches with
  `store::DynamoStore`'s `watches`, one `Query` of `pk = WATCHES`; and the function's role holds
  `dynamodb:Query` alone (D110).
- **Its searches come from the watches, a page at a time** (E0.7-T02-S02, D104): every distinct
  search they hold (`checker::days_searches`), in the order of its id, **at most `PAGE_SIZE`, 10, a
  page**, since a page then takes at most 300 seconds at 30 seconds a search (D91), a third of the
  function's 900-second timeout, however many searches there are. **The payload MUST be exactly
  `{}`, the first page, or `{"after": "<search id>"}`, the page after that id**, 64 lowercase hex
  digits, and nothing else; any other payload is refused before any read. An `after` no watch holds
  is no error: the page is of the ids that follow it. **`ITINERARYWATCH_TABLE` is its whole
  configuration**: `ITINERARYWATCH_SEARCHES` is no longer required, and is ignored if set.
- **Its answer is `history-view`'s JSON and `"next"`**, the same shape the rehearsal returns as its
  `history`, with the page's last search id as `next` when more searches follow, to give as
  `after`, else `null`. `history-show.yml` sends `{}` and shows the first page only until T04-S01
  makes it page; `scripts/history_summary.py` ignores `next`. The JSON of the history:
  `searches`, each with its URL, id, last successful day, checks, listings and changes, and
  `sailings`, each sailing any of them listed, once, with its versions. Its JSON keeps machine
  formats (D67): days as `YYYY-MM-DD`, an instant as whole seconds since the epoch, UTC, and a
  stop's time as `HH:MM`. `scripts/history_summary.py` formats them for a job summary.
- **It MUST NOT be invoked from the host**: `history-show.yml` invokes it.

## `api-lambda`

- **Its configuration MUST be checked whole before a request is answered** (`config_from`):
  `ITINERARYWATCH_TABLE`; `ITINERARYWATCH_CLERK_ISSUER`, `https://` and a lowercase host with no
  path, port or trailing slash; `ITINERARYWATCH_CLERK_PUBLIC_KEY`, Clerk's RSA public key in PEM;
  `ITINERARYWATCH_CLERK_AUTHORIZED_PARTIES`, a non-empty JSON list of origins of the issuer's
  shape; and `ITINERARYWATCH_QUEUE_URL`, the checks queue's `https` URL whose path ends in
  `.fifo`, checked by the dispatcher's own rule (`dispatcher_lambda::is_fifo_queue_url`). **A
  refusal names the variable and never holds its value.** Each is configuration, not a secret
  (D3), and the API holds no Clerk secret key **and, since E0.8-T04-S01, no publishable key**
  (D139): only the demo page read it, and the web app keeps its own copy. **The queue's URL holds
  the account id (D92), so it MUST NOT be logged or answered**, and `Config`'s `Debug` hides it.
- **The warming ping MUST NOT be logged as a failed request** (D129, #74, E0.8-T02-S03). The
  stack's schedule `itinerarywatch-api-warming` invokes the function directly every 3 minutes with
  exactly `{"warm":true}` (`WARMING_PING`), to keep one execution environment warm.
  `Payload::read` recognises it only as a JSON object with one key, `warm`, whose value is the
  boolean `true` (`is_warming_ping`); **no API Gateway event can be one**, since payload format
  2.0 always holds `version`, `rawPath` and `requestContext`. **The binary answers it after the
  configuration's checks and before any SDK client is built**: it returns `null`, which the
  asynchronous invocation discards, reads no token, store or queue, makes no network call, and
  logs one debug line, which the default level, `INFO`, drops. So **a misconfigured deploy writes
  an error line naming the variable to the function's log within 3 minutes**, which Terry MAY
  read; nothing monitors or alarms on it, and no agent reads that log. **Every other payload that
  is not a payload format 2.0 request is still the 400 it was**, logged `Request other other: status
  400`, a near miss such as `{"warm":false}` or `{"warm":true,"x":1}` included; `src/event.rs`'s
  tests check the ping, the near misses and that a real event is never taken for it, and
  `infra/tests/test_api.py` that the schedule's input is the constant byte for byte.
- **The token MUST be read from the `Authorization` header only** (`Bearer` in any case, one
  space, the token), never from Clerk's `__session` cookie, and **is verified with no network
  call** (D106, `Verifier`): `alg` exactly `RS256`, checked before the signature; the signature,
  by the configured key; `iss` exactly the issuer; `exp`, `nbf` and `iat` present, with 5 seconds'
  leeway; `azp` exactly one of the authorized parties; `sts` exactly `active`; and `sub` an
  `account::Subject`. A claim of the wrong JSON type is `malformed`. `aud` is not read. **The
  `admin` claim makes the caller an admin only when it is the JSON value `true`**
  (E0.9-T01-S03, D147, 1), from `{{user.public_metadata.admin}}` (`docs/research/clerk.md`,
  section 7); a missing claim, `null`, `false`, a string or any other value is a caller who is not
  an admin, and **no value of it refuses a token**.
- **Every refusal MUST be the same 401**, `{"error": "unauthorized", ...}` with a fixed message,
  and **authentication MUST come before the route's 404** for `/login`, `/users/{id}`, `/watches`,
  `/watches/{id}`, `/sailings` and `/sailings/{id}`. A known path with another method is a 405
  with `Allow`, before authentication, **except an admin path, where it is the one 404 with no
  `Allow`, for every caller** (D152); any other path is a 404, `/sailings/{line}/{ship}/{date}`
  among them since E0.8-T06-S01 (D140, 3). **A path is
  routed as API Gateway hands it over, already percent-decoded, and the function MUST NOT decode
  any part of it again** (D128): live requests from the host on 2026-12-05 found that HTTP API's
  payload 2.0 decodes `rawPath`, reserved characters included (`GET /%77atches` was answered as
  `/watches`, and `DELETE /users/a%2Fb` as a path of three segments).
- **`OPTIONS`, the CORS preflight, MUST be a 204 with no body on every path, one no route has
  included, before anything else** (D127, D152): before the path is routed, before authentication
  and before the 405, so that a preflight never tells one path from another, an admin path from an
  unknown one included. It reads no token, no store, the history's and the settings' included, and
  no queue, and carries `Cache-Control` alone, with no `Allow` and no CORS header, since API
  Gateway adds the CORS configuration's headers to the function's answer, its max-age among them.
  **No `Allow` list MAY name `OPTIONS`.** **Since E0.9-T02-S01 an `OPTIONS` on a path no route has
  is that same 204**, where D127 had it the one 404. The log line names the route's pattern, or
  `other` for a path no route has, as for every request.
- **`POST /login` needs a valid `email` claim**, and answers the caller's user: found through its
  identity, or made with its identity item last (`make_user`), its address refreshed when the
  claim's lower-case form differs (E0.10-T01-S04, D200), so that a stored address with a capital is
  rewritten at that user's next login, and **marked an admin or not from the token's `admin` claim
  on every login, the first included** (`set_admin`, E0.9-T01-S03): the user item's `admin`
  written when it changed, then the admins' item `ADMINS`, `USER#<uuid>` put or deleted on every
  login, **and last, since E0.12-T02-S05 (D252), the users' item `USERS`, `USER#<uuid>`**
  (`list_user`), put with no condition on every login, so that a login cut off before it is put
  right by the next. **The user's JSON, from `POST /login` and `GET` and `PATCH /users/{id}`
  alike, is `{"id", "email", "timeZone", "admin"}`, `admin` always a boolean**: the item's flag,
  which is the claim of the caller's last login; a `PATCH` neither changes nor clears it.
  `set_admin` adds to a login one `GetItem`, a `PutItem` only when the flag changed, and the
  admins' item's `PutItem` or `DeleteItem`, and `list_user` one `PutItem` more: **a returning
  user whose address and flag are unchanged makes five calls (four before v0.12, two before v0.9),
  and a first login as an admin eight (seven before v0.12)**, all inside the request's 20-second
  deadline; a lost race to make the user or a write whose condition failed adds a few more.
  **`GET` and `PATCH /users/{id}` MUST read only the user the caller's identity points at**
  (D108), or the acted user while an admin acts as them (D252), and answer 404 for any other id,
  a malformed one and a caller with no user yet.
  `PATCH`'s body MUST be exactly `{"timeZone": "<IANA name>"}` or `{"timeZone": null}`; a name the
  compiled-in database lacks is a 400, and the database's spelling is stored.
- **Every admin route MUST first call `Api::admin`** (E0.9-T01-S03; D113, D147, 1), before it
  reads anything: it gives back the caller whose verified token's `admin` claim is `true`, and
  **the one 404, identical in headers and body to every other, to everyone else**, a caller who is
  not an admin and one whose token is missing or refused alike. The token alone decides, never the
  user item.
- **The admin routes** (E0.9-T02-S01; D147, 2, 4 and 5; D152), `src/admin.rs`, **each call
  `Api::admin` first**, so a caller who is not an admin gets the one 404 before anything is read,
  a `PATCH` with a bad body included; **a method an admin path does not serve is the same 404**.
  **None MAY read a cruise line, queue anything, or write anything but `PATCH /admin/settings`'s
  one `put_settings`, and no answer MAY hold a watch's title, owner or id, a user's id or an
  address, but `GET /admin/users`' users' ids and addresses** (D252). Each is `private,
  no-store`, and unreadable settings are a 500 on each that reads them. **While an admin acts as
  another user, each is the one 404** (D252), whatever its method and body, with nothing read
  beyond the check of `X-Act-As` and nothing written.
  - **`GET /admin/searches`** answers `{"searches": [{"id", "cruiseLine", "url", "paused",
    "failing", "failingSince", "lastReadDay", "latestCheck"}]}`: every distinct search the watches
    hold (`checker::days_searches`, the least URL in byte order, D108), **failing first, then by
    search id**. `failing` is its latest check failed, `failingSince` the day of the first failed
    check after its last read one (or its first check's, if it was never read) while failing,
    `lastReadDay` its latest read check's day, and `latestCheck` the sailings' routes' shape, with
    no detail, or `null`; `paused` is its line in the settings' `pausedLines`. **It decides from
    the checks, not the alert state** (D152), and **a paused line's search is shown paused, not
    failing** (D147, 5): `failing` false and `failingSince` `null`, sorted with the searches that
    are not failing, its `latestCheck` and `lastReadDay` still given. Its calls: the settings
    (one `Query`), the watches (one `Query`, paged) and, for each search, its checks
    (`Store::checks`, one `Query`, paged), so 2 plus the searches' count.
  - **`GET /admin/lines`** answers `{"day", "lines": [{"cruiseLine", "paused", "checks",
    "requests", "elapsedMs", "caps"}]}` for the function's current UTC day, every supported line
    in the `sailing` crate's order: the searches whose latest check is today's, the sum of their
    requests, and the sum of their `elapsedMs`, `null` when any lacks it, `0` with no check. Its
    `caps` are the adapters' constants, `{"maxPages", "pageSize"}` for Celebrity (D57) and
    `{"maxRequests", "deadlineSeconds"}` for Norwegian (D89), through direct dependencies on
    `celebrity` and `norwegian`, which `checker` already brings into the build, so no HTTP client
    is added. Its calls: the settings, the watches and, for each search, its latest check
    (`Store::latest_check`, newest first, limit 1), so 2 plus the searches' count.
  - **`GET /admin/settings`** answers `{"reminderDays", "pausedLines"}`
    (`store::Settings::to_json`), the defaults, 7 and none, when no item is stored: one `Query`.
  - **`PATCH /admin/settings`** takes the whole settings in that shape, checked by
    `store::Settings::from_json`, replaces the item whole with one `PutItem` and no read, and
    answers what it stored as `GET` does. **Each refusal is a 400 with its own code and the API's
    own words**, never the store's text and no part of the body (D150): `invalid_body`,
    `missing_field`, `unknown_field`, `wrong_type`, `reminder_days_out_of_range`,
    `unsupported_line`, `duplicate_line`, and `invalid_settings` for any later case.
  - **`GET /admin/users`** (E0.12-T02-S05, D212, D252) answers `{"users": [{"id", "email"}]}`,
    **the users who are not admins, sorted by address** in the byte order of the address as
    stored (lower case since D200), then by id. The ids come from the users' items
    (`AccountStore::users`, one `Query`, paged), which every login puts, so **a user from before
    v0.12 is listed after their next sign-in**, and no scan is made; **each address is read from
    the user's own item** (`AccountStore::user`, one `GetItem` each), **at most 8 at once**
    (`src/parallel.rs`, D247), so `Api::handle`'s account store MUST be `Sync`. A listed user
    whose item is missing is left out, as is one whose item's `admin` flag is true; an item that
    cannot be read is a 500 with no detail. Its calls: 1 plus the users' count. It reads no
    settings, watch or history.
- **Acting as another user** (E0.12-T02-S05, D212, D252; `Api::acting`, `src/api.rs`). The web
  app sends `X-Act-As: <user id>` on each call made while acting, and never on `POST /login`.
  **The header is checked in one place, on every request that carries it**, after the preflight,
  the routing and the 405, and before any route reads anything:
  - **The caller's token MUST be verified and its `admin` claim `true`**; a missing or refused
    token with the header is the one 404, not the 401.
  - **The value MUST be one UUIDv4 in lowercase with hyphens**, checked by `account::UserId::parse`
    as every user id is (D108), **before anything is read**: empty, uppercase, no hyphens, braces,
    a URN, another version or variant, spaces, and a header sent twice, which API Gateway joins
    with a comma (`ApiRequest::act_as` keeps it so), are each refused.
  - **The admin MUST have a user of their own**, the one their identity points at (2 `GetItem`s),
    and **the named user's own item MUST be stored and not an admin's**, by its `admin` flag, and
    not the admin's own (1 `GetItem`). A leftover user item from a lost race (D108) MAY be acted as
    by an admin who types its id: it is never in `USERS`, so nothing offers it (D252).
  - **Anything else is the one 404** (D113), byte for byte an unknown path's, on every route; a
    store that cannot be read is the 500 any store error is.
  - **While acting, the admin routes, `GET /admin/users` among them, and `POST /login` are the one
    404, with nothing written**, and **every other route answers as the acted user**: `GET` and
    `PATCH /users/{id}`, the watch routes (a watch made is the acted user's), `GET /sailings?watch=`
    and `GET /sailings/{id}`, whose `?user=` MUST name the acted user (D125).
  - **Every request that passes the check logs the admin's user id and the acted user's id**, and
    nothing else of either.
- **The watches' routes MUST find the caller's user only through its identity** (D108, D111), or
  be given the acted user by the check of `X-Act-As` (D252), and a watch's `owner` is that user's
  UUID. **A watch's id is a UUIDv4 the API makes**, and **every
  id that is not one of the caller's watches is the one 404**: a malformed id, a free one,
  another user's and a v0.6 watch's alike, so that no route makes a watch at an id its caller
  chose or tells a free id from another's. `GET /watches` filters the one `WATCHES` query by
  owner, and leaves out an item that cannot be read. A caller with no user yet gets an empty list
  from `GET /watches`, a 409 `no_user` from `POST /watches`, and a 404 from `/watches/{id}`.
  **`GET /watches` answers `lastCheckDay` and `checksStopped` beside its list, to a caller with no
  user yet too** (E0.12-T02-S03, D247), as the next but one bullet says.
- **A watch's body is `{"title": "<text>", "searches": [{"cruiseLine": "<line>", "url":
  "<URL>"}]}`**, the watch crate's JSON for a search, and no other key: `POST` needs both, and
  `PATCH` at least one, keeping what it leaves out, its `searches` replacing the list whole. A
  title MUST be 1 to 100 characters, not only spaces, with no control character (D99); a watch
  MUST hold at least one search and at most one for each line (D2), each URL on its line's site,
  with no control character and no whitespace, at most 2,048 bytes (`MAX_URL_BYTES`, checked
  first), and read by its adapter's `canonical_search`, which fetches nothing.
  Each refusal is a 400 with its own code, `invalid_body`, `invalid_title`, `no_searches`,
  `two_searches_for_one_line`, `unsupported_cruise_line` or `invalid_search`, whose message holds
  nothing the body held. **No count of watches or searches is limited.** An answer is the watch,
  `{"id", "title", "searches"}`, 201 with its `Location` when made and 200 otherwise; the list is
  `{"watches": [...], "lastCheckDay", "checksStopped"}`; a removal is a 204 with no body.
- **A search no watch held before a write MUST be queued for its check at once** (D104), the
  watches' searches read (`checker::days_searches`) before the write, with exactly the
  dispatcher's message for the UTC day of the request's time (`dispatcher_lambda::queue_searches`,
  `Message::of`, D112), **but not a search whose cruise line the settings pause** (E0.9-T02-S03,
  D147, 5, D152): **a write with a new search to queue reads the settings with one call, and only
  then**, and a write with nothing to queue never reads them. **When the settings cannot be read,
  the write queues nothing**, the log names each such search by its id and the code
  `settings_unreadable`, and the answer is what it would have been. **The write is the commit
  point**: a send the queue refuses leaves the
  answer a success, and is logged by its search's id and error code; the next day's dispatcher
  queues it. **No search MAY be queued from 23:40:00 UTC to midnight** (`HOLD_BACK_FROM`), by the
  request's time, so that no check the API queues runs past midnight UTC (D101): the next day's
  dispatcher queues it, and the log counts it as held back.
- **The sailings' routes read only the table** (E0.8-T01-S02, D120), through `history::Store` and
  `history::SailingIds`, which `Api::handle` is given read-only, and the caller's user and
  watches: **neither MAY write, queue, make a sailing's id or make a request to a cruise line**,
  and each read is a `GetItem` or a `Query` the function's role already holds.
  **`GET /sailings/{id}?user={id}` names the sailing by its id alone** (E0.8-T06-S01, D140, D143):
  the `UUIDv4` a check gave it when it first listed it, checked by `watch::parse_uuid_v4` (D108),
  so that a malformed id, upper case or another version among them, is the one 404 before any
  read. **The sailing is found through its id's lookup only when the id item of the key the
  lookup names holds the same id** (`history::sailing_by_id`), so a lookup left over by a writer
  that lost never resolves; a free id and a leftover lookup are each the one 404. **The path
  `/sailings/{line}/{ship}/{date}` is no route**: it is the one 404 for a path no route has, with
  no redirect. A ship's name is never in a path, so no name needs encoding.
  **Its query MUST be exactly `user=<the caller's own user id>`** (D125), the id `POST /login`
  returns, so that a
  browser's cache, which does not key on `Authorization`, keys each user's answer apart: it is
  checked after authentication, against the user the caller's identity points at, or the acted
  user while an admin acts as them (D252); a missing,
  empty, malformed or other id and any other parameter are the one 404; and the id is never
  logged. **It answers only a caller one of whose own watches holds a search that has a
  `LISTED#<sailing key>` item**, listed today or not, and the one 404 to anyone else and for a
  sailing with no version (D113): each of the caller's searches of the sailing's line is asked
  for its one listing (`Store::listing`, a `GetItem`), and the versions are read only once one is
  found. Its body is `{"id", "line", "ship", "date", "versions": [{"number",
  "sailing", "firstRead", "lastRead", "changes"}], "listings": [{"cruiseLine", "url", "listed",
  "spans"}]}`: the versions oldest first, each record in the `sailing` crate's JSON, `changes`
  empty for the first and otherwise `summary::differences` from the one before (D97); a listing
  for each of the caller's searches with one, in the order of the search's id (D112), with the URL
  the caller's watch holds. **It is sent `Cache-Control: private, max-age=<n>`**, `n` the seconds
  until the next 12:00:00 UTC strictly after the request (`max_age`), 86,400 at 12:00:00 exactly
  (D83, D117, D120). **`GET /sailings?watch={id}` answers the caller's own owned watch**, the query
  exactly one non-empty `watch` parameter, and the one 404 otherwise; its body is `{"searches":
  [{"cruiseLine", "url", "latestCheck", "lastReadDay", "sailings": [{"id", "line", "ship", "date",
  "listed", "firstListed", "lastListed", "latestVersion", "changeDays", "changes",
  "lastChangeDay"}]}], "lastCheckDay", "checksStopped"}` (E0.12-T02-S03, D247, and
  E0.12-T04-S01, D269, as the next bullet says), each sailing's `id` its id, read from its id
  item (`history::SailingIds::sailing_id`, one `GetItem` a sailing), or `null` for one with
  none, which the web app shows unlinked (D143, 6); the searches in the order of their id, the
  latest check `{"day", "readAt", "outcome": "read", "sailings"}`, `{"day", "readAt", "outcome":
  "failed", "reason"}` with no detail, or `null` before the first, and the sailings by date, then
  ship; each search's latest check is one read (`Store::latest_check`, newest first, limit 1) and
  its listings another (`Store::listings`). **A time is RFC 3339 in UTC, whole seconds, with
  `Z`**, through the `utc` crate.
- **What the pages need from the API** (E0.12-T02-S03, D209, D247; `src/checks.rs` and
  `src/sailings.rs`). **Each of these fields is read from what the store already holds**, with no
  scan, no write, no new item, no IAM change and no change to `ITINERARYWATCH_INSTANCE`'s keys.
  - **`lastCheckDay` and `checksStopped`, on `GET /watches` and `GET /sailings?watch={id}`**, two
    top-level fields beside the route's others, which are unchanged. **`lastCheckDay` is the
    newest day of a check item** (`SEARCH#<id>`, `CHECK#<day>`, which a day's check writes whether
    its read worked or failed, so that a failing search never looks stopped; **an attempt is not
    counted**) **over every distinct search the watches hold, everyone's, leaving out each search
    whose line the settings' `pausedLines` name**, as `YYYY-MM-DD`, or `null` when no such search
    has a check: a new instance, every line paused, or no watches. **`checksStopped` is true when
    `lastCheckDay` is before yesterday by the function's UTC day**, so that a day's missed run is
    said from 00:00 UTC the next day, and **it is false with no check at all**. It is never
    true for one failing search, one paused line or one search that has no check yet. A caller with
    no user yet gets both on `GET /watches`. **An answer tells a user nothing of another user's
    watches but that date and that flag**: no title, search, URL or id, and a test holds it.
    **Unreadable settings are a 500**, as on the admin routes; a 404 of `GET /sailings?watch=` comes
    before the settings, the `WATCHES` query and every history read, and a test counts it (D113).
  - **`lastReadDay`, on each search of `GET /sailings?watch={id}`**, its latest read check's day
    or `null`, **as `GET /admin/searches` decides it** (`admin::last_read_day`, the one function). The
    search's latest check is read already, so when it was read its day is the answer and nothing
    more is read; **only when it failed, the search's checks are read whole** (`Store::checks`, one
    `Query`, paged) to find the latest read one. A search with no check has `null`.
  - **`changeDays` and `lastChangeDay`, on each sailing of `GET /sailings?watch={id}`**, a
    sailing's listing, a removed one's included. **`changeDays` are the UTC days of its changes in
    the last 7 UTC days, counting today: today and the 6 days before it, newest first, each
    once, both ends included**, so a change on today minus 6 is in and one on today minus 7 is
    out of it. Every kind
    counts, `new` (a sailing newly listed, again after a removal too), `changed` (a new version of
    a listed sailing, by the `history` crate's rules) and `removed` (one no longer listed), each by
    the day of the check that reported it, the `CHANGE#<day>#<sailing key>` item's own day. They
    are read with one bounded `Query` a search (`Store::changes_since`), never the search's whole
    history of changes. **`lastChangeDay` is the newest of its `changeDays` when
    it has any, else the day of the listing's `last_change` when that is before the window (before
    today minus 6), else `null`** (D251), which a sailing never changed since its baseline has too.
    **No further read is made**: the listing is read already. **Inside the window, `changeDays` and
    `lastChangeDay` never disagree**: a listing's change day inside the window that no change item
    backs is a pending change, which a check cut off after its listings' write left, and which the
    next check finishes or retracts, so it reads `null` until then. **`api_facts.rs` holds that the
    listing's `last_change` and the `CHANGE#` items agree**, sailing by sailing, over a history of
    every kind of change, and holds the pending change.
  - **`changes`, on each sailing of `GET /sailings?watch={id}`** (E0.12-T04-S01, D266, D269):
    what a watch's page says of the sailing's changes, so that **the page reads no sailing's
    history** and loses D259's second round trip. It is `[{"day", "kind", "words"}]`, **one entry
    for each of the search's `CHANGE#` items of the sailing in `changeDays`' window, newest first,
    so that their days are exactly its `changeDays`**, in the same order, and `[]`, never missing,
    for a sailing with none. **`kind` is the item's own**, `new`, `changed` or `removed`
    (`history::ChangeKind`'s JSON). **`words`**: for `changed`, `summary::differences` from the
    item's `before` version to its `after`, the search's own view (D75), which equal the `changes`
    `GET /sailings/{id}` gives the `after` version when no other search wrote a version between the
    two: every search that reads a sailing numbers its versions in one sequence
    (`history::compare`'s `version_for`), so another search MAY add versions between them; for
    `new`, the `after` version's itinerary's title, trimmed, as one line, or `[]` when it is empty,
    the web app adding the period; for `removed`, `[]`. **A version the item names that is not
    stored gives `[]`, and is never an error**, and the sailing's `latestVersion` stays its newest
    stored version. **They are the search's own**
    (D75): two searches that list one sailing each give only their own changes, and a test holds
    it (`tests/sign_in/sailings_changes.rs`). Its words come from the versions the route reads
    anyway, in a bounded range ("The reads", below).
  - **A known gap, outside the window** (D251): after a check that is cut off, a change older than
    the 7-day window MAY read `null`. `history::compare` keeps a committed `last_change` only when
    nothing is pending (`crates/history/src/compare.rs` lines 333 to 337, the `pending.is_none()` on
    334 to 335), so the retraction of a pending change by the next check also drops the committed
    one from the listing, whose `CHANGE#` item stays but is out of the window's read. A test holds
    it as documented
    (`a_committed_change_past_the_window_reads_none_after_a_retraction_as_documented`); fixing
    `compare` is a later card, and that test MUST then change with it.
  - **The reads**, **all within `REQUEST_DEADLINE`**, which every store is given:
    - **`GET /watches`**: the caller's user (`user_for_identity`, 2 `GetItem`s, or 1 for a caller
      with no user), the `WATCHES` `Query` (1, paged) which gives both the caller's watches and
      every search, the settings (1 `Query`), and **one `Store::latest_check` (1 `Query`) for each
      distinct search of a line that is not paused, made at once**: 4 plus the searches' count, or 3
      plus it for a caller with no user.
    - **`GET /sailings?watch={id}`**: the caller's user (2 `GetItem`s) and the watch (1 `GetItem`),
      after which a 404 reads nothing more; then the same instance reads as `GET /watches` (the
      `WATCHES` `Query`, the settings, and a latest check for each distinct unpaused search), so
      **5 plus the searches' count before the watch's own searches**; then, for each of the
      watch's searches, **at once with the others**: its latest check again only when its line is
      paused (otherwise the instance's read of it is used), its checks whole (1 `Query`) only when
      its latest check failed, its listings (1 `Query`), its changes (`Store::changes_since`, 1
      `Query`), and each listing's sailing's versions (1 `Query` each, the next bullet) and id (1
      `GetItem` each). That is `1 + 1 + 2 * s` for a search with `s` listings, plus 1 when its
      line is paused and 1 when its latest check failed.
    - **A sailing's one read of its versions** (E0.12-T04-S01, D269) is its latest version
      (`Store::latest_versions`, newest first, limit 1), **or, for a sailing with a `new` or
      `changed` item in the window, one bounded, paged `Query` from the oldest version its items
      name** (`Store::versions_from`: the lowest of the changed items' `before` and of every such
      item's `after`), whose newest is its latest version and from which its `changes`' words are
      made. **No request is added**: each listed sailing still has one read of its versions, and
      the reads of one search's sailings are still one after another (D249). **The read is the
      versions from the oldest one a change names**, every version written since, by this search
      or another. **When one search alone writes the sailing's versions**, a sailing changed on `k`
      days of the window reads its `k + 1` newest versions where it read one, so **for 50 listed
      sailings with 12 of them changed once each, the version reads touch 62 items instead of
      50**; a new sailing reads its one version, as before. **When the range holds no version**,
      which only a corrupt store gives, the sailing's latest version is read as well, the one read
      this route adds, so that `latestVersion` never depends on what a change names.
      `api_facts.rs` counts the reads
      (`a_changed_sailings_version_read_is_the_range_from_its_oldest_needed_version`).
    - **The reads that are made at once** are the instance's latest checks and the watch's
      searches, by `src/parallel.rs`: at most 8 at a time, the calling thread's among them, each
      store call ending by the request's deadline. The sailings' own version and id reads of one
      search are still one after another, as before. The history `Api::handle` is given MUST
      therefore be `Sync`.
- **The function serves no page, and `/` is no route** (E0.8-T04-S01, D120 9, D139). v0.7's demo
  page, one HTML document with one inline script and a Content-Security-Policy holding that
  script's SHA-256, was removed when v0.8's web app shipped, with its dependency. **Every method on
  `/` but `OPTIONS`, `HEAD` and `DELETE` among them, answers the one 404 an unknown path
  answers** (D113), with its log line's pattern `other`; `OPTIONS` there is the preflight's 204,
  as on every path since E0.9-T02-S01 (D152). **E0.7-T05-S01's demo was driven
  through that page** (`docs/runs/v0.7-accounts.md`), which that run's record keeps as history.
  The web app (`web/README.md`) is the API's one caller from a browser.
- **Every response the function returns MUST carry `Cache-Control: private, no-store`**, except a
  sailing's history, above, which is `private` with its `max-age`; **no shared cache MAY store
  either**. Every error is JSON, `{"error": "<code>", "message": "<a sentence>"}`. A store's
  error is a 500 with no detail. **No response other than the caller's own user, the acted user's
  own while acting, and `GET /admin/users`' list MAY hold an address, and none MAY hold a token or
  a `sub`.**
- **Each request MUST be logged in one line**: its method, its route's pattern (such as
  `/users/{id}`, never the raw path), its status, on a 401 the refusal's name, the count of
  searches it queued, and, **while an admin acts as another user, `admin <admin's user id>, acting
  as <acted user's id>`** (D212, D252), and nothing else; **each search the queue did not take is a
  warning with its search's id and error code only**. The library makes the lines
  (`Handled::log_lines`, `src/log.rs`) and the binary writes them, so that a test holds their
  exact text, such as `Request GET /watches: status 200, admin <uuid>, acting as <uuid>`. The
  stores' and the queue's calls run inside `spawn_blocking`, bounded by the checker's constants.
- **Every request's calls MUST end by its deadline** (E0.7-T04-S02, D111, D113): `REQUEST_DEADLINE`,
  20 seconds from the request's start, is given to the three `DynamoStore`s and the `SqsQueue`,
  so that no call starts after it and one still running is cut off there. **The function's
  timeout, 25 seconds, leaves 5 to answer, and API Gateway's integration timeout, 29, leaves 4
  for a cold start and the hops**; `infra/README.md` ("The API's timeout") holds the arithmetic and
  `infra/tests/test_api.py` pins it against this constant. **A cut leaves no half-made state**: a
  login cut before its identity item is a 500 with nothing committed, one cut between the admin
  flag and the admins' item is a 500 that the next login puts right, a write cut before its
  `PutItem` is a 500, and a send cut after the write leaves the answer a success, its search logged
  with the code `deadline`, for the next day's dispatcher. `tests/sign_in/deadline.rs` checks both
  over a store and a queue whose calls never end.
- **The stack's Clerk settings are tested here too**: `tests/sign_in/deadline.rs` reads the
  `clerkPublicKey`, `clerkIssuer` and `webOrigin` of `instance.example.json`, at the repository's
  root, which `infra/`'s tests synthesize with and set as `ITINERARYWATCH_CLERK_PUBLIC_KEY`,
  `ITINERARYWATCH_CLERK_ISSUER` and the one authorized party, and checks that `config_from` and
  `Api::new` accept them (E0.9-T01-S01).
- **The facts', days' and reads' tests are `tests/sign_in/api_facts.rs`** (E0.12-T02-S03): the
  stop rule and its edges at midnight, a failed check, a paused line, no check, a caller with no
  user, that nothing of another user's watches is told but the date and the flag, unreadable
  settings, the 7-day window and each kind of change, the listing and the change items agreeing,
  `lastReadDay` against `GET /admin/searches`, and each route's reads counted and made at once;
  `src/checks.rs`' and `src/parallel.rs`' own tests check the rule, the overlap and the limit.
- **Acting's tests are `tests/sign_in/act_as.rs`** (E0.12-T02-S05): a caller who is no admin
  sending the header, an admin acting as an admin, as themselves, as a missing user and with a
  malformed id on every route; a malformed or doubled header and a missing token byte for byte an
  unknown path's 404, refused before any read; each admin route and `POST /login` while acting;
  each user route answering as the acted user and a watch made while acting being theirs; and the
  log line's exact text. `sailings.rs` holds that `?user=` names the acted user, `api_facts.rs`
  that `GET /watches` and `GET /sailings?watch=` while acting are byte for byte the acted user's
  own answers, with the instance's facts, and `admin_users.rs` the users' item on login
  (idempotent, cut off before it) and `GET /admin/users`.
- **The admin routes' tests are `tests/sign_in/admin_routes.rs`** (the one 404, the unserved
  methods and `OPTIONS`), `admin_routes_searches.rs`, `admin_routes_lines.rs` and
  `admin_routes_settings.rs`, with `admin_routes_support.rs`'s helpers, over
  `store::MemorySettingsStore` beside the other stores, and `src/admin.rs`'s own tests check a
  search's standing, a line's sums, each refusal's code and each line's caps against its
  adapter's constant.
- **Its tests sign their tokens with an RSA key made at test time**; no private key MAY be
  committed, and no test MAY reach Clerk, AWS or a cruise line; the watches' tests run over
  `watch::MemoryWatchStore`, `account::MemoryAccountStore`, `history::MemoryStore`, seeded through
  `history::record_check`, and a fake queue. A path's `?` starts its query in the tests' requests,
  as API Gateway's `rawQueryString` holds it apart from `rawPath`; a sailing's tests pass
  `?user=`. **The application
  stack deploys it since E0.7-T04-S02**, which sets `ITINERARYWATCH_QUEUE_URL` and grants
  `sqs:SendMessage` on the checks queue (`infra/README.md`, "The API").

## `http-check`

**Each command makes exactly one request**, with no retry and no redirect followed, and prints its
status, the headers worth reading and a summary. **It MUST NOT be run in a loop**, and a request to
a cruise line MUST stay as gentle as the epic's rules say. Cookies are printed by name only, and a
header's value only when it is on the allowlist in `http-check/src/output.rs`.

```sh
cargo run --release -p http-check -- tls-echo      # GET https://tls.peet.ws/api/all
cargo run --release -p http-check -- akamai-echo   # GET https://whatismyip.akamai.com/advanced?debug
cargo run --release -p http-check -- celebrity     # Celebrity's cruiseSearch POST, Brand: C
cargo run --release -p http-check -- norwegian     # Norwegian's search GET, Cookie: ak_country=USA
```

- **`--body-out <path>` also writes the decompressed body to a file.** A body MUST NOT be committed
  unless it is checked for personal data and secrets first.
- **The TLS backend is a cargo feature.** `rustls` is the default: reqwest's rustls with its
  aws-lc-rs crypto provider, which cross-compiles for Lambda. `native-tls` links the system's
  OpenSSL, needs its headers (`libssl-dev` and `pkg-config` on Ubuntu), and MUST stay
  non-default, since OpenSSL does not cross-compile in CI's Lambda build. CI checks only the
  default build.

```sh
cargo run --release -p http-check --no-default-features --features native-tls -- tls-echo
```

- **With both features built in, `--tls rustls` or `--tls native-tls` picks one**; `backends`
  lists those built in and makes no request.
