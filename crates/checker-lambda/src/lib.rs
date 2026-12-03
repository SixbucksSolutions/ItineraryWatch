//! The checker Lambda function's logic (E0.4-T03-S01, E0.5-T03-S01, E0.7-T02-S02): one search
//! checked an invocation, the one its payload names, through [`checker::check_search`] into the
//! history's store, and its outcome returned.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Two payloads name the search** (D110). **`{"search": n}`, the schedules', is the one the
//!   rest of this page describes, and MUST keep working exactly as before E0.7** until
//!   E0.7-T04-S01 replaces the schedules. **An SQS event names a search of the watches by its id**
//!   (the rules of `queue.rs`: [`queued_search`], [`check_queued`]): it needs only
//!   [`TABLE_VARIABLE`] and the optional [`NOTIFIER_VARIABLE`], claims the search's attempt, and
//!   invokes the notifier through an [`Invoker`] when its check is the day's last stored.
//!
//! - **The searches and the table MUST come from the function's configuration only**:
//!   [`SEARCHES_VARIABLE`], a JSON list of search URLs, and [`TABLE_VARIABLE`], the table's name,
//!   both set by the application stack. **The payload MUST be exactly `{"search": n}`**, where `n`
//!   is the 0-based index of a configured search ([`search_index`]), so that no caller can make the
//!   checker read another URL or write another table (D66, D86): it names a search only by its
//!   place in the configuration.
//! - **A configuration or a payload that is missing or malformed MUST refuse the whole invocation
//!   before any check starts** ([`Refused`]): no search is checked, no item is written and no
//!   request is made. A search URL is malformed when the adapter of the line whose site it is on,
//!   Celebrity's or Norwegian's, refuses it, or when it is on neither site; two URLs an adapter
//!   reads as one search are a duplicate. A payload is malformed when it is not an object, has no
//!   `search` or any other key, its `search` is not a whole number from 0, or names no configured
//!   search.
//! - **The UTC day MUST be read once, from the clock, as the invocation starts** ([`utc_day`]),
//!   and the search is checked for that day.
//! - **The search MUST be checked inside `tokio::task::spawn_blocking`** (D50), since the adapters
//!   are blocking and `store::DynamoStore`'s methods MUST be called from outside the runtime's async
//!   context. Its HTTP client, its line's own ([`LineFetch`]), is built and dropped on that blocking
//!   thread.
//! - **A search is read by its line's adapter**: a Celebrity search by `CelebrityAdapter`, exactly
//!   as before v0.5, and a Norwegian one by `NorwegianAdapter::read_with_cache`, whose every
//!   response's cache values the answer shows (D89, D90).
//! - **The search's `META` item, its cruise line and URL, is put before its check**, whole, so
//!   that writing it again changes nothing (`docs/history-table.md`). Nothing else writes it.
//! - **A search that cannot be checked MUST be an outcome in the answer, never a panic of the
//!   function**: a refused check ([`SearchResult::AlreadyChecked`],
//!   [`SearchResult::NotAfterLastSuccess`]), or an error with its sentence
//!   ([`SearchResult::Error`]). A failed read is a check (D9), not an error.
//! - **Every `DynamoDB` call MUST be bounded** by [`dynamodb_config`]'s timeouts and retries, so
//!   that the stack's timeout for the function is sized on real limits (`infra/README.md`).
//!
//! The answer is one JSON object: the UTC day, the index of the search checked, and a list of its
//! one outcome, the shape `scripts/history_summary.py` renders:
//!
//! ```json
//! {
//!   "day": "2026-12-01",
//!   "searchIndex": 1,
//!   "searches": [
//!     { "searchUrl": "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&...",
//!       "searchId": "...",
//!       "outcome": "checked",
//!       "check": { "day": "2026-12-01", "readAt": 1796119200, "requests": 27,
//!                  "result": { "outcome": "read", "sailings": 13 } },
//!       "changes": [ { "day": "2026-12-01", "key": "...", "kind": "new",
//!                      "before": null, "after": 1 } ],
//!       "responses": [ { "url": "https://www.ncl.com/api/v2/vacations/search?...",
//!                        "cdnCache": "HIT", "upstreamServiceTime": "156" } ],
//!       "droppedOutsideMonths": 0 }
//!   ]
//! }
//! ```
//!
//! - **`outcome` is `checked`** with `check`, the check as stored (`history::CheckRecord`, whose
//!   `readAt` is whole seconds since the epoch, UTC, and whose `result` is a read with its count of
//!   sailings, or a failed read with its D9 `reason` and `detail`), and `changes`, the changes it
//!   reported, none for a baseline or a failed read; **`already_checked`** when the search has a
//!   check for the day; **`not_after_last_success`** with `lastSuccess`; or **`error`** with its
//!   `kind` and its `error` sentence. Nothing was fetched for the two refusals.
//! - **`responses` and `droppedOutsideMonths` are there exactly when a Norwegian read ran**
//!   ([`CacheReport`]): each response's URL, its `cdn-cache` (`cdnCache`) and its
//!   `x-envoy-upstream-service-time` (`upstreamServiceTime`), each `null` when absent, in request
//!   order, and the sailings dropped for departing outside the search's months. A Celebrity
//!   search's outcome has neither, so its answer is as it was before v0.5.

