//! The sailings' routes (E0.8-T01-S02, E0.8-T06-S01; D66, D76, D83, D97, D104, D108, D112, D113,
//! D117, D120, D125, D140, D141, D143): `GET /sailings/{id}?user={userId}`, a sailing's history,
//! and `GET /sailings?watch={id}`, the sailings a watch's searches have listed.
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
//!   the caller's identity points at, and **it MUST NOT be logged**: the log names the route's
//!   pattern only.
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
//!   D9 reason, never its detail; `null` before its first), and the sailings it has a listing of,
//!   by date and then ship, each with **its `id`, or `null` for a sailing with none** (D143, 6),
//!   whether it is listed now, its first and last listed days and its latest version's number.
//!   Each search's latest check is one read (`Store::latest_check`) and its listings another
//!   (`Store::listings`), without its checks, and each listed sailing's id one `GetItem`
//!   (`SailingIds::sailing_id`). It is `private, no-store`, since it follows a watch its caller
//!   changes (D120, 8).
//! - **A time is RFC 3339 in UTC, whole seconds, with `Z`**, through the `utc` crate; a day is
//!   `YYYY-MM-DD`. Both are machine formats, which the web app formats for a person (D67).

use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use account::{AccountStore, UserId};
use checker::line_search_id;
use history::{
    CheckRecord, CheckResult, Listing, SailingIds, SearchId, UtcSeconds, Version, sailing_by_id,
};
use sailing::{CruiseLine, SailingKey};
use serde_json::{Value, json};
use watch::{OwnedWatchStore, WatchStore, parse_uuid_v4};

use crate::api::{Answer, Failure};
use crate::token::Caller;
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
    caller: &Caller,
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
    let user = user_of(accounts, caller)?.ok_or(Failure::NotFound)?;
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

/// `GET /sailings?watch={id}`: each of the caller's watch's searches, with its latest check and
/// the sailings it has a listing of, or the one 404.
pub(crate) fn of_watch<A, W, H>(
    accounts: &A,
    watches: &W,
    history: &H,
    caller: &Caller,
    query: &str,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: OwnedWatchStore,
    H: SailingIds,
{
    let text = only_parameter(query, "watch").ok_or(Failure::NotFound)?;
    let (user, id) = target(accounts, caller, text)?;
    let watch = watches
        .owned_watch(user.to_uuid(), &id)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?
        .into_watch();
    let mut searches = Vec::with_capacity(watch.searches().len());
    for search in watch.searches() {
        // The API checked the URL when it was written; one its adapter now refuses is a fault.
        let id = line_search_id(search.cruise_line(), search.url()).map_err(|_| Failure::Store)?;
        searches.push((id, search.cruise_line(), search.url()));
    }
    searches.sort_by(|a, b| a.0.cmp(&b.0));
    let mut written = Vec::with_capacity(searches.len());
    for (id, cruise_line, url) in searches {
        let latest = history
            .latest_check(&id)
            .map_err(|_| Failure::Store)?
            .map(|check| check_json(&check));
        let listings = history.listings(&id).map_err(|_| Failure::Store)?;
        let keys: Vec<SailingKey> = listings.keys().cloned().collect();
        let newest = if keys.is_empty() {
            BTreeMap::new()
        } else {
            history.latest_versions(&keys).map_err(|_| Failure::Store)?
        };
        let mut listed: Vec<&Listing> = listings.values().collect();
        listed.sort_by(|a, b| (a.key.departure, &a.key.ship).cmp(&(b.key.departure, &b.key.ship)));
        let mut sailings: Vec<Value> = Vec::with_capacity(listed.len());
        for listing in listed {
            // No id is made here: a sailing with none is `null`, which the web app shows unlinked.
            let id = history
                .sailing_id(&listing.key)
                .map_err(|_| Failure::Store)?
                .map(|id| id.hyphenated().to_string());
            sailings.push(json!({
                    "id": id,
                    "line": listing.key.cruise_line,
                    "ship": listing.key.ship,
                    "date": listing.key.departure,
                    "listed": listing.listed,
                    "firstListed": listing.first_listed(),
                    "lastListed": listing.last_listed(),
                    "latestVersion": newest.get(&listing.key).map(|version| version.number),
            }));
        }
        written.push(json!({
            "cruiseLine": cruise_line,
            "url": url,
            "latestCheck": latest,
            "sailings": sailings,
        }));
    }
    Ok(Answer::Sailings(json!({ "searches": written })))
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
