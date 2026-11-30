//! The checker Lambda function's logic (E0.4-T03-S01): every configured search checked once, one
//! after another, through [`checker::check_search`] into the history's store, and each search's
//! outcome returned.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The searches and the table MUST come from the function's configuration only**:
//!   [`SEARCHES_VARIABLE`], a JSON list of search URLs, and [`TABLE_VARIABLE`], the table's name,
//!   both set by the application stack. **The invocation's payload MUST be ignored**, so that no
//!   caller can make the checker read another URL or write another table.
//! - **A configuration that is missing or malformed MUST refuse the whole invocation before any
//!   check starts** ([`Refused`]): no search is checked, no item is written and no request is made.
//!   A search URL is malformed when the Celebrity adapter, the only one until v0.5, refuses it, and
//!   two URLs the adapter reads as one search are a duplicate.
//! - **The UTC day MUST be read once, from the clock, as the invocation starts** ([`utc_day`]),
//!   and every search is checked for that day.
//! - **The searches MUST be checked one after another, never at once**, in the order configured,
//!   each inside `tokio::task::spawn_blocking` (D50), since the adapter is blocking and
//!   `store::DynamoStore`'s methods MUST be called from outside the runtime's async context. Each
//!   search's HTTP client is built and dropped on that blocking thread.
//! - **Each search's `META` item, its cruise line and URL, is put before its check**, whole, so
//!   that writing it again changes nothing (`docs/history-table.md`). Nothing else writes it.
//! - **A search that cannot be checked MUST be an outcome in the answer, never a panic of the
//!   function or a refusal of the others**: a refused check ([`SearchResult::AlreadyChecked`],
//!   [`SearchResult::NotAfterLastSuccess`]), or an error with its sentence
//!   ([`SearchResult::Error`]). A failed read is a check (D9), not an error.
//! - **Every `DynamoDB` call MUST be bounded** by [`dynamodb_config`]'s timeouts and retries, so
//!   that the stack's timeout for the function is sized on real limits (`infra/README.md`).
//!
//! The answer is one JSON object, the UTC day and each search's outcome, in the order configured:
//!
//! ```json
//! {
//!   "day": "2026-12-01",
//!   "searches": [
//!     { "searchUrl": "https://www.celebritycruises.com/cruises?search=...",
//!       "searchId": "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4",
//!       "outcome": "checked",
//!       "check": { "day": "2026-12-01", "readAt": 1796119200, "requests": 1,
//!                  "result": { "outcome": "read", "sailings": 6 } },
//!       "changes": [ { "day": "2026-12-01", "key": "...", "kind": "new",
//!                      "before": null, "after": 1 } ] }
//!   ]
//! }
//! ```
//!
//! - **`outcome` is `checked`** with `check`, the check as stored (`history::CheckRecord`, whose
//!   `readAt` is whole seconds since the epoch, UTC, and whose `result` is a read with its count of
//!   sailings, or a failed read with its D9 `reason` and `detail`), and
//!   `changes`, the changes it reported, none for a baseline or a failed read; **`already_checked`**
//!   when the search has a check for the day; **`not_after_last_success`** with `lastSuccess`; or
//!   **`error`** with its `kind` and its `error` sentence. Nothing was fetched for the two refusals.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use aws_sdk_dynamodb::config::retry::RetryConfig;
use aws_sdk_dynamodb::config::timeout::TimeoutConfig;
use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};
use celebrity::CelebrityAdapter;
use checker::{CheckError, Clock, check_search, search_id};
use history::{Change, CheckRecord, SearchId, Store, UtcSeconds};
use sailing::{Adapter, CruiseLine, Date, Fetch, FetchError, ReadError};
use serde::Serialize;
use store::{DynamoStore, StoreError};

/// The environment variable that holds the searches: a JSON list of search URLs.
pub const SEARCHES_VARIABLE: &str = "ITINERARYWATCH_SEARCHES";

/// The environment variable that holds the name of the table the history is kept in.
pub const TABLE_VARIABLE: &str = "ITINERARYWATCH_TABLE";

/// The environment variables Lambda sets for the function's region and its role's credentials.
const REGION_VARIABLE: &str = "AWS_REGION";
const ACCESS_KEY_VARIABLE: &str = "AWS_ACCESS_KEY_ID";
const SECRET_KEY_VARIABLE: &str = "AWS_SECRET_ACCESS_KEY";
const SESSION_TOKEN_VARIABLE: &str = "AWS_SESSION_TOKEN";