use std::cell::RefCell;
use std::fmt;
use std::time::{Duration, UNIX_EPOCH};

use aws_sdk_dynamodb::config::retry::RetryConfig;
use aws_sdk_dynamodb::config::timeout::TimeoutConfig;
use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};
use celebrity::CelebrityAdapter;
use checker::{CheckError, Clock, check_search, line_name, line_search_id};
use history::{Change, CheckRecord, SearchId, Store, UtcSeconds};
use norwegian::{MonotonicClock, NorwegianAdapter};
use sailing::{
    Adapter, CruiseLine, Date, Fetch, FetchError, HttpRequest, HttpResponse, ReadError, Sailing,
};
use serde::Serialize;
use serde_json::Value;
use store::{DynamoStore, StoreError};

mod queue;

pub use queue::{
    Invoker, LambdaInvoker, NOTIFIER_VARIABLE, NotifierStep, QueueConfig, QueuedOutcome,
    QueuedResponse, aws_error_code, check_queued, check_queued_at, is_queue_event, lambda_config,
    queue_config_from, queued_search,
};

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
    /// The invocation's payload is not `{"search": n}` with `n` a configured search's index.
    Payload(String),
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
            Self::Payload(why) => write!(
                f,
                "The invocation's payload is refused, so no search was checked: {why}"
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
/// [`Refused::Malformed`] when the searches are not a non-empty JSON list of distinct searches,
/// each accepted by the adapter of the line whose site it is on, Celebrity's or Norwegian's, or the
/// table's name is not one `DynamoDB` allows.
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

/// The searches in `text`, a JSON list of search URLs, each read by its line's adapter.
fn searches_from(text: &str) -> Result<Vec<Search>, String> {
    let urls: Vec<String> = serde_json::from_str(text)
        .map_err(|_| "It is not a JSON list of search URLs.".to_owned())?;
    if urls.is_empty() {
        return Err("It lists no search.".to_owned());
    }
    let mut searches: Vec<Search> = Vec::with_capacity(urls.len());
    for (index, url) in urls.into_iter().enumerate() {
        let number = index + 1;
        let Some(line) = line_of(&url) else {
            return Err(format!(
                "Search {number} is not on a cruise line's site with an adapter: only \
                 Celebrity's and Norwegian's."
            ));
        };
        let id = line_search_id(line, &url).map_err(|sentence| {
            format!(
                "Search {number} is not one the {} adapter can read: {sentence}",
                line_name(line)
            )
        })?;
        if let Some(first) = searches.iter().position(|search| search.id == id) {
            return Err(format!(
                "Search {number} is the same search as search {}.",
                first + 1
            ));
        }
        searches.push(Search {
            url,
            id,
            cruise_line: line,
        });
    }
    Ok(searches)
}

/// The line whose site `url` is on, by its host alone, or `None` for a site with no adapter or
/// text that is not a URL. The line's adapter then judges the rest, so that it alone says what it
/// reads.
fn line_of(url: &str) -> Option<CruiseLine> {
    let parsed = url::Url::parse(url).ok()?;
    match parsed.host_str()? {
        "www.celebritycruises.com" => Some(CruiseLine::Celebrity),
        "www.ncl.com" | "ncl.com" => Some(CruiseLine::Norwegian),
        _ => None,
    }
}

/// The index of the search the payload names, out of `configured` searches.
///
/// The payload MUST be a JSON object with one key, `search`, whose value is a whole number from 0
/// below `configured`. A float, even `1.0`, a string, a boolean, `null` and a negative number are
/// refused. No sentence repeats what the payload holds but a number, so that the log line a refusal
/// writes holds nothing a caller chose.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other payload.
pub fn search_index(payload: &Value, configured: usize) -> Result<usize, Refused> {
    let refuse = |why: &str| Err(Refused::Payload(why.to_owned()));
    let Value::Object(fields) = payload else {
        return refuse("It is not a JSON object.");
    };
    let Some(search) = fields.get("search") else {
        return refuse("It has no `search`.");
    };
    if fields.len() != 1 {
        return refuse("It holds a key other than `search`.");
    }
    let Some(index) = search.as_u64() else {
        return refuse("Its `search` is not a whole number from 0.");
    };
    match usize::try_from(index) {
        Ok(index) if index < configured => Ok(index),
        _ => Err(Refused::Payload(format!(
            "Its `search`, {index}, is not a configured search's index: {configured} are \
             configured, numbered from 0."
        ))),
    }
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

/// The region and the credentials of the function's role, from Lambda's variables through `lookup`,
/// read once for this invocation. Every AWS client of the functions is built from them, so that
/// none holds a credential of its own and none reads the instance's metadata.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set. A value is never put in an error.
pub fn aws_identity(
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<(Region, Credentials), Refused> {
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
    Ok((Region::new(region), credentials))
}

/// The timeouts every AWS client of the functions has: a connection within
/// [`DYNAMODB_CONNECT_TIMEOUT`], an attempt within [`DYNAMODB_ATTEMPT_TIMEOUT`] and a call within
/// [`DYNAMODB_CALL_TIMEOUT`].
#[must_use]
pub fn bounded_timeouts() -> TimeoutConfig {
    TimeoutConfig::builder()
        .connect_timeout(DYNAMODB_CONNECT_TIMEOUT)
        .operation_attempt_timeout(DYNAMODB_ATTEMPT_TIMEOUT)
        .operation_timeout(DYNAMODB_CALL_TIMEOUT)
        .build()
}

/// The retries every AWS client of the functions has: the SDK's standard retry, at most
/// [`DYNAMODB_MAX_ATTEMPTS`] attempts.
#[must_use]
pub fn bounded_retry() -> RetryConfig {
    RetryConfig::standard().with_max_attempts(DYNAMODB_MAX_ATTEMPTS)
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
    let (region, credentials) = aws_identity(lookup)?;
    Ok(aws_sdk_dynamodb::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(region)
        .credentials_provider(credentials)
        .timeout_config(bounded_timeouts())
        .retry_config(bounded_retry())
        .build())
}

/// The table's name from [`TABLE_VARIABLE`] through `lookup`: the whole configuration of a
/// function that reads the searches from the watches (E0.7-T02-S02, D104).
///
/// # Errors
///
/// [`Refused::Missing`] when it is not set, and [`Refused::Malformed`] when it is not a name
/// `DynamoDB` allows.
pub fn table_config(lookup: impl Fn(&str) -> Option<String>) -> Result<String, Refused> {
    let table = lookup(TABLE_VARIABLE).ok_or(Refused::Missing(TABLE_VARIABLE))?;
    table_from(table).map_err(|why| Refused::Malformed {
        variable: TABLE_VARIABLE,
        why,
    })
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

/// What one invocation returns: the UTC day, the index of the search checked, and its outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CheckerResponse {
    /// The UTC day the search was checked for.
    pub day: Date,
    /// The 0-based index of the search checked, as the payload named it.
    #[serde(rename = "searchIndex")]
    pub search_index: usize,
    /// The search's outcome, the list's one entry: a list, so that the answer keeps the shape it
    /// had when every search was checked in one invocation.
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
    /// A Norwegian read's cache values, when one ran; `None`, and absent on the wire, otherwise.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheReport>,
}

/// What a Norwegian read reports beside its result (D89, D90), from
/// `NorwegianAdapter::read_with_cache`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheReport {
    /// Each response's cache values, in request order; a request with no response has none.
    pub responses: Vec<ResponseCache>,
    /// How many distinct sailings were dropped for departing outside the search's months.
    pub dropped_outside_months: usize,
}

/// One response's cache values, which tell two copies of one URL apart (D89).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseCache {
    /// The request's URL, exactly as sent.
    pub url: String,
    /// The `desc` of `server-timing`'s `cdn-cache` entry, such as `HIT`, or `None`.
    pub cdn_cache: Option<String>,
    /// `x-envoy-upstream-service-time`, as sent, such as `156`, or `None`.
    pub upstream_service_time: Option<String>,
}

impl From<norwegian::ResponseCache> for ResponseCache {
    fn from(response: norwegian::ResponseCache) -> Self {
        Self {
            url: response.url,
            cdn_cache: response.cdn_cache,
            upstream_service_time: response.upstream_service_time,
        }
    }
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

/// The Norwegian adapter, through [`Adapter`], keeping what `read_with_cache` reports beside the
/// result. Its `read` is exactly `NorwegianAdapter`'s, with the real [`MonotonicClock`].
#[derive(Default)]
struct NorwegianReporting {
    /// What the last read reported, once one has run.
    report: RefCell<Option<CacheReport>>,
}

impl Adapter for NorwegianReporting {
    fn cruise_line(&self) -> CruiseLine {
        NorwegianAdapter.cruise_line()
    }

    fn read(&self, search_url: &str, fetch: &dyn Fetch) -> Result<Vec<Sailing>, ReadError> {
        let read = NorwegianAdapter.read_with_cache(search_url, fetch, &MonotonicClock::new());
        *self.report.borrow_mut() = Some(CacheReport {
            responses: read
                .responses
                .into_iter()
                .map(ResponseCache::from)
                .collect(),
            dropped_outside_months: read.dropped_outside_months,
        });
        read.result
    }

    fn canonical_search(&self, search_url: &str) -> Result<String, ReadError> {
        NorwegianAdapter.canonical_search(search_url)
    }
}

/// The real HTTP client of one line: each adapter's own transport, both reqwest's blocking client
/// as its crate configures it.
pub enum LineFetch {
    /// Celebrity's client.
    Celebrity(celebrity::ReqwestFetch),
    /// Norwegian's client.
    Norwegian(norwegian::ReqwestFetch),
}

impl LineFetch {
    /// Builds `line`'s client. It MUST be called on the blocking thread that uses it (D50).
    ///
    /// # Errors
    ///
    /// A [`FetchError`] when the client cannot be built.
    pub fn new(line: CruiseLine) -> Result<Self, FetchError> {
        match line {
            CruiseLine::Celebrity => celebrity::ReqwestFetch::new().map(Self::Celebrity),
            CruiseLine::Norwegian => norwegian::ReqwestFetch::new()
                .map(Self::Norwegian)
                .map_err(|error| FetchError(error.0)),
        }
    }
}

impl Fetch for LineFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        match self {
            Self::Celebrity(fetch) => Fetch::fetch(fetch, request),
            Self::Norwegian(fetch) => Fetch::fetch(fetch, request),
        }
    }
}

