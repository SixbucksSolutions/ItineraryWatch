//! The watches' routes (E0.7-T03-S01; D2, D99, D104, D108, D112): `GET` and `POST /watches`, and
//! `GET`, `PATCH` and `DELETE /watches/{id}`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The caller's user MUST be found only through `user_for_identity`** (D108, D111), or be the
//!   acted user that the check of `X-Act-As` read (E0.12-T02-S05, D252), and a watch's `owner` is
//!   that user's UUID: a watch made while acting is the acted user's. A caller with no user yet
//!   owns no watch: `GET /watches` answers an empty list, `POST /watches` a 409, and
//!   `/watches/{id}` a 404.
//! - **A watch's id is a `UUIDv4` the API makes** ([`WatchId::random`]). **No route MAY make a
//!   watch at an id its caller chose, or tell a free id from another's**: a malformed id, a v0.6
//!   watch's slug, a free id and another user's watch each answer the one 404, since
//!   `replace_owned_watch` and `delete_owned_watch` answer `NotTheCallers` alike for each.
//! - **A v0.6 watch is never shown or changed through the API**: it is not listed, its slug is not
//!   a `UUIDv4`, and it has no `owner` for a write's condition to match.
//! - **`GET /watches` filters the one `WATCHES` query by owner** (D108). An item that cannot be
//!   read is left out, not an error of the whole list: whose it is cannot be known.
//! - **`GET /watches` answers `lastCheckDay` and `checksStopped` beside `watches`** (E0.12-T02-S03,
//!   D247, `crate::checks`), to a caller with no user yet too. It makes no read of its own for
//!   them but the settings and each unpaused search's latest check, since the one `WATCHES` query
//!   holds every search; **they tell the caller nothing of another user's watches**.
//! - **A body is `{"title": "<text>", "searches": [{"cruiseLine": "<line>", "url": "<URL>"}]}`**,
//!   the watch crate's JSON for a search, and no other key. `POST` needs both; `PATCH` needs at
//!   least one, keeps what it leaves out, and its `searches` replace the watch's list whole.
//! - **A title MUST be 1 to 100 characters, not only spaces, with no control character** (D99).
//! - **A watch MUST hold at least one search, and at most one for each cruise line** (D2). Each URL
//!   MUST be on its line's own site, with no control character and no whitespace, and one its
//!   line's adapter reads (`checker::line_search_id`, through `canonical_search`, which makes no
//!   request). **No count of watches or searches is limited beyond that.**
//! - **A search no watch held before the write MUST be queued for its check at once** (D104),
//!   with exactly the dispatcher's message (`dispatcher_lambda::Message::of`, D112), for the UTC
//!   day of the time the request is handled at. The searches held are read from every watch
//!   (`checker::days_searches`) before the write. **The write is the commit point**: a send the
//!   queue refuses leaves the watch written and the answer a success, and is reported for the log
//!   by the search's id and error code only; the next day's dispatcher queues it.
//! - **A paused line's new search MUST NOT be queued either** (D147, 5, D152, E0.9-T02-S03). A
//!   write that has a new search to queue reads the settings with one call, and **only then**: a
//!   write with nothing to queue never reads them. **When they cannot be read, the write queues
//!   nothing**, the log says so by a code and a search's id (`settings_unreadable`, never the
//!   error's text), and the answer is exactly what it would have been; the write stays the commit
//!   point, and the next day's dispatcher decides.
//! - **No search MAY be queued in the last 20 minutes of a UTC day**, from 23:40:00 UTC
//!   ([`HOLD_BACK_FROM`]), by the time the request is handled at, so that no check the API queues
//!   runs past midnight UTC (D101); the next day's dispatcher queues it. A held-back search is
//!   counted for the log, and is no failure.
//! - **A search URL MUST be at most [`MAX_URL_BYTES`] bytes**, checked before its adapter reads it.
//! - **No answer to a refused body holds anything the body held**, such as a URL or a title.

use std::collections::BTreeSet;

