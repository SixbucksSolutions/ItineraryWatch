//! The sailings' routes (E0.8-T01-S02, E0.8-T06-S01, E0.12-T02-S03, E0.12-T04-S01; D66, D76, D83,
//! D97, D104, D108, D112, D113, D117, D120, D125, D140, D141, D143, D209, D247, D266, D269): `GET
//! /sailings/{id}?user=
//! {userId}`, a sailing's history, and `GET /sailings?watch={id}`, the sailings a watch's searches
//! have listed.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Both routes read only the history table**, through the `history` crate's [`history::Store`]
//!   and [`SailingIds`], and the caller's user and watches; **neither MAY write, queue or read a
//!   cruise line** (D120, 5). Neither makes a sailing's id: only a check does (D143).
//! - **A sailing is named by its id alone** (D140): a `UUIDv4` the service made, checked by the one
//!   parser D108 names, `watch::parse_uuid_v4`, so that a malformed id, upper case or another
//!   version among them, is the one 404 before any read. **The sailing is found by its id's lookup
//!   only when the id item of the key the lookup names holds the same id**
//!   (`history::sailing_by_id`), so a lookup left over by a writer that lost never resolves. A free
//!   id and a leftover lookup are each the one 404. **The path `/sailings/{line}/{ship}/{date}` is
//!   no route** (D140, 3): it is the one 404 for a path no route has, with no redirect.
//! - **Its query MUST be exactly `user=<the caller's own user id>`** (D125), the id `POST /login`
//!   returns, so that a browser's cache, which does not key on `Authorization`, keys each user's
//!   answer apart. A missing, empty, malformed or other id, any other parameter, and a caller with
//!   no user are each the one 404. **It is checked only after authentication**, against the user
//!   the caller's identity points at, **or, while an admin acts as another user, against the acted
//!   user, whom it MUST name** (E0.12-T02-S05, D252), and **the query MUST NOT be logged**: the log
//!   names the route's pattern only, and, while acting, the two ids D252 has it name.
//! - **A sailing's history is answered only to a caller one of whose own watches holds a search
//!   that has a `LISTED#<sailing key>` item**, listed today or not (D120, 5). **Every other case is
//!   the one 404, with identical headers and body** (D113): a caller with no user, a malformed or
//!   free id, a leftover lookup, a sailing no search of the caller's has listed, another user's,
//!   and a sailing with no version. **Each of the caller's searches of the sailing's line is asked
//!   for its one listing** (`Store::listing`, a `GetItem`), and **the sailing's versions are read
//!   only once one is found**. What the history holds is shared by every search that reads the
//!   sailing, by design (D125, 2).
//! - **Its body is `{id, line, ship, date, versions, listings}`**. **Its versions come oldest
//!   first**, each its record in the `sailing` crate's JSON (D59), when it was first and last read,
//!   and, after the first, what changed from the one before in the words a summary uses
//!   (`summary::differences`, D97). **Its listings come one for each of the caller's searches with
//!   a listing of it, in the order of the search's id** (D112), each with the URL the caller's
//!   watch holds for it (the least in byte order when two of the caller's watches hold one search
//!   under two URLs, as D108 has it), whether it is listed now, and its spans of UTC days (D76).
//! - **A sailing's history is sent `Cache-Control: private, max-age=<n>`**, `n` the seconds until
//!   the next 12:00:00 UTC strictly after the request ([`max_age`]), the notifier's backstop
//!   (D117), by which the day's checks are done (D83, D120, 8). Every other answer, the 404
//!   included, is `private, no-store`.
//! - **`GET /sailings?watch={id}` answers one of the caller's own owned watches**, by its id, the
//!   query exactly one `watch` parameter; a missing, empty or repeated parameter, any other
//!   parameter, a malformed id, a free one, another user's and a v0.6 watch's are each the one
//!   404. **For each of the watch's searches, in the order of its id**: its line, the watch's URL,
//!   its latest check (its day, when it was read, and `read` with its count or `failed` with its
//!   D9 reason, never its detail; `null` before its first), **its `lastReadDay`**, and the
//!   sailings it has a listing of, by date and then ship, each with **its `id`, or `null` for a
//!   sailing with none** (D143, 6), whether it is listed now, its first and last listed days, its
//!   latest version's number, **its `changeDays`, its `changes` and its `lastChangeDay`**. **Beside
//!   `searches`,
//!   the answer holds `lastCheckDay` and `checksStopped`** (D247, `crate::checks`), the instance's.
//! - **A search's `lastReadDay` is its latest read check's day, or `null`** (D247), as `GET
//!   /admin/searches` decides it (`crate::admin::last_read_day`). The search's latest check is
//!   read already: **when it was read, its day is the answer and nothing more is read**; when it
//!   failed, the search's checks are read whole (`Store::checks`, one `Query`) to find the latest
//!   read one; with no check there is none.
//! - **A sailing's `changeDays` are the UTC days of its changes in the last 7 UTC days, counting
//!   today**: today and the 6 days before it by the function's UTC day, **newest first, each day once** (D247, the
//!   mock's "last 7 days"). **Every kind counts, `new`, `changed` and `removed`**, each by the UTC
//!   day of the check that reported it, so a sailing no longer listed still has its days. They are
//!   read from the search's `CHANGE#` items from the window's first day on (`Store::changes_since`,
//!   one bounded `Query` a search), never all of them. **Its `lastChangeDay` is the newest of its
//!   `changeDays` when it has any, else the day of the listing's `last_change` when that is before
//!   the window, else `null`** (D251), so no change older than the window is read, and **inside the
//!   window the two never disagree**: a listing's day inside it that no change item backs is a
//!   pending change, which a cut-off check wrote and a later check finishes or retracts. **Outside
//!   the window there is a known gap**: a retracted pending change drops the listing's committed
//!   `last_change` (`crates/history/src/compare.rs` lines 333 to 337), so an older change MAY read
//!   `null`.
//!   **A test holds that the listing and the `CHANGE#` items agree.**
//! - **A sailing's `changes` are what a watch's page says of its changes** (E0.12-T04-S01, D266,
//!   D269), so that the page reads no sailing's history: `[{"day", "kind", "words"}]`, **one for
//!   each of the search's `CHANGE#` items of the sailing in the same window, newest first, so that
//!   their days are exactly its `changeDays`**, and `[]` for a sailing with none. `kind` is the
//!   item's own, `new`, `changed` or `removed`. **`words` are a `changed` sailing's
//!   `summary::differences` from the item's `before` version to its `after`**, the search's own
//!   view (D75), which equal the `changes` `GET /sailings/{id}` gives the `after` version when no
//!   other search wrote a version between the two, since every search that reads a sailing
//!   numbers its versions in one sequence (`history::compare`'s `version_for`); **a `new` one's
//!   `after` version's itinerary's title**, trimmed, as one line, or none when it is empty; and
//!   none for a `removed` one. **A version the item names that is not stored gives none, never an
//!   error**, and leaves the sailing's `latestVersion` its newest stored version. They are a
//!   search's own (D75): two searches that list one sailing each give only their own changes.
//! - **The instance's facts are read after the watch is found**, so that a 404 reads no settings
//!   and no one else's watch: the settings, the one `Query` of `WATCHES`, and each unpaused
//!   search's latest check, at once (`crate::checks`). **A watch's own search whose latest check
//!   was read for the facts is not read again**; one of a paused line is read here. The watch's
//!   own searches are read at once too (`crate::parallel`).
//! - **Each search's latest check is one read** (`Store::latest_check`) **and its listings
//!   another** (`Store::listings`), without its checks, and each listed sailing's versions and id
//!   one read each (`SailingIds::sailing_id`). **A sailing's one read of its versions is its latest
//!   version** (`Store::latest_versions`), **or, for a sailing with a `new` or `changed` change in
//!   the window, every version from the oldest number those changes name on**
//!   (`Store::versions_from`, one bounded `Query`, D269), whose newest is its latest: no request is
//!   added. **That read is the versions from the oldest one a change names**, so it holds every
//!   version written since, by this search or by another that reads the sailing. **When it holds
//!   none, which only a corrupt store gives, the sailing's latest version is read as well**
//!   (`Store::latest_versions`), so that its `latestVersion` never depends on what a change names.
//!   It is `private, no-store`, since it follows a watch its caller changes (D120, 8).
//! - **A time is RFC 3339 in UTC, whole seconds, with `Z`**, through the `utc` crate; a day is
//!   `YYYY-MM-DD`. Both are machine formats, which the web app formats for a person (D67).

