//! The sailings' routes (E0.8-T01-S02; D66, D75, D76, D83, D97, D108, D112, D113, D117, D120,
//! D124, D125): `GET /sailings/{line}/{ship}/{date}?user={id}`, a sailing's history, and
//! `GET /sailings?watch={id}`, the sailings a watch's searches have listed.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Both routes read only the history table**, through the `history` crate's [`Store`], and
//!   the caller's user and watches; **neither MAY write, queue or read a cruise line** (D120, 5).
//! - **The sailing key MUST be built from the path's three segments** (D75), never taken from the
//!   path whole: `{line}` the snake-case line (`celebrity`, `norwegian`), `{ship}` the ship's name
//!   as one percent-encoded segment, as `summary::WebOrigin::sailing_url` encodes it (D124), and
//!   `{date}` `YYYY-MM-DD`. The segment is percent-decoded once here, as UTF-8, from the path the
//!   request event holds; whether API Gateway has already decoded that path is to be settled by a
//!   live check. A line that is not one, a malformed escape, a name that is empty or not UTF-8, a
//!   key over [`store::MAX_KEY_BYTES`] and a date that is not a real one written `YYYY-MM-DD` are
//!   each the one 404.
//! - **Its query MUST be exactly `user=<the caller's own user id>`** (D125), the id `POST /login`
//!   returns, so that a browser's cache, which does not key on `Authorization`, keys each user's
//!   answer apart. A missing, empty, malformed or other id, any other parameter, and a caller with
//!   no user are each the one 404. **It is checked only after authentication**, against the user
//!   the caller's identity points at, and **it MUST NOT be logged**: the log names the route's
//!   pattern only.
//! - **A sailing's history is answered only to a caller one of whose own watches holds a search
//!   that has a `LISTED#<sailing key>` item**, listed today or not (D120, 5). **Every other case is
//!   the one 404, with identical headers and body** (D113): a caller with no user, a sailing no
//!   search of the caller's has listed, another user's, and a sailing with no version. **Each of
//!   the caller's searches of the sailing's line is asked for its one listing** (`Store::listing`,
//!   a `GetItem`), and **the sailing's versions are read only once one is found**. What the
//!   history holds is shared by every search that reads the sailing, by design (D125, 2).
//! - **Its versions come oldest first**, each its record in the `sailing` crate's JSON (D59), when
//!   it was first and last read, and, after the first, what changed from the one before in the
//!   words a summary uses (`summary::differences`, D97). **Its listings come one for each of the
//!   caller's searches with a listing of it, in the order of the search's id** (D112), each with
//!   the URL the caller's watch holds for it (the least in byte order when two of the caller's
//!   watches hold one search under two URLs, as D108 has it), whether it is listed now, and its
//!   spans of UTC days (D76).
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
//!   by date and then ship, each with whether it is listed now, its first and last listed days and
//!   its latest version's number. Each search's latest check is one read (`Store::latest_check`)
//!   and its listings another (`Store::listings`), without its checks. It is `private,
//!   no-store`, since it follows a watch its caller changes (D120, 8).
//! - **A time is RFC 3339 in UTC, whole seconds, with `Z`**, through the `utc` crate; a day is
//!   `YYYY-MM-DD`. Both are machine formats, which the web app formats for a person (D67).

use std::collections::BTreeMap;
use std::time::{Duration, UNIX_EPOCH};

use account::{AccountStore, UserId};
use checker::line_search_id;
use history::{CheckRecord, CheckResult, Listing, SearchId, Store, UtcSeconds, Version};
use sailing::{CruiseLine, Date, SailingKey};
use serde_json::{Value, json};
use watch::{OwnedWatchStore, WatchStore};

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

/// The sailing key the path's segments name, or `None` for the one 404: `line` a snake-case cruise
/// line, `ship` one percent-encoded segment that decodes to a non-empty UTF-8 name, and `date` a
/// real date written `YYYY-MM-DD`, whose key fits in the table's sort key.
pub(crate) fn sailing_key(line: &str, ship: &str, date: &str) -> Option<SailingKey> {
    let cruise_line: CruiseLine = serde_json::from_value(Value::String(line.to_owned())).ok()?;
    let ship = percent_decoded(ship).filter(|ship| !ship.is_empty())?;
    let departure: Date = date.parse().ok()?;
    let key = SailingKey {
        cruise_line,
        ship,
        departure,
    };
    (store::encode_sailing_key(&key).len() <= store::MAX_KEY_BYTES).then_some(key)
}

