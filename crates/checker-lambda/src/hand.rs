//! The checker run by hand, through `check-run.yml` (E0.7-T04-S01, D108, D110): the day's
//! searches listed, and one search checked, each by a direct invocation, never an SQS event.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A run by hand's payload MUST be exactly `{"list": "searches"}` or
//!   `{"searchId": "<64 lowercase hex>"}`** ([`hand_request`]); anything else is refused before any
//!   read, with a sentence that repeats nothing the payload holds. An SQS event is told apart by
//!   its `Records` key ([`is_queue_event`](crate::is_queue_event)), and is never this path.
//! - **`{"list": "searches"}` MUST only read the watches** ([`list_searches`]): it answers the
//!   day's searches, each its id and cruise line, in the order of its id, and no URL, so that
//!   `check-run.yml` learns which searches to run with no cruise line's request, no table read but
//!   the watches' one `Query`, and no right beyond invoking the checker.
//! - **`{"searchId": "<id>"}` MUST check that one search of the watches** ([`check_by_hand`]),
//!   by the URL the watches hold for it (`checker::days_searches`), for the UTC day the clock reads
//!   as the invocation starts:
//!   - **It MUST NOT claim the search's attempt** (D108): a run by hand is not a delivery of the
//!     day's message, and its claim would make the day's own message read nothing. Its stored check
//!     counts toward the day being done (`checker::all_checked`) as any check does, and a search
//!     checked that day already is refused by the check routine with no request made.
//!   - **It MUST NOT start the notifier.** A run by hand is a person's look at one search; the
//!     notifier sends the day's emails, which only its schedule's run, the check that finds the
//!     day done, and `summary-run.yml` MAY start (v0.7's rules). A day a run by hand completes is
//!     decided by the notifier's backstop schedule.
//!   - **A search no watch holds is refused**, and nothing is read, claimed or written
//!     ([`NotChecked`]); so is a read of the watches that fails.
//!
//! The answer to `{"searchId": "<id>"}` is the shape `scripts/history_summary.py check` renders:
//!
//! ```json
//! { "day": "2026-12-05", "searchId": "3068bd77...", "searches": [ { "searchUrl": "...",
//!   "searchId": "3068bd77...", "outcome": "checked", "check": { ... }, "changes": [] } ] }
//! ```
//!
//! and to `{"list": "searches"}`:
//!
//! ```json
//! { "searches": [ { "searchId": "3068bd77...", "cruiseLine": "celebrity" } ] }
//! ```

use std::fmt;

use checker::{Clock, DaySearch, days_searches};
use history::SearchId;
use sailing::{CruiseLine, Date, Fetch, FetchError};
use serde::Serialize;
use serde_json::Value;
use watch::WatchStore;

use crate::{
    ErrorKind, Refused, Search, SearchOutcome, SearchResult, SearchStore, check_one_reporting,
    utc_day,
};

/// The listing payload's one key, and its one value.
const LIST_KEY: &str = "list";
const LIST_VALUE: &str = "searches";

/// The check payload's one key.
const SEARCH_ID_KEY: &str = "searchId";

/// What a run by hand asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandRequest {
    /// `{"list": "searches"}`: the day's searches' ids and lines.
    List,
    /// `{"searchId": "<id>"}`: one search, checked with no claim and no notifier.
    Check(SearchId),
}

/// The request a run by hand's `payload` makes.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any payload but `{"list": "searches"}` or
/// `{"searchId": "<64 lowercase hexadecimal digits>"}`. **No sentence repeats what it holds.**
pub fn hand_request(payload: &Value) -> Result<HandRequest, Refused> {
    let refuse = |why: &str| Err(Refused::Payload(why.to_owned()));
    let Value::Object(fields) = payload else {
        return refuse("It is not a JSON object.");
    };
    if fields.len() != 1 {
        return refuse(
            "It MUST hold exactly one key: `searchId`, or `list` for the day's searches.",
        );
    }
    if let Some(list) = fields.get(LIST_KEY) {
        return if list.as_str() == Some(LIST_VALUE) {
            Ok(HandRequest::List)
        } else {
            refuse("Its `list` is not `searches`.")
        };
    }
    let Some(id) = fields.get(SEARCH_ID_KEY) else {
        return refuse("It holds neither `searchId` nor `list`.");
    };
    id.as_str()
        .filter(|id| {
            id.len() == 64
                && id
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        })
        .and_then(|id| SearchId::new(id).ok())
        .map_or_else(
            || refuse("Its `searchId` is not 64 lowercase hexadecimal digits."),
            |id| Ok(HandRequest::Check(id)),
        )
}

/// A run by hand that checked nothing: the watches could not be read, or none holds the search.
/// Its text is a sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotChecked(pub String);

impl fmt::Display for NotChecked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotChecked {}