use account::{AccountStore, UserId};
use checker::{DaySearch, days_searches, days_searches_of, line_name, line_search_id};
use dispatcher_lambda::{Failed, Queue, queue_searches};
use history::{SearchId, Store, UtcSeconds};
use sailing::CruiseLine;
use serde_json::{Map, Value};
use store::SettingsStore;
use watch::{OwnedWatch, OwnedWatchStore, Search, WatchId, WatchStore, WatchWrite, parse_uuid_v4};

use crate::api::{Answer, Failure, Queued, Who};
use crate::checks::instance_checks;

/// The code a search is reported with in the log when the settings could not be read, so that
/// nothing was queued (D152). It holds nothing of the item or of the error.
pub(crate) const SETTINGS_UNREADABLE: &str = "settings_unreadable";

/// The most characters a watch's title MAY hold (D99).
pub(crate) const MAX_TITLE_CHARS: usize = 100;

/// One of a body's searches, checked: the watch's search, and its id through its line's adapter.
struct Checked {
    search: Search,
    id: SearchId,
}

/// A watch's body, checked: each field it holds.
struct Body {
    title: Option<String>,
    searches: Option<Vec<Checked>>,
}

/// `GET /watches`: the caller's watches, in the order of their ids, none for a caller with no
/// user yet; and the instance's `lastCheckDay` and `checksStopped` (E0.12-T02-S03, D247), which
/// every caller gets, one with no user included.
///
/// Its reads are the caller's user, the one `Query` of `WATCHES` (which gives the caller's
/// watches and every search the watches hold), the settings and each unpaused search's latest
/// check, made at once (`crate::checks`).
pub(crate) fn list<A, W, H, S>(
    accounts: &A,
    watches: &W,
    history: &H,
    settings: &S,
    who: &Who<'_>,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: WatchStore,
    H: Store + Sync,
    S: SettingsStore,
{
    let user = user_of(accounts, who)?;
    let all = watches.watches().map_err(|_| Failure::Store)?;
    let checks = instance_checks(settings, history, &days_searches_of(&all), now)?.facts;
    let Some(user) = user else {
        return Ok(Answer::Watches {
            watches: Vec::new(),
            checks,
        });
    };
    let owner = user.to_uuid();
    let mine = all
        .into_iter()
        // An unreadable item is left out: whose it is cannot be known.
        .filter_map(Result::ok)
        .filter(|watch| watch.owner() == Some(owner))
        .collect();
    Ok(Answer::Watches {
        watches: mine,
        checks,
    })
}

/// `GET /watches/{id}`: one of the caller's watches, and 404 for any other id.
pub(crate) fn read<A: AccountStore, W: OwnedWatchStore>(
    accounts: &A,
    watches: &W,
    who: &Who<'_>,
    id: &str,
) -> Result<Answer, Failure> {
    let (user, id) = target(accounts, who, id)?;
    let watch = watches
        .owned_watch(user.to_uuid(), &id)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?;
    Ok(Answer::Watch {
        made: false,
        watch: watch.into_watch(),
        queued: Queued::default(),
    })
}

/// `POST /watches`: makes a watch for the caller, at an id the API makes, and queues each of its
/// searches that no watch held before.
pub(crate) fn make<A, W, Q, S>(
    accounts: &A,
    watches: &mut W,
    queue: &mut Q,
    settings: &S,
    who: &Who<'_>,
    body: Option<&[u8]>,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: OwnedWatchStore,
    Q: Queue,
    S: SettingsStore,
{
    let user = user_of(accounts, who)?.ok_or(Failure::NoUser)?;
    let Body {
        title: Some(title),
        searches: Some(searches),
    } = body_of(body)?
    else {
        return Err(invalid_body());
    };
    let held = held_searches(watches)?;
    let watch = owned(WatchId::random(), user, title, list_of(&searches))?;
    match watches
        .put_owned_watch(&watch)
        .map_err(|_| Failure::Store)?
    {
        WatchWrite::Done => {}
        // A random UUIDv4 already in use: no caller can cause it, and none is told of it.
        WatchWrite::NotTheCallers => return Err(Failure::Store),
    }
    let queued = queue_new(queue, settings, &searches, &held, now);
    Ok(Answer::Watch {
        made: true,
        watch: watch.into_watch(),
        queued,
    })
}

/// `PATCH /watches/{id}`: changes the title or the searches of one of the caller's watches, or
/// both, and 404 for any other id. A search no watch held before is queued.
#[expect(
    clippy::too_many_arguments,
    reason = "Each store and the queue is one argument, as the handler's are"
)]
pub(crate) fn change<A, W, Q, S>(
    accounts: &A,
    watches: &mut W,
    queue: &mut Q,
    settings: &S,
    who: &Who<'_>,
    id: &str,
    body: Option<&[u8]>,
    now: u64,
) -> Result<Answer, Failure>
where
    A: AccountStore,
    W: OwnedWatchStore,
    Q: Queue,
    S: SettingsStore,
{
    let (user, id) = target(accounts, who, id)?;
    let current = watches
        .owned_watch(user.to_uuid(), &id)
        .map_err(|_| Failure::Store)?
        .ok_or(Failure::NotFound)?
        .into_watch();
    let Body { title, searches } = body_of(body)?;
    if title.is_none() && searches.is_none() {
        return Err(invalid_body());
    }
    let title = title.unwrap_or_else(|| current.title().to_owned());
    let (held, list) = match &searches {
        Some(searches) => (held_searches(watches)?, list_of(searches)),
        None => (BTreeSet::new(), current.searches().to_vec()),
    };
    let watch = owned(id, user, title, list)?;
    match watches
        .replace_owned_watch(&watch)
        .map_err(|_| Failure::Store)?
    {
        WatchWrite::Done => {}
        // Removed since it was read.
        WatchWrite::NotTheCallers => return Err(Failure::NotFound),
    }
    let queued = searches.map_or_else(Queued::default, |searches| {
        queue_new(queue, settings, &searches, &held, now)
    });
    Ok(Answer::Watch {
        made: false,
        watch: watch.into_watch(),
        queued,
    })
}