use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use account::{AccountStore, UserId};
use checker::{days_searches_of, line_search_id};
use history::{
    Change, ChangeKind, CheckRecord, CheckResult, Listing, SailingIds, SearchId, UtcSeconds,
    Version, sailing_by_id,
};
use sailing::{CruiseLine, Date, SailingKey};
use serde_json::{Map, Value, json};
use store::SettingsStore;
use watch::{OwnedWatchStore, WatchStore, parse_uuid_v4};

use crate::admin::last_read_day;
use crate::api::{Answer, Failure, Who};
use crate::checks::{InstanceChecks, day_of, days_before, instance_checks};
use crate::parallel::concurrently;
use crate::watches::{target, user_of};

/// The seconds in a UTC day, which counts no leap second.
const DAY_SECONDS: u64 = 86_400;

/// The second of a UTC day at which a sailing's cached history ends: 12:00:00 UTC, the notifier's
/// backstop (D117), by which the day's checks are done.
pub const FRESH_UNTIL: u64 = 12 * 3600;

/// The seconds from `now`, in Unix seconds, until the next 12:00:00 UTC strictly after it: from 1,
/// at 11:59:59, to 86,400, at 12:00:00 exactly.
#[must_use]
pub const fn max_age(now: u64) -> u64 {
    let second = now % DAY_SECONDS;
    if second < FRESH_UNTIL {
        FRESH_UNTIL - second
    } else {
        DAY_SECONDS - second + FRESH_UNTIL
    }
}