/// One of the day's searches, as a listing gives it: no URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedSearch {
    /// The search's id.
    pub search_id: SearchId,
    /// Its cruise line.
    pub cruise_line: CruiseLine,
}

/// The answer to `{"list": "searches"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SearchList {
    /// The day's searches, in the order of their ids.
    pub searches: Vec<ListedSearch>,
}

/// The day's searches the watches hold, each by its id and line, in the order of its id, on the
/// calling thread. Nothing is written.
///
/// # Errors
///
/// [`NotChecked`] when the watches cannot be read.
pub fn list_searches<W: WatchStore>(watches: &W) -> Result<SearchList, NotChecked> {
    let days = days_searches(watches)
        .map_err(|error| NotChecked(format!("The watches could not be read: {error}")))?;
    Ok(SearchList {
        searches: days
            .searches
            .into_iter()
            .map(|search| ListedSearch {
                search_id: search.id,
                cruise_line: search.cruise_line,
            })
            .collect(),
    })
}

/// The answer to `{"searchId": "<id>"}`: the UTC day, the search's id, and its one outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandResponse {
    /// The UTC day the search was checked for.
    pub day: Date,
    /// The search the payload named.
    pub search_id: SearchId,
    /// Its outcome, the list's one entry, the shape `scripts/history_summary.py check` renders.
    pub searches: Vec<SearchOutcome>,
}

/// Checks the search `search_id` of the watches for the UTC day `day`, on the calling thread,
/// with **no claim and no notifier**: the module's rules.
///
/// # Errors
///
/// [`NotChecked`] when the watches cannot be read or none holds the search; then nothing is read,
/// claimed or written.
pub fn check_by_hand<W, S, F, M>(
    watches: &W,
    store: &mut S,
    search_id: &SearchId,
    day: Date,
    make_fetch: M,
    clock: &dyn Clock,
) -> Result<HandResponse, NotChecked>
where
    W: WatchStore,
    S: SearchStore,
    F: Fetch,
    M: FnOnce(CruiseLine) -> Result<F, FetchError>,
{
    let days = days_searches(watches)
        .map_err(|error| NotChecked(format!("The watches could not be read: {error}")))?;
    let Some(DaySearch {
        id,
        cruise_line,
        url,
    }) = days.search(search_id).cloned()
    else {
        return Err(NotChecked(format!(
            "No watch holds search {search_id}, so it was not checked."
        )));
    };
    let search = Search {
        url,
        id,
        cruise_line,
    };
    let (result, cache) = check_one_reporting(store, &search, make_fetch(cruise_line), day, clock);
    Ok(HandResponse {
        day,
        search_id: search.id.clone(),
        searches: vec![SearchOutcome {
            search_url: search.url,
            search_id: search.id,
            result,
            cache,
        }],
    })
}

/// [`list_searches`] on the blocking pool (D50).
///
/// # Errors
///
/// [`NotChecked`] when the watches cannot be read, or the read stopped before it returned.
pub async fn list_searches_at<W>(watches: W) -> Result<SearchList, NotChecked>
where
    W: WatchStore + Send + 'static,
{
    tokio::task::spawn_blocking(move || list_searches(&watches))
        .await
        .unwrap_or_else(|error| {
            Err(NotChecked(format!(
                "The read stopped before it returned: {error}"
            )))
        })
}

/// [`check_by_hand`] for the UTC day the clock reads now, on the blocking pool (D50). A check
/// that panics becomes an [`ErrorKind::Stopped`] error in the answer.
///
/// # Errors
///
/// [`Refused::Clock`] when the clock reads before 1970-01-01, and [`Refused::Payload`] with the
/// [`NotChecked`] sentence when the watches cannot be read or none holds the search; then nothing
/// is read but the watches.
pub async fn check_by_hand_at<W, S, F, M, C>(
    watches: W,
    store: S,
    search_id: SearchId,
    make_fetch: M,
    clock: C,
) -> Result<HandResponse, Refused>
where
    W: WatchStore + Send + 'static,
    S: SearchStore + Send + 'static,
    F: Fetch,
    M: FnOnce(CruiseLine) -> Result<F, FetchError> + Send + 'static,
    C: Clock + Send + 'static,
{
    let day = utc_day(clock.now()).ok_or(Refused::Clock)?;
    let task = {
        let search_id = search_id.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = store;
            check_by_hand(&watches, &mut store, &search_id, day, make_fetch, &clock)
        })
    };
    match task.await {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(not_checked)) => Err(Refused::Payload(not_checked.0)),
        Err(error) => Ok(HandResponse {
            day,
            search_id: search_id.clone(),
            searches: vec![SearchOutcome {
                search_url: String::new(),
                search_id,
                result: SearchResult::Error {
                    kind: ErrorKind::Stopped,
                    error: format!("The check stopped before it returned: {error}"),
                },
                cache: None,
            }],
        }),
    }
}

#[cfg(test)]
mod tests;
