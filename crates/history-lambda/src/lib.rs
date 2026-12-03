//! The history Lambda function's logic (E0.4-T03-S02, E0.7-T02-S02): a page of the day's searches'
//! history, read from the data table, and nothing written.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The searches MUST be read from the watches** (E0.7-T02-S02, D104): every distinct search
//!   they hold, by id, in the order of its id (`checker::days_searches`). **The table MUST come
//!   from `ITINERARYWATCH_TABLE` alone**, read by `checker_lambda::table_config`;
//!   `ITINERARYWATCH_SEARCHES` is no longer required, and is ignored if set. A missing or
//!   malformed configuration refuses the invocation before any read.
//! - **The payload MUST be exactly `{}`, the first page, or `{"after": "<search id>"}`, the page
//!   after that id** ([`after`]), and nothing else; any other payload is refused before any read,
//!   with a sentence that repeats nothing it holds. An `after` that no watch holds is no error: the
//!   page is of the searches whose ids follow it.
//! - **A page MUST hold at most [`PAGE_SIZE`] searches**, so that the function's time does not grow
//!   with the number of searches: a caller follows `next` from page to page (D104's "a function
//!   whose time grows with the number of searches MUST page across invocations").
//! - **It MUST only read**: [`history_view::history_of`], whose reads over `store::DynamoStore` are
//!   each a `Query`, and the watches' one `Query` of `pk = WATCHES`
//!   (`store::DynamoStore`'s `watches`). Its role MAY call `dynamodb:Query` on the data table and
//!   nothing else.
//! - **It makes no request to a cruise line**, and reads no clock.
//!
//! The answer is `history_view`'s JSON ([`history_view::HistoryView`]), the page's searches in the
//! order of their ids, the same shape the rehearsal returns as its `history`, **and a key `next`**:
//! the last search id of the page when more searches follow it, else `null`.
//!
//! ```json
//! { "searches": [ ... ], "sailings": [ ... ], "next": "3068bd7776131a9fe0..." }
//! ```

use std::fmt;

use checker::days_searches;
use history::{SearchId, Store};
use history_view::{HistoryView, SearchToShow, history_of};
use serde::Serialize;
use serde_json::Value;
use watch::WatchStore;

/// The most searches one page holds: **10**. The function's timeout is 900 seconds and a search's
/// read takes up to 30 seconds (D91), so a page takes 300 seconds at most, a third of the timeout,
/// however many searches the watches hold.
pub const PAGE_SIZE: usize = 10;

/// The payload's one key, for the page after a search id.
const AFTER_KEY: &str = "after";

/// Why an invocation read nothing at all. Its text is a sentence for a person, which names a
/// variable but never holds a credential or anything the payload holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A variable the function needs is not set.
    Missing(&'static str),
    /// A variable is set to something the function cannot use.
    Malformed {
        /// The variable.
        variable: &'static str,
        /// Why, as a sentence that holds nothing of its value.
        why: String,
    },
    /// The payload is not exactly `{}` or `{"after": "<search id>"}`.
    Payload(&'static str),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(variable) => write!(
                f,
                "The function's configuration has no {variable}, so nothing was read."
            ),
            Self::Malformed { variable, why } => write!(
                f,
                "The function's {variable} is malformed, so nothing was read: {why}"
            ),
            Self::Payload(why) => write!(
                f,
                "The invocation's payload is refused, so nothing was read: {why}"
            ),
        }
    }
}

impl std::error::Error for Refused {}

impl From<checker_lambda::Refused> for Refused {
    fn from(refused: checker_lambda::Refused) -> Self {
        match refused {
            checker_lambda::Refused::Missing(variable) => Self::Missing(variable),
            checker_lambda::Refused::Malformed { variable, why } => {
                Self::Malformed { variable, why }
            }
            // The checker's payload and clock are never read here.
            checker_lambda::Refused::Payload(_) | checker_lambda::Refused::Clock => {
                Self::Payload("It is not the history function's payload.")
            }
        }
    }
}

/// The search id the payload asks the page after, or `None` for the first page.
///
/// The payload MUST be exactly `{}` or `{"after": "<64 lowercase hexadecimal digits>"}`. A payload
/// that is not an object, or holds another key, or whose `after` is not such an id, is refused,
/// with a sentence that repeats nothing the payload holds.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other payload.
pub fn after(payload: &Value) -> Result<Option<SearchId>, Refused> {
    let Value::Object(fields) = payload else {
        return Err(Refused::Payload("It is not a JSON object."));
    };
    if fields.is_empty() {
        return Ok(None);
    }
    let Some(after) = fields.get(AFTER_KEY) else {
        return Err(Refused::Payload(
            "It holds a key other than `after`; the first page is `{}`.",
        ));
    };
    if fields.len() != 1 {
        return Err(Refused::Payload("It holds a key other than `after`."));
    }
    after
        .as_str()
        .filter(|id| id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .and_then(|id| SearchId::new(id).ok())
        .map(Some)
        .ok_or(Refused::Payload(
            "Its `after` is not 64 lowercase hexadecimal digits.",
        ))
}

/// One page of the history: [`HistoryView`]'s searches and sailings, and where the next page is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HistoryPage {
    /// The page's searches and every sailing they listed.
    #[serde(flatten)]
    pub view: HistoryView,
    /// The page's last search id when more searches follow it, to give as `after`; else `None`,
    /// written `null`.
    pub next: Option<SearchId>,
}

/// The history could not be read. Its text is a sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable(pub String);

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The history could not be read: {}", self.0)
    }
}

impl std::error::Error for Unreadable {}

/// Reads the page of at most [`PAGE_SIZE`] of the day's searches that follow `after` (the first
/// page for `None`), in the order of their ids, on the calling thread: the searches from
/// `watches`, their history from `history`.
///
/// # Errors
///
/// [`Unreadable`], with the store's sentence, when a read fails.
pub fn read_page<W: WatchStore, S: Store>(
    watches: &W,
    history: &S,
    after: Option<&SearchId>,
) -> Result<HistoryPage, Unreadable> {
    let days = days_searches(watches).map_err(|error| Unreadable(error.to_string()))?;
    let mut following: Vec<SearchToShow> = days
        .searches
        .into_iter()
        .filter(|search| after.is_none_or(|after| search.id > *after))
        .take(PAGE_SIZE + 1)
        .map(|search| SearchToShow {
            id: search.id,
            url: search.url,
        })
        .collect();
    let more = following.len() > PAGE_SIZE;
    following.truncate(PAGE_SIZE);
    let next = if more {
        following.last().map(|search| search.id.clone())
    } else {
        None
    };
    let view = history_of(history, &following).map_err(|error| Unreadable(error.to_string()))?;
    Ok(HistoryPage { view, next })
}

#[cfg(test)]
mod tests;