/// `DELETE /watches/{id}`: removes one of the caller's watches, and 404 for any other id.
pub(crate) fn remove<A: AccountStore, W: OwnedWatchStore>(
    accounts: &A,
    watches: &mut W,
    who: &Who<'_>,
    id: &str,
) -> Result<Answer, Failure> {
    let (user, id) = target(accounts, who, id)?;
    match watches
        .delete_owned_watch(user.to_uuid(), &id)
        .map_err(|_| Failure::Store)?
    {
        WatchWrite::Done => Ok(Answer::Removed),
        WatchWrite::NotTheCallers => Err(Failure::NotFound),
    }
}

/// The id of the user the route answers for, if there is one: the one the caller's identity
/// points at (D108), or the acted user while an admin acts as them (E0.12-T02-S05, D252).
pub(crate) fn user_of<A: AccountStore>(
    accounts: &A,
    who: &Who<'_>,
) -> Result<Option<UserId>, Failure> {
    Ok(who.user(accounts)?.map(|user| *user.id()))
}

/// The user the route answers for and the watch id `text`: 404 when `text` is not a `UUIDv4` in
/// lowercase with hyphens, the one form the API makes, or there is no such user.
pub(crate) fn target<A: AccountStore>(
    accounts: &A,
    who: &Who<'_>,
    text: &str,
) -> Result<(UserId, WatchId), Failure> {
    parse_uuid_v4(text).ok_or(Failure::NotFound)?;
    let id = WatchId::new(text).map_err(|_| Failure::NotFound)?;
    let user = user_of(accounts, who)?.ok_or(Failure::NotFound)?;
    Ok((user, id))
}