/// The longest the client MAY wait to connect to `DynamoDB`.
pub const DYNAMODB_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// The longest one attempt of a `DynamoDB` call MAY take, its connection included.
pub const DYNAMODB_ATTEMPT_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest one `DynamoDB` call MAY take, every attempt and the waits between them included.
/// The stack's timeout for the function is sized against it (`infra/itinerarywatch_infra`).
pub const DYNAMODB_CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// The most attempts one `DynamoDB` call MAY make: the SDK's standard retry, on throttling and
/// transient errors only, with its own backoff.
pub const DYNAMODB_MAX_ATTEMPTS: u32 = 3;

/// One configured search, checked by its URL and known by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// The search URL, as configured.
    pub url: String,
    /// The search's id: [`checker::search_id`] of its adapter's canonical form.
    pub id: SearchId,
    /// The search's cruise line, for its `META` item.
    pub cruise_line: CruiseLine,
}

/// The function's configuration, read and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The searches, in the order configured, none a duplicate of another.
    pub searches: Vec<Search>,
    /// The name of the table the history is kept in.
    pub table: String,
}

/// Why an invocation checked nothing at all. Its text is a sentence for a person, which names a
/// variable but never holds a credential.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A variable the function needs is not set.
    Missing(&'static str),
    /// A variable is set to something the function cannot use.
    Malformed {
        /// The variable.
        variable: &'static str,
        /// Why, as a sentence.
        why: String,
    },
    /// The clock reads before 1970-01-01, which a working clock never does.
    Clock,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(variable) => write!(
                f,
                "The function's configuration has no {variable}, so no search was checked."
            ),
            Self::Malformed { variable, why } => write!(
                f,
                "The function's {variable} is malformed, so no search was checked: {why}"
            ),
            Self::Clock => {
                f.write_str("The clock reads before 1970-01-01, so no search was checked.")
            }
        }
    }
}

impl std::error::Error for Refused {}