/// Checks one search for the UTC day `day`, on the calling thread: puts its `META` item, then,
/// with the HTTP client `fetch` or why it could not be built, runs [`checker::check_search`]
/// through the adapter of the search's line, with `clock` for the time the read starts.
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
    check_one_reporting(store, search, fetch, day, clock).0
}

/// [`check_one`], and what a Norwegian read reported beside its result, when one ran.
pub fn check_one_reporting<S, F>(
    store: &mut S,
    search: &Search,
    fetch: Result<F, FetchError>,
    day: Date,
    clock: &dyn Clock,
) -> (SearchResult, Option<CacheReport>)
where
    S: SearchStore,
    F: Fetch,
{
    if let Err(error) = store.put_search(&search.id, search.cruise_line, &search.url) {
        let error = SearchResult::error(ErrorKind::Store, format!("The store failed: {error}"));
        return (error, None);
    }
    let fetch = match fetch {
        Ok(fetch) => fetch,
        Err(error) => return (SearchResult::error(ErrorKind::Client, error.0), None),
    };
    let norwegian = NorwegianReporting::default();
    let adapter: &dyn Adapter = match search.cruise_line {
        CruiseLine::Celebrity => &CelebrityAdapter,
        CruiseLine::Norwegian => &norwegian,
    };
    let result = match check_search(store, adapter, &search.url, &fetch, day, clock) {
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
    };
    (result, norwegian.report.into_inner())
}