/// A path segment percent-decoded once, as UTF-8: `None` for a `%` not followed by two hex digits,
/// or bytes that are not UTF-8. A `+` stays a `+`, as it does in a path. It decodes what
/// `summary::WebOrigin::sailing_url` encodes (D124).
fn percent_decoded(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let high = hex_digit(*bytes.get(at + 1)?)?;
            let low = hex_digit(*bytes.get(at + 2)?)?;
            decoded.push((high << 4) | low);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// A hex digit's value, in either case.
const fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// The value of a query that is exactly one parameter `name` with a non-empty value, as
/// `watch=<id>` for `GET /sailings` and `user=<id>` for a sailing's history.
fn only_parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let (named, value) = query.split_once('=')?;
    (named == name && !value.is_empty() && !value.contains(['&', '='])).then_some(value)
}

/// `GET /sailings/{line}/{ship}/{date}`: the sailing's versions and the caller's listings of it,
/// with the seconds its answer MAY be cached for, or the one 404.
pub(crate) fn sailing<A, W, H>(
    accounts: &A,
    watches: &W,
    history: &H,
    caller: &Caller,
    (line, ship, date): (&str, &str, &str),
    query: &str,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: WatchStore,
    H: Store,
{
    let key = sailing_key(line, ship, date).ok_or(Failure::NotFound)?;
    let user = user_of(accounts, caller)?.ok_or(Failure::NotFound)?;
    let named = only_parameter(query, "user")
        .and_then(|text| UserId::parse(text).ok())
        .ok_or(Failure::NotFound)?;
    if named != user {
        return Err(Failure::NotFound);
    }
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
    H: Store,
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
        let sailings: Vec<Value> = listed
            .into_iter()
            .map(|listing| {
                json!({
                    "line": listing.key.cruise_line,
                    "ship": listing.key.ship,
                    "date": listing.key.departure,
                    "listed": listing.listed,
                    "firstListed": listing.first_listed(),
                    "lastListed": listing.last_listed(),
                    "latestVersion": newest.get(&listing.key).map(|version| version.number),
                })
            })
            .collect();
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
fn check_json(check: &CheckRecord) -> Value {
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

    fn key(ship: &str) -> SailingKey {
        SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure: "2028-01-17".parse().expect("A real date"),
        }
    }

    #[test]
    fn the_key_is_built_from_the_three_segments() {
        assert_eq!(
            sailing_key("celebrity", "Celebrity%20Eclipse", "2028-01-17"),
            Some(key("Celebrity Eclipse"))
        );
        // Either case of hex digit, a literal character, a `+` kept, and the key's own escapes'
        // characters, which the store encodes again.
        assert_eq!(
            sailing_key("celebrity", "Celebrity%20eclipse%2b+", "2028-01-17"),
            Some(key("Celebrity eclipse++"))
        );
        assert_eq!(
            sailing_key("celebrity", "A%7cB%23C%25D", "2028-01-17"),
            Some(key("A|B#C%D"))
        );
        assert_eq!(
            sailing_key("celebrity", "Caf%C3%A9", "2028-01-17"),
            Some(key("Café"))
        );
        // Decoded once only.
        assert_eq!(
            sailing_key("celebrity", "A%2520B", "2028-01-17"),
            Some(key("A%20B"))
        );
        let norwegian = sailing_key("norwegian", "Norwegian%20Joy", "2028-02-29")
            .expect("A Norwegian sailing on a leap day");
        assert_eq!(norwegian.cruise_line, CruiseLine::Norwegian);
    }

    #[test]
    fn a_malformed_path_names_no_sailing() {
        for (line, ship, date) in [
            ("Celebrity", "Eclipse", "2028-01-17"),
            ("carnival", "Eclipse", "2028-01-17"),
            ("", "Eclipse", "2028-01-17"),
            ("celebrity", "", "2028-01-17"),
            ("celebrity", "%", "2028-01-17"),
            ("celebrity", "A%2", "2028-01-17"),
            ("celebrity", "A%zz", "2028-01-17"),
            ("celebrity", "A%FF", "2028-01-17"),
            ("celebrity", "Eclipse", "2028-1-17"),
            ("celebrity", "Eclipse", "2028-02-30"),
            ("celebrity", "Eclipse", "20280117"),
            ("celebrity", "Eclipse", ""),
        ] {
            assert_eq!(sailing_key(line, ship, date), None, "{line} {ship} {date}");
        }
    }

    #[test]
    fn a_key_the_table_cannot_hold_names_no_sailing() {
        // `celebrity|` and `|2028-01-17` are 21 bytes around the ship's name.
        let fits = "a".repeat(store::MAX_KEY_BYTES - 21);
        assert!(sailing_key("celebrity", &fits, "2028-01-17").is_some());
        let over = format!("{fits}a");
        assert_eq!(sailing_key("celebrity", &over, "2028-01-17"), None);
        // A `|` is three bytes in the key, not one.
        let escaped = format!("{}%7C", "a".repeat(store::MAX_KEY_BYTES - 23));
        assert_eq!(sailing_key("celebrity", &escaped, "2028-01-17"), None);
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