/// Reads the configuration through `lookup`, which gives an environment variable's value.
///
/// # Errors
///
/// [`Refused::Missing`] when [`SEARCHES_VARIABLE`] or [`TABLE_VARIABLE`] is not set, and
/// [`Refused::Malformed`] when the searches are not a non-empty JSON list of distinct searches the
/// Celebrity adapter accepts, or the table's name is not one `DynamoDB` allows.
pub fn config_from(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, Refused> {
    let searches = lookup(SEARCHES_VARIABLE).ok_or(Refused::Missing(SEARCHES_VARIABLE))?;
    let table = lookup(TABLE_VARIABLE).ok_or(Refused::Missing(TABLE_VARIABLE))?;
    let searches = searches_from(&searches).map_err(|why| Refused::Malformed {
        variable: SEARCHES_VARIABLE,
        why,
    })?;
    let table = table_from(table).map_err(|why| Refused::Malformed {
        variable: TABLE_VARIABLE,
        why,
    })?;
    Ok(Config { searches, table })
}

/// The searches in `text`, a JSON list of search URLs, each read by the Celebrity adapter.
fn searches_from(text: &str) -> Result<Vec<Search>, String> {
    let urls: Vec<String> = serde_json::from_str(text)
        .map_err(|_| "It is not a JSON list of search URLs.".to_owned())?;
    if urls.is_empty() {
        return Err("It lists no search.".to_owned());
    }
    let adapter = CelebrityAdapter;
    let mut searches: Vec<Search> = Vec::with_capacity(urls.len());
    for (index, url) in urls.into_iter().enumerate() {
        let number = index + 1;
        let canonical = adapter.canonical_search(&url).map_err(|error| {
            let sentence = match error {
                ReadError::NotASearch(sentence) => sentence,
                ReadError::Failed(failure) => failure.detail,
            };
            format!(
                "Search {number} is not one the Celebrity adapter, the only one until v0.5, can \
                 read: {sentence}"
            )
        })?;
        let id = search_id(&canonical);
        if let Some(first) = searches.iter().position(|search| search.id == id) {
            return Err(format!(
                "Search {number} is the same search as search {}.",
                first + 1
            ));
        }
        searches.push(Search {
            url,
            id,
            cruise_line: adapter.cruise_line(),
        });
    }
    Ok(searches)
}

/// The table's name, if it is one `DynamoDB` allows: 3 to 255 letters, digits, `_`, `-` and `.`.
fn table_from(name: String) -> Result<String, String> {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.');
    if (3..=255).contains(&name.len()) && name.bytes().all(allowed) {
        Ok(name)
    } else {
        Err("It is not a DynamoDB table's name.".to_owned())
    }
}

/// The `DynamoDB` client's configuration, from Lambda's variables through `lookup`: the region,
/// and the function's role's credentials, read once for this invocation. The timeouts and retries
/// are this crate's constants, so that every call is bounded.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set. A value is never put in an error.
pub fn dynamodb_config(
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<aws_sdk_dynamodb::Config, Refused> {
    let region = lookup(REGION_VARIABLE).ok_or(Refused::Missing(REGION_VARIABLE))?;
    let access_key = lookup(ACCESS_KEY_VARIABLE).ok_or(Refused::Missing(ACCESS_KEY_VARIABLE))?;
    let secret_key = lookup(SECRET_KEY_VARIABLE).ok_or(Refused::Missing(SECRET_KEY_VARIABLE))?;
    let credentials = Credentials::new(
        access_key,
        secret_key,
        lookup(SESSION_TOKEN_VARIABLE),
        None,
        "lambda-environment",
    );
    Ok(aws_sdk_dynamodb::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(region))
        .credentials_provider(credentials)
        .timeout_config(
            TimeoutConfig::builder()
                .connect_timeout(DYNAMODB_CONNECT_TIMEOUT)
                .operation_attempt_timeout(DYNAMODB_ATTEMPT_TIMEOUT)
                .operation_timeout(DYNAMODB_CALL_TIMEOUT)
                .build(),
        )
        .retry_config(RetryConfig::standard().with_max_attempts(DYNAMODB_MAX_ATTEMPTS))
        .build())
}

/// The UTC day of the instant `now`, or `None` before 1970-01-01. It reads the date from the one
/// UTC formatter, `utc::iso8601`, so that no second calendar is kept.
#[must_use]
pub fn utc_day(now: UtcSeconds) -> Option<Date> {
    let seconds = u64::try_from(now.0).ok()?;
    let instant = UNIX_EPOCH.checked_add(Duration::from_secs(seconds))?;
    utc::iso8601(instant).get(..10)?.parse().ok()
}

/// A history store that also keeps each search's `META` item.
pub trait SearchStore: Store {
    /// Puts the search's `META` item, whole: its cruise line and URL. MUST be safe to repeat.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_search(
        &mut self,
        search: &SearchId,
        cruise_line: CruiseLine,
        search_url: &str,
    ) -> Result<(), Self::Error>;
}

impl SearchStore for DynamoStore {
    fn put_search(
        &mut self,
        search: &SearchId,
        cruise_line: CruiseLine,
        search_url: &str,
    ) -> Result<(), StoreError> {
        Self::put_search(self, search, cruise_line, search_url)
    }
}

/// What one invocation returns: the UTC day and each search's outcome, in the order configured.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CheckerResponse {
    /// The UTC day every search was checked for.
    pub day: Date,
    /// Each search's outcome.
    pub searches: Vec<SearchOutcome>,
}

/// One search's outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOutcome {
    /// The search URL, as configured.
    pub search_url: String,
    /// The search's id.
    pub search_id: SearchId,
    /// What became of its check.
    #[serde(flatten)]
    pub result: SearchResult,
}

/// What became of one search's check. On the wire it is tagged by `outcome`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum SearchResult {
    /// The search was checked, and the check stored: a read or a failed read (D9).
    Checked {
        /// The check as stored.
        check: CheckRecord,
        /// The changes the check reported: none for a baseline or a failed read.
        changes: Vec<Change>,
    },
    /// The search already has a check for the day. Nothing was fetched.
    AlreadyChecked,
    /// The day is not after the search's last successful check. Nothing was fetched.
    NotAfterLastSuccess {
        /// The day of the search's last successful check.
        #[serde(rename = "lastSuccess")]
        last_success: Date,
    },
    /// The search could not be checked.
    Error {
        /// What failed.
        kind: ErrorKind,
        /// One sentence on why, which starts with a capital and holds no secret.
        error: String,
    },
}

impl SearchResult {
    /// `"checked"`, `"already_checked"`, `"not_after_last_success"` or `"error"`, as on the wire.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Checked { .. } => "checked",
            Self::AlreadyChecked => "already_checked",
            Self::NotAfterLastSuccess { .. } => "not_after_last_success",
            Self::Error { .. } => "error",
        }
    }

    /// An error of `kind`, with its sentence.
    fn error(kind: ErrorKind, error: impl Into<String>) -> Self {
        Self::Error {
            kind,
            error: error.into(),
        }
    }
}