/// The owned watch, checked as the watch crate checks it. The body's checks come first, so a
/// refusal here is a fault, not the caller's.
fn owned(
    id: WatchId,
    user: UserId,
    title: String,
    searches: Vec<Search>,
) -> Result<OwnedWatch, Failure> {
    OwnedWatch::new(id, user.to_uuid(), title, searches).map_err(|_| Failure::Store)
}

/// The searches every watch holds, by id, read before a write.
fn held_searches<W: WatchStore>(watches: &W) -> Result<BTreeSet<SearchId>, Failure> {
    Ok(days_searches(watches)
        .map_err(|_| Failure::Store)?
        .searches
        .into_iter()
        .map(|search| search.id)
        .collect())
}

/// The watch's searches, in the body's order.
fn list_of(searches: &[Checked]) -> Vec<Search> {
    searches
        .iter()
        .map(|checked| checked.search.clone())
        .collect()
}

/// The second of a UTC day from which no search is queued: 23:40:00 UTC, 20 minutes before
/// midnight, which is more than the checker's 900 seconds (D101).
pub const HOLD_BACK_FROM: u64 = 23 * 3600 + 40 * 60;

/// The most bytes a search URL MAY hold.
pub const MAX_URL_BYTES: usize = 2048;

/// The seconds in a UTC day, which counts no leap second.
const DAY_SECONDS: u64 = 86_400;

/// Whether `now`, in Unix seconds, is in the last 20 minutes of its UTC day, when nothing is queued.
const fn held_back(now: u64) -> bool {
    now % DAY_SECONDS >= HOLD_BACK_FROM
}

/// Queues each of `searches` whose id is not in `held`, for the UTC day of `now`, in Unix seconds;
/// from [`HOLD_BACK_FROM`] on, queues none and counts them as held back. **A search of a paused
/// line is not queued** (E0.9-T02-S03, D147, 5, D152), and is counted as paused.
///
/// **The settings are read with one call, and only when a search is new** (D152): a write with
/// nothing to queue never reads them. **When they cannot be read, nothing is queued**, and each
/// new search is reported as failed with the code [`SETTINGS_UNREADABLE`], never the error's text:
/// the write stands, and the next day's dispatcher decides.
fn queue_new<Q: Queue, S: SettingsStore>(
    queue: &mut Q,
    settings: &S,
    searches: &[Checked],
    held: &BTreeSet<SearchId>,
    now: u64,
) -> Queued {
    let fresh: Vec<DaySearch> = searches
        .iter()
        .filter(|checked| !held.contains(&checked.id))
        .map(|checked| DaySearch {
            id: checked.id.clone(),
            cruise_line: checked.search.cruise_line(),
            url: checked.search.url().to_owned(),
        })
        .collect();
    if fresh.is_empty() {
        return Queued::default();
    }
    let Ok(settings) = settings.settings() else {
        return Queued {
            failed: fresh
                .into_iter()
                .map(|search| Failed {
                    search_id: search.id,
                    code: SETTINGS_UNREADABLE.to_owned(),
                })
                .collect(),
            ..Queued::default()
        };
    };
    let total = fresh.len();
    let fresh: Vec<DaySearch> = fresh
        .into_iter()
        .filter(|search| !settings.is_paused(search.cruise_line))
        .collect();
    let paused = total - fresh.len();
    if fresh.is_empty() {
        return Queued {
            paused,
            ..Queued::default()
        };
    }
    if held_back(now) {
        return Queued {
            held_back: fresh.len(),
            paused,
            ..Queued::default()
        };
    }
    let day = i64::try_from(now)
        .ok()
        .and_then(|seconds| checker_lambda::utc_day(UtcSeconds(seconds)));
    let Some(day) = day else {
        // No day to deduplicate by: nothing is sent, and each is reported.
        return Queued {
            sent: 0,
            failed: fresh
                .into_iter()
                .map(|search| Failed {
                    search_id: search.id,
                    code: "clock".to_owned(),
                })
                .collect(),
            held_back: 0,
            paused,
        };
    };
    let (sent, failed) = queue_searches(queue, day, &fresh);
    Queued {
        sent,
        failed,
        held_back: 0,
        paused,
    }
}