/// Checks the search at `index` of `searches` for the UTC day the clock reads now, with
/// [`check_one_reporting`] on the blocking pool and a client from `make_fetch` for the search's
/// line. A check that panics becomes an [`ErrorKind::Stopped`] error.
///
/// # Errors
///
/// [`Refused::Payload`] when `index` is not a search's index, and [`Refused::Clock`] when the clock
/// reads before 1970-01-01; then nothing is checked.
pub async fn check_search_at<S, F, M, C>(
    searches: Vec<Search>,
    index: usize,
    store: S,
    make_fetch: M,
    clock: C,
) -> Result<CheckerResponse, Refused>
where
    S: SearchStore + Send + 'static,
    F: Fetch,
    M: FnOnce(CruiseLine) -> Result<F, FetchError> + Send + 'static,
    C: Clock + Send + 'static,
{
    let configured = searches.len();
    let Some(search) = searches.into_iter().nth(index) else {
        return Err(Refused::Payload(format!(
            "Its `search`, {index}, is not a configured search's index: {configured} are \
             configured, numbered from 0."
        )));
    };
    let day = utc_day(clock.now()).ok_or(Refused::Clock)?;
    let task = {
        let search = search.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = store;
            check_one_reporting(
                &mut store,
                &search,
                make_fetch(search.cruise_line),
                day,
                &clock,
            )
        })
    };
    let (result, cache) = task.await.unwrap_or_else(|error| {
        let stopped = SearchResult::error(
            ErrorKind::Stopped,
            format!("The check stopped before it returned: {error}"),
        );
        (stopped, None)
    });
    Ok(CheckerResponse {
        day,
        search_index: index,
        searches: vec![SearchOutcome {
            search_url: search.url,
            search_id: search.id,
            result,
            cache,
        }],
    })
}

#[cfg(test)]
mod tests;