/// What failed when a search could not be checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The adapter refused the URL. The configuration is checked first, so it SHOULD NOT happen.
    NotASearch,
    /// The HTTP client could not be built. Nothing was fetched.
    Client,
    /// The store failed. Writes before the failure MAY be stored, and the next check finishes them.
    Store,
    /// The store's history is inconsistent. Nothing was written by the check.
    Inconsistent,
    /// The check panicked before it returned.
    Stopped,
}

impl ErrorKind {
    /// The kind's name, as on the wire.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotASearch => "not_a_search",
            Self::Client => "client",
            Self::Store => "store",
            Self::Inconsistent => "inconsistent",
            Self::Stopped => "stopped",
        }
    }
}

/// Checks one search for the UTC day `day`, on the calling thread: puts its `META` item, then,
/// with the HTTP client `fetch` or why it could not be built, runs [`checker::check_search`]
/// through the Celebrity adapter, with `clock` for the time the read starts.
pub fn check_one<S, F>(
    store: &mut S,
    search: &Search,
    fetch: Result<F, FetchError>,
    day: Date,
    clock: &dyn Clock,
) -> SearchResult
where
    S: SearchStore,
    F: Fetch,
{
    if let Err(error) = store.put_search(&search.id, search.cruise_line, &search.url) {
        return SearchResult::error(ErrorKind::Store, format!("The store failed: {error}"));
    }
    let fetch = match fetch {
        Ok(fetch) => fetch,
        Err(error) => return SearchResult::error(ErrorKind::Client, error.0),
    };
    match check_search(store, &CelebrityAdapter, &search.url, &fetch, day, clock) {
        Ok(checked) => SearchResult::Checked {
            check: checked.record,
            changes: checked.changes,
        },
        Err(CheckError::AlreadyChecked { .. }) => SearchResult::AlreadyChecked,
        Err(CheckError::NotAfterLastSuccess { last_success, .. }) => {
            SearchResult::NotAfterLastSuccess { last_success }
        }
        Err(error @ CheckError::NotASearch(_)) => {
            SearchResult::error(ErrorKind::NotASearch, error.to_string())
        }
        Err(error @ CheckError::Store(_)) => {
            SearchResult::error(ErrorKind::Store, error.to_string())
        }
        Err(error @ CheckError::Inconsistent(_)) => {
            SearchResult::error(ErrorKind::Inconsistent, error.to_string())
        }
    }
}

/// Checks every search for the UTC day the clock reads now, one after another, each with
/// [`check_one`] on the blocking pool and a client from `make_fetch`, and gathers the outcomes in
/// order. A check that panics becomes an [`ErrorKind::Stopped`] error, and the next search is
/// still checked.
///
/// # Errors
///
/// [`Refused::Clock`] when the clock reads before 1970-01-01; then nothing is checked.
pub async fn check_searches<S, F, M, C>(
    searches: Vec<Search>,
    store: S,
    make_fetch: M,
    clock: C,
) -> Result<CheckerResponse, Refused>
where
    S: SearchStore + Send + 'static,
    F: Fetch,
    M: Fn() -> Result<F, FetchError> + Clone + Send + 'static,
    C: Clock + Clone + Send + 'static,
{
    let day = utc_day(clock.now()).ok_or(Refused::Clock)?;
    let store = Arc::new(Mutex::new(store));
    let mut outcomes = Vec::with_capacity(searches.len());
    for search in searches {
        let task = {
            let (store, make_fetch, clock, search) = (
                Arc::clone(&store),
                make_fetch.clone(),
                clock.clone(),
                search.clone(),
            );
            tokio::task::spawn_blocking(move || {
                let mut store = store.lock().unwrap_or_else(PoisonError::into_inner);
                check_one(&mut *store, &search, make_fetch(), day, &clock)
            })
        };
        // Awaited before the next search starts: the searches never run at once.
        let result = task.await.unwrap_or_else(|error| {
            SearchResult::error(
                ErrorKind::Stopped,
                format!("The check stopped before it returned: {error}"),
            )
        });
        outcomes.push(SearchOutcome {
            search_url: search.url,
            search_id: search.id,
            result,
        });
    }
    Ok(CheckerResponse {
        day,
        searches: outcomes,
    })
}

#[cfg(test)]
mod tests;