/// A watch's body: a JSON object of `title`, `searches`, or both, and no other key, each checked.
fn body_of(body: Option<&[u8]>) -> Result<Body, Failure> {
    let body: Map<String, Value> =
        serde_json::from_slice(body.ok_or_else(invalid_body)?).map_err(|_| invalid_body())?;
    if body.keys().any(|key| key != "title" && key != "searches") {
        return Err(invalid_body());
    }
    let title = match body.get("title") {
        None => None,
        Some(Value::String(title)) => {
            check_title(title)?;
            Some(title.clone())
        }
        Some(_) => return Err(invalid_body()),
    };
    let searches = match body.get("searches") {
        None => None,
        Some(Value::Array(list)) => Some(searches_of(list)?),
        Some(_) => return Err(invalid_body()),
    };
    Ok(Body { title, searches })
}

/// Refuses a title that is not 1 to 100 characters, is only spaces, or holds a control character.
fn check_title(title: &str) -> Result<(), Failure> {
    let length = title.chars().count();
    if (1..=MAX_TITLE_CHARS).contains(&length)
        && !title.trim().is_empty()
        && !title.chars().any(char::is_control)
    {
        Ok(())
    } else {
        Err(invalid(
            "invalid_title",
            "A title MUST be 1 to 100 characters, not only spaces, with no control character.",
        ))
    }
}

/// A body's searches, each `{"cruiseLine", "url"}` and nothing else: at least one, at most one for
/// each line, and each URL one its line's adapter reads.
fn searches_of(list: &[Value]) -> Result<Vec<Checked>, Failure> {
    if list.is_empty() {
        return Err(invalid(
            "no_searches",
            "A watch MUST hold at least one search.",
        ));
    }
    let mut checked: Vec<Checked> = Vec::with_capacity(list.len());
    for item in list {
        let Value::Object(fields) = item else {
            return Err(invalid_body());
        };
        let (2, Some(Value::String(line)), Some(Value::String(url))) =
            (fields.len(), fields.get("cruiseLine"), fields.get("url"))
        else {
            return Err(invalid_body());
        };
        let line: CruiseLine =
            serde_json::from_value(Value::String(line.clone())).map_err(|_| {
                invalid(
                    "unsupported_cruise_line",
                    "A search's cruiseLine is not a cruise line ItineraryWatch supports.",
                )
            })?;
        if checked.iter().any(|kept| kept.search.cruise_line() == line) {
            return Err(invalid(
                "two_searches_for_one_line",
                "A watch MUST hold at most one search for each cruise line.",
            ));
        }
        checked.push(check_search(line, url)?);
    }
    Ok(checked)
}

/// The search at `url` on `line`, with its id: on the line's own site, with no control character
/// and no whitespace, at most [`MAX_URL_BYTES`] bytes, and one its adapter reads. **Whitespace MUST be refused**, since the `url`
/// crate strips it at either end, and a URL that kept it would sort first among a search's URLs
/// (D108) and be the one every watch of that search is read and shown by. **The refusal names the line only, never the URL or the adapter's
/// sentence**, which can quote it.
fn check_search(line: CruiseLine, url: &str) -> Result<Checked, Failure> {
    let refused = || {
        invalid(
            "invalid_search",
            format!(
                "The {} search's URL is not a search ItineraryWatch can read.",
                line_name(line)
            ),
        )
    };
    if url.len() > MAX_URL_BYTES {
        return Err(refused());
    }
    if url
        .chars()
        .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(refused());
    }
    let search = Search::new(line, url).map_err(|_| refused())?;
    let id = line_search_id(line, url).map_err(|_| refused())?;
    Ok(Checked { search, id })
}

/// The 400 for a watch's body of the wrong shape.
fn invalid_body() -> Failure {
    invalid(
        "invalid_body",
        "The body MUST be a JSON object of \"title\", a text, and \"searches\", a list of \
         {\"cruiseLine\", \"url\"} objects, and no other key: POST needs both, and PATCH at \
         least one.",
    )
}