/// The value of a query that is exactly one parameter `name` with a non-empty value, as
/// `watch=<id>` for `GET /sailings` and `user=<id>` for a sailing's history.
fn only_parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let (named, value) = query.split_once('=')?;
    (named == name && !value.is_empty() && !value.contains(['&', '='])).then_some(value)
}

/// `GET /sailings/{id}`: the sailing's versions and the caller's listings of it, with the seconds
/// its answer MAY be cached for, or the one 404.
pub(crate) fn sailing<A, W, H>(
    accounts: &A,
    watches: &W,
    history: &H,
    who: &Who<'_>,
    id: &str,
    query: &str,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: WatchStore,
    H: SailingIds,
{
    let id = parse_uuid_v4(id).ok_or(Failure::NotFound)?;
    let user = user_of(accounts, who)?.ok_or(Failure::NotFound)?;
    let named = only_parameter(query, "user")
        .and_then(|text| UserId::parse(text).ok())
        .ok_or(Failure::NotFound)?;
    if named != user {
        return Err(Failure::NotFound);
    }
    // A free id and a leftover lookup are each no sailing.
    let key = sailing_by_id(history, id)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?;
    let mut listings = Vec::new();
    for (id, (cruise_line, url)) in callers_searches(watches, user)? {
        // A sailing key holds its line, so only a search of that line can list it.
        if cruise_line != key.cruise_line {
            continue;
        }
        if let Some(listing) = history.listing(&id, &key).map_err(|_| Failure::Store)? {
            listings.push(json!({
                "cruiseLine": cruise_line,
                "url": url,
                "listed": listing.listed,
                "spans": listing.spans,
            }));
        }
    }
    if listings.is_empty() {
        return Err(Failure::NotFound);
    }
    let versions = history.versions(&key).map_err(|_| Failure::Store)?;
    if versions.is_empty() {
        return Err(Failure::NotFound);
    }
    let mut written = Vec::with_capacity(versions.len());
    let mut before: Option<&Version> = None;
    for version in &versions {
        let changes = before.map_or_else(Vec::new, |before| {
            summary::differences(&before.sailing, &version.sailing)
        });
        let record = serde_json::to_value(&version.sailing).map_err(|_| Failure::Store)?;
        written.push(json!({
            "number": version.number,
            "sailing": record,
            "firstRead": rfc3339(version.first_read),
            "lastRead": rfc3339(version.last_read),
            "changes": changes,
        }));
        before = Some(version);
    }
    Ok(Answer::Sailing {
        body: json!({
            "id": id.hyphenated().to_string(),
            "line": key.cruise_line,
            "ship": key.ship,
            "date": key.departure,
            "versions": written,
            "listings": listings,
        }),
        max_age: max_age(now),
    })
}

/// How many UTC days a sailing's `changeDays` look back, today's among them: today and the 6 days
/// before it (D247, the mock's "last 7 days").
const CHANGE_WINDOW_DAYS: u64 = 7;

/// `GET /sailings?watch={id}`: each of the caller's watch's searches, with its latest check, the
/// day it was last read, and the sailings it has a listing of with their days of change; and the
/// instance's `lastCheckDay` and `checksStopped` (D247). Or the one 404.
pub(crate) fn of_watch<A, W, H, S>(
    accounts: &A,
    watches: &W,
    history: &H,
    settings: &S,
    who: &Who<'_>,
    query: &str,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: OwnedWatchStore,
    H: SailingIds + Sync,
    S: SettingsStore,
{
    let text = only_parameter(query, "watch").ok_or(Failure::NotFound)?;
    let (user, id) = target(accounts, who, text)?;
    let watch = watches
        .owned_watch(user.to_uuid(), &id)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?
        .into_watch();
    // The watch is the caller's, so the instance's checks are read now and not before: a 404 reads
    // no settings and no one else's watches.
    let all = watches.watches().map_err(|_| Failure::Store)?;
    let instance = instance_checks(settings, history, &days_searches_of(&all), now)?;
    let window = Window {
        today: day_of(now)?,
        first: days_before(now, CHANGE_WINDOW_DAYS - 1)?,
    };
    let mut searches = Vec::with_capacity(watch.searches().len());
    for search in watch.searches() {
        // The API checked the URL when it was written; one its adapter now refuses is a fault.
        let id = line_search_id(search.cruise_line(), search.url()).map_err(|_| Failure::Store)?;
        searches.push((id, search.cruise_line(), search.url()));
    }
    searches.sort_by(|a, b| a.0.cmp(&b.0));
    // The watch's own searches, a few at most (one a line), are read at once too.
    let written = concurrently(&searches, |(id, cruise_line, url)| {
        of_search(history, &instance, window, id, *cruise_line, url)
    })
    .into_iter()
    .collect::<Result<Vec<Value>, Failure>>()?;
    let mut fields = Map::new();
    fields.insert("searches".to_owned(), Value::Array(written));
    instance.facts.put_into(&mut fields);
    Ok(Answer::Sailings(Value::Object(fields)))
}

/// The days of `GET /sailings?watch=`'s `changeDays`: from `first` to `today`, both inclusive.
#[derive(Clone, Copy)]
struct Window {
    /// Today, by the function's UTC day.
    today: Date,
    /// The first day of the window: 6 days before today.
    first: Date,
}

/// One of the watch's searches as `GET /sailings?watch=` writes it.
///
/// Its reads, in order: its latest check (not read again when `instance` has it), when that check
/// failed its checks whole (`Store::checks`) to find the latest read one, its listings, its changes
/// of the last 7 days (`Store::changes_since`, one `Query`), its sailings' versions (one `Query`
/// each: a sailing's latest, or for one with a `new` or `changed` change in the window those from
/// the oldest the changes name, `Store::versions_from`) and its sailings' ids (one `GetItem` each).
fn of_search<H: SailingIds>(
    history: &H,
    instance: &InstanceChecks,
    window: Window,
    id: &SearchId,
    cruise_line: CruiseLine,
    url: &str,
) -> Result<Value, Failure> {
    let latest = match instance.latest(id) {
        Some(latest) => latest.clone(),
        // A paused line's search was not read for the instance's facts.
        None => history.latest_check(id).map_err(|_| Failure::Store)?,
    };
    let last_read_day = match &latest {
        None => None,
        // The latest check was read: it is the latest read check, and nothing more is read.
        Some(check) if matches!(check.result, CheckResult::Read { .. }) => Some(check.day),
        Some(_) => last_read_day(&history.checks(id).map_err(|_| Failure::Store)?),
    };
    let latest = latest.as_ref().map(check_json);
    let listings = history.listings(id).map_err(|_| Failure::Store)?;
    let keys: Vec<SailingKey> = listings.keys().cloned().collect();
    let in_window = in_window(
        history
            .changes_since(id, window.first)
            .map_err(|_| Failure::Store)?,
        window,
    );
    let read = versions_read(history, &keys, &in_window)?;
    let changes = change_days(&in_window);
    let mut listed: Vec<&Listing> = listings.values().collect();
    listed.sort_by(|a, b| (a.key.departure, &a.key.ship).cmp(&(b.key.departure, &b.key.ship)));
    let mut sailings: Vec<Value> = Vec::with_capacity(listed.len());
    for listing in listed {
        // No id is made here: a sailing with none is `null`, which the web app shows unlinked.
        let sailing_id = history
            .sailing_id(&listing.key)
            .map_err(|_| Failure::Store)?
            .map(|id| id.hyphenated().to_string());
        let versions = read.get(&listing.key).map_or(&[][..], Vec::as_slice);
        let of_sailing = changes.get(&listing.key).map_or(&[][..], Vec::as_slice);
        let days: Vec<Date> = of_sailing.iter().map(|change| change.day).collect();
        let written: Vec<Value> = of_sailing
            .iter()
            .map(|change| change_json(change, versions))
            .collect();
        sailings.push(json!({
            "id": sailing_id,
            "line": listing.key.cruise_line,
            "ship": listing.key.ship,
            "date": listing.key.departure,
            "listed": listing.listed,
            "firstListed": listing.first_listed(),
            "lastListed": listing.last_listed(),
            "latestVersion": versions.last().map(|version| version.number),
            "changeDays": days,
            "changes": written,
            "lastChangeDay": last_change_day(listing, &days, window),
        }));
    }
    Ok(json!({
        "cruiseLine": cruise_line,
        "url": url,
        "latestCheck": latest,
        "lastReadDay": last_read_day,
        "sailings": sailings,
    }))
}

/// The changes of `changes`, a search's `CHANGE#` items from the window's first day on, that are
/// in the window: a change dated after today, which no check makes, is left out.
fn in_window(mut changes: Vec<Change>, window: Window) -> Vec<Change> {
    changes.retain(|change| (window.first..=window.today).contains(&change.day));
    changes
}

/// Each sailing's changes in the window, from `changes`, newest first, **its `changeDays` being
/// their days**. A search has at most one `CHANGE#` item a sailing and a day, since the day and
/// the sailing are its key, so each day is there once.
///
/// **Every kind counts, `new`, `changed` and `removed`** (D247, the mock's "news"), **each by the
/// UTC day of the check that reported it**, the item's own day. **A sailing no longer listed is
/// still given its days**: its `removed` change is among them.
fn change_days(changes: &[Change]) -> BTreeMap<SailingKey, Vec<&Change>> {
    let mut found: BTreeMap<SailingKey, Vec<&Change>> = BTreeMap::new();
    for change in changes {
        let of_sailing = found.entry(change.key.clone()).or_default();
        if of_sailing.iter().all(|other| other.day != change.day) {
            of_sailing.push(change);
        }
    }
    for of_sailing in found.values_mut() {
        of_sailing.sort_unstable_by_key(|change| std::cmp::Reverse(change.day));
    }
    found
}

/// The version numbers a change names, whose records its words are made from: a `changed` one's
/// before and after, a `new` one's after, and none of a `removed` one's.
fn numbers_named(change: &Change) -> [Option<u32>; 2] {
    match change.kind {
        ChangeKind::Changed => [change.before, change.after],
        ChangeKind::New => [None, change.after],
        ChangeKind::Removed => [None, None],
    }
}

/// The versions read of each of `keys`, oldest first (E0.12-T04-S01, D269): **for a sailing with a
/// `new` or `changed` change in `changes`, every version from the oldest number one of them names
/// on** (`Store::versions_from`, one bounded `Query`), and **for every other sailing its latest
/// version alone** (`Store::latest_versions`, one `Query` each). Either way the newest read is the
/// sailing's latest version, and no read is added: each sailing's one read of its versions is
/// still one, made one after another.
///
/// **A sailing's latest version MUST NOT depend on what its changes name** (D269). When the
/// versions from the oldest number named are none, which only a corrupt store gives, since a
/// change names only a version its check stored, the sailing's latest version is read as every
/// other sailing's is (`Store::latest_versions`): that one extra read is made in that case only.
fn versions_read<H: SailingIds>(
    history: &H,
    keys: &[SailingKey],
    changes: &[Change],
) -> Result<BTreeMap<SailingKey, Vec<Version>>, Failure> {
    let mut oldest: BTreeMap<&SailingKey, u32> = BTreeMap::new();
    for change in changes {
        for number in numbers_named(change).into_iter().flatten() {
            oldest
                .entry(&change.key)
                .and_modify(|first| *first = (*first).min(number))
                .or_insert(number);
        }
    }
    let mut read: BTreeMap<SailingKey, Vec<Version>> = BTreeMap::new();
    let mut rest: Vec<SailingKey> = Vec::new();
    for key in keys {
        match oldest.get(key) {
            Some(&first) => {
                let versions = history
                    .versions_from(key, first)
                    .map_err(|_| Failure::Store)?;
                if versions.is_empty() {
                    rest.push(key.clone());
                } else {
                    read.insert(key.clone(), versions);
                }
            }
            None => rest.push(key.clone()),
        }
    }
    if !rest.is_empty() {
        let newest = history.latest_versions(&rest).map_err(|_| Failure::Store)?;
        for (key, version) in newest {
            read.insert(key, vec![version]);
        }
    }
    Ok(read)
}

/// One change as `GET /sailings?watch=`'s `changes` gives it (E0.12-T04-S01, D266, D269):
/// `{"day", "kind", "words"}`, `kind` the `CHANGE#` item's own, in `history::ChangeKind`'s JSON.
///
/// **Its `words`**: a `changed` sailing's are `summary::differences` from its `before` version to
/// its `after`, the search's own view (D75), which equal the `changes` `GET /sailings/{id}` gives
/// the `after` version when no other search wrote a version between the two; a `new` one's are its
/// `after` version's itinerary's title, trimmed, as one line, or none when that is empty, the web
/// app adding the period; a `removed` one's are none. **A version the item names that `versions`
/// lacks gives none, and is never an error.**
fn change_json(change: &Change, versions: &[Version]) -> Value {
    let find = |number: Option<u32>| {
        number.and_then(|number| versions.iter().find(|version| version.number == number))
    };
    let words: Vec<String> = match change.kind {
        ChangeKind::Changed => match (find(change.before), find(change.after)) {
            (Some(before), Some(after)) => summary::differences(&before.sailing, &after.sailing),
            _ => Vec::new(),
        },
        ChangeKind::New => find(change.after)
            .map(|after| after.sailing.itinerary.title.trim())
            .filter(|title| !title.is_empty())
            .map_or_else(Vec::new, |title| vec![title.to_owned()]),
        ChangeKind::Removed => Vec::new(),
    };
    json!({
        "day": change.day,
        "kind": change.kind,
        "words": words,
    })
}

/// A sailing's last day of change, of any age (D251): **the newest of its `days`** (its
/// `changeDays`, newest first) **when there is one, else the listing's last change's day when it
/// is before the window, else none**. A listing's day inside the window that no change item
/// backs is a pending change, one a cut-off check wrote the listing for and not its `CHANGE#`
/// item, so it is none until the check is finished or retracted, and inside the window the two
/// fields never disagree. **None for a sailing never changed since its baseline.**
///
/// **Known gap, outside the window:** a check cut off after the listing's write and then retracted
/// by the next read (`history::compare`, `crates/history/src/compare.rs` lines 333 to 337, which
/// keeps a committed `last_change` only when nothing is pending) leaves the listing with none, so a
/// change older than the window MAY read none.
fn last_change_day(listing: &Listing, days: &[Date], window: Window) -> Option<Date> {
    days.first().copied().or_else(|| {
        listing
            .last_change
            .as_ref()
            .map(|change| change.day)
            .filter(|day| *day < window.first)
    })
}

/// The caller's searches, by id: each distinct search the caller's own owned watches hold, with
/// its line and the least of its URLs among them in byte order (D108). A URL its line's adapter
/// refuses names no search, and so lists no sailing; an unreadable watch item is left out, since
/// whose it is cannot be known.
fn callers_searches<W: WatchStore>(
    watches: &W,
    user: UserId,
) -> Result<BTreeMap<SearchId, (CruiseLine, String)>, Failure> {
    let owner = user.to_uuid();
    let mut searches: BTreeMap<SearchId, (CruiseLine, String)> = BTreeMap::new();
    for watch in watches
        .watches()
        .map_err(|_| Failure::Store)?
        .into_iter()
        .filter_map(Result::ok)
        .filter(|watch| watch.owner() == Some(owner))
    {
        for search in watch.searches() {
            let Ok(id) = line_search_id(search.cruise_line(), search.url()) else {
                continue;
            };
            searches
                .entry(id)
                .and_modify(|(_, url)| {
                    if search.url() < url.as_str() {
                        search.url().clone_into(url);
                    }
                })
                .or_insert_with(|| (search.cruise_line(), search.url().to_owned()));
        }
    }
    Ok(searches)
}

/// A stored check as `GET /sailings?watch=` gives it: `{"day", "readAt", "outcome": "read",
/// "sailings"}`, or `{"day", "readAt", "outcome": "failed", "reason"}` with its D9 reason and
/// never its detail.
pub(crate) fn check_json(check: &CheckRecord) -> Value {
    let read_at = rfc3339(check.read_at);
    match &check.result {
        CheckResult::Read { sailings } => json!({
            "day": check.day,
            "readAt": read_at,
            "outcome": "read",
            "sailings": sailings,
        }),
        CheckResult::Failed(failure) => json!({
            "day": check.day,
            "readAt": read_at,
            "outcome": "failed",
            "reason": failure.reason,
        }),
    }
}

/// An instant as RFC 3339 in UTC, whole seconds, with `Z`: `utc`'s one format. An instant before
/// 1970, or past what the clock holds, is written as 1970-01-01T00:00:00Z.
fn rfc3339(at: UtcSeconds) -> String {
    let instant = u64::try_from(at.0)
        .ok()
        .and_then(|seconds| UNIX_EPOCH.checked_add(Duration::from_secs(seconds)))
        .unwrap_or(UNIX_EPOCH);
    utc::iso8601(instant)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2027-01-15 00:00:00 UTC, in Unix seconds.
    const MIDNIGHT: u64 = 1_799_971_200;

    #[test]
    fn a_sailing_is_cached_until_the_next_noon_utc_strictly_after_now() {
        assert_eq!(FRESH_UNTIL, 43_200);
        for (time, offset, seconds) in [
            ("00:00:00", 0, 43_200),
            ("08:00:00", 8 * 3600, 4 * 3600),
            ("11:59:59", FRESH_UNTIL - 1, 1),
            ("12:00:00", FRESH_UNTIL, 86_400),
            ("12:00:01", FRESH_UNTIL + 1, 86_399),
            ("23:59:59", DAY_SECONDS - 1, 43_201),
        ] {
            assert_eq!(max_age(MIDNIGHT + offset), seconds, "{time}");
        }
        assert_eq!(max_age(0), 43_200);
    }

    #[test]
    fn the_query_is_exactly_one_parameter_of_its_name() {
        assert_eq!(only_parameter("watch=abc", "watch"), Some("abc"));
        assert_eq!(only_parameter("user=abc", "user"), Some("abc"));
        assert_eq!(only_parameter("user=abc", "watch"), None);
        assert_eq!(only_parameter("watch=abc", "user"), None);
        for query in [
            "",
            "watch",
            "watch=",
            "Watch=abc",
            "watch=abc&watch=def",
            "watch=abc&x=1",
            "x=1&watch=abc",
            "watch=a=b",
            "watches=abc",
        ] {
            assert_eq!(only_parameter(query, "watch"), None, "{query}");
        }
    }

    #[test]
    fn a_time_is_rfc_3339_utc_in_whole_seconds() {
        assert_eq!(rfc3339(UtcSeconds(1_796_119_392)), "2026-12-01T10:03:12Z");
        assert_eq!(rfc3339(UtcSeconds(-1)), "1970-01-01T00:00:00Z");
    }
}