/// A 400 for a watch's body with `code` and `message`.
fn invalid(code: &'static str, message: impl Into<String>) -> Failure {
    Failure::InvalidWatch {
        code,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use dispatcher_lambda::{Delivery, Message};

    use super::*;

    /// A queue that takes every message and keeps it.
    #[derive(Default)]
    struct Kept(Vec<Message>);

    impl Queue for Kept {
        fn send_batch(&mut self, batch: &[Message]) -> Result<Vec<Delivery>, String> {
            self.0.extend_from_slice(batch);
            Ok(batch
                .iter()
                .map(|message| Delivery {
                    id: message.id.clone(),
                    result: Ok(()),
                })
                .collect())
        }
    }

    /// 2027-01-15 00:00:00 UTC, in Unix seconds.
    const MIDNIGHT: u64 = 1_799_971_200;

    /// What `queue_new` does with one new Celebrity search at `now`, and what it sent.
    fn queued_at(now: u64) -> (Queued, Vec<Message>) {
        let Ok(search) = check_search(CruiseLine::Celebrity, CELEBRITY) else {
            panic!("The adapter reads the search");
        };
        let searches = [search];
        let mut queue = Kept::default();
        let queued = queue_new(
            &mut queue,
            &store::MemorySettingsStore::new(),
            &searches,
            &BTreeSet::new(),
            now,
        );
        (queued, queue.0)
    }

    #[test]
    fn a_new_search_is_queued_until_23_39_59_utc_and_held_back_from_23_40_00() {
        assert_eq!(
            checker_lambda::utc_day(UtcSeconds(i64::try_from(MIDNIGHT).expect("Fits")))
                .map(|day| day.to_string()),
            Some("2027-01-15".to_owned())
        );
        for (time, now) in [
            ("00:00:00", MIDNIGHT),
            ("23:39:59", MIDNIGHT + HOLD_BACK_FROM - 1),
        ] {
            let (queued, sent) = queued_at(now);
            assert_eq!((queued.sent, queued.held_back), (1, 0), "{time}");
            assert!(queued.failed.is_empty(), "{time}");
            assert_eq!(sent.len(), 1, "{time}");
            assert!(sent[0].deduplication.starts_with("2027-01-15-"), "{time}");
        }
        for (time, now) in [
            ("23:40:00", MIDNIGHT + HOLD_BACK_FROM),
            ("23:59:59", MIDNIGHT + DAY_SECONDS - 1),
        ] {
            let (queued, sent) = queued_at(now);
            assert_eq!((queued.sent, queued.held_back), (0, 1), "{time}");
            assert!(queued.failed.is_empty(), "{time}");
            assert!(sent.is_empty(), "{time}");
        }
        // The next day queues again, from its midnight.
        let (queued, sent) = queued_at(MIDNIGHT + DAY_SECONDS);
        assert_eq!((queued.sent, queued.held_back), (1, 0));
        assert!(sent[0].deduplication.starts_with("2027-01-16-"));
    }

    #[test]
    fn a_search_url_is_at_most_2048_bytes_checked_before_its_adapter() {
        assert_eq!(MAX_URL_BYTES, 2048);
        assert_eq!(HOLD_BACK_FROM, 85_200);
        // Over the limit by one byte, with what the adapter would read: refused for its length.
        let padding = "x".repeat(MAX_URL_BYTES + 1 - CELEBRITY.len() - "&utm_x=".len());
        let long = format!("{CELEBRITY}&utm_x={padding}");
        assert_eq!(long.len(), MAX_URL_BYTES + 1);
        assert!(matches!(
            check_search(CruiseLine::Celebrity, &long),
            Err(Failure::InvalidWatch {
                code: "invalid_search",
                ..
            })
        ));
        // At the limit, the length is no refusal: only the adapter's own rules apply.
        let at = &long[..MAX_URL_BYTES];
        assert_eq!(
            check_search(CruiseLine::Celebrity, at).is_ok(),
            line_search_id(CruiseLine::Celebrity, at).is_ok()
        );
    }

    const CELEBRITY: &str =
        "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";
    const NORWEGIAN: &str =
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

    fn code_of(result: &Result<Body, Failure>) -> &'static str {
        match result {
            Ok(_) => "ok",
            Err(Failure::InvalidWatch { code, .. }) => code,
            Err(_) => "other",
        }
    }

    fn body(json: &Value) -> Result<Body, Failure> {
        body_of(Some(json.to_string().as_bytes()))
    }

    #[test]
    fn a_body_holds_a_title_searches_or_both_and_nothing_else() {
        let search = serde_json::json!({"cruiseLine": "celebrity", "url": CELEBRITY});
        assert_eq!(
            code_of(&body(
                &serde_json::json!({"title": "A", "searches": [search]})
            )),
            "ok"
        );
        assert_eq!(code_of(&body(&serde_json::json!({"title": "A"}))), "ok");
        assert_eq!(
            code_of(&body(&serde_json::json!({"searches": [search]}))),
            "ok"
        );
        // An empty object is a shape PATCH refuses later, not here.
        assert_eq!(code_of(&body(&serde_json::json!({}))), "ok");
        for bad in [
            serde_json::json!({"title": "A", "id": "x"}),
            serde_json::json!({"title": null}),
            serde_json::json!({"title": 1}),
            serde_json::json!({"searches": {"celebrity": CELEBRITY}}),
            serde_json::json!({"searches": [CELEBRITY]}),
            serde_json::json!({"searches": [{"cruiseLine": "celebrity"}]}),
            serde_json::json!({"searches": [{"cruiseLine": "celebrity", "url": CELEBRITY, "x": 1}]}),
            serde_json::json!({"searches": [{"cruiseLine": 1, "url": CELEBRITY}]}),
            serde_json::json!([]),
            serde_json::json!(null),
        ] {
            assert_eq!(code_of(&body(&bad)), "invalid_body", "{bad}");
        }
        assert_eq!(code_of(&body_of(None)), "invalid_body");
        assert_eq!(code_of(&body_of(Some(b"{"))), "invalid_body");
    }

    #[test]
    fn each_search_rule_has_its_code() {
        let search = |line: &str, url: &str| serde_json::json!({"cruiseLine": line, "url": url});
        let searches = |list: Vec<Value>| body(&serde_json::json!({ "searches": list }));
        assert_eq!(code_of(&searches(vec![])), "no_searches");
        assert_eq!(
            code_of(&searches(vec![search("carnival", CELEBRITY)])),
            "unsupported_cruise_line"
        );
        assert_eq!(
            code_of(&searches(vec![
                search("celebrity", CELEBRITY),
                search("celebrity", CELEBRITY)
            ])),
            "two_searches_for_one_line"
        );
        assert_eq!(
            code_of(&searches(vec![search("norwegian", CELEBRITY)])),
            "invalid_search"
        );
        assert_eq!(
            code_of(&searches(vec![search(
                "celebrity",
                &format!("{CELEBRITY}\u{7}")
            )])),
            "invalid_search"
        );
        assert_eq!(
            code_of(&searches(vec![
                search("celebrity", CELEBRITY),
                search("norwegian", NORWEGIAN)
            ])),
            "ok"
        );
    }

    #[test]
    fn a_title_is_one_to_a_hundred_characters_with_no_control_character() {
        let title = |text: &str| code_of(&body(&serde_json::json!({ "title": text })));
        assert_eq!(title("A"), "ok");
        assert_eq!(title(&"é".repeat(100)), "ok");
        assert_eq!(title(""), "invalid_title");
        assert_eq!(title("   "), "invalid_title");
        assert_eq!(title(&"a".repeat(101)), "invalid_title");
        for control in ['\n', '\t', '\u{0}', '\u{7f}', '\u{85}'] {
            assert_eq!(title(&format!("Jan{control}2028")), "invalid_title");
        }
    }
}
