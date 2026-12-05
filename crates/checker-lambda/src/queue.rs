//! The checker taking one SQS message (E0.7-T02-S02, E0.7-T04-S01, D104, D110, D113): the queue's
//! event, its one message's search id, the check of that search from the watches, and the notifier
//! started when the day's last search is stored, while the UTC day is still the one checked.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The event MUST be exactly `{"Records": [one record]}`** ([`queued_search`]): the record's
//!   `eventSource` is `aws:sqs` and its `body` is exactly `{"searchId": "<64 lowercase hex>"}`, a
//!   message naming its search by its id only (the epic). Anything else is refused before any
//!   read, with a sentence that repeats nothing the event holds. The envelope is read with
//!   `serde_json`, not `aws_lambda_events`, so that the function takes no dependency for fields
//!   it never reads. A run by hand is not this path: [`is_queue_event`] tells them apart, and
//!   [`hand_request`](crate::hand_request) reads a run by hand's payload.
//! - **This path MUST need only [`crate::TABLE_VARIABLE`]** and, optionally, [`NOTIFIER_VARIABLE`]
//!   ([`queue_config_from`]): the searches come from the watches.
//! - **A message SQS sent on an earlier UTC day than the one the clock reads MUST be dropped
//!   unread and unclaimed** ([`QueuedOutcome::Stale`], [`check_queued_at`]), by the record's
//!   `SentTimestamp` attribute ([`queued_sent_at`]): it was meant for a day that is over, and the
//!   day's own dispatcher queues the search again. A record with no such attribute is handled.
//! - **The order MUST be this one**, for the UTC day the clock reads as the invocation starts
//!   ([`check_queued`]):
//!   1. The day's searches are read from the watches (`checker::days_searches`).
//!   2. **A message naming an id no watch holds is dropped unread and unclaimed**
//!      ([`QueuedOutcome::Dropped`]): nothing is written.
//!   3. The search's attempt is claimed (`checker::claim_attempt`). **A claim lost reads nothing
//!      more** ([`QueuedOutcome::AlreadyAttempted`]), so a message delivered twice never reads a
//!      line twice in one UTC day.
//!   4. The search's `META` item is put and the check made ([`check_one_reporting`]), **the check
//!      item written last, as the commit point** (D66).
//!   5. **Only when this invocation stored the day's check**, whether a read or a failed read
//!      (D9), and [`NOTIFIER_VARIABLE`] is set, `checker::all_checked` is asked over **the day's
//!      searches read afresh from the watches, after the check is stored**, as its rustdoc
//!      requires, so that a search added to a watch during the read keeps the day from being done
//!      until its own check. When it is true, the notifier is invoked asynchronously
//!      (`InvocationType::Event`) with `{}`, through an [`Invoker`], **but only while the UTC day
//!      the clock reads is still the one checked** (D113): a check that ends after midnight UTC
//!      MUST NOT start the notifier, which would decide the new day before any of its checks.
//!      **A failed invoke MUST NOT fail the invocation**: it is logged and answered, and the
//!      notifier's backstop schedule covers the day (D104). A check made by hand
//!      (`{"searchId": "<id>"}`) counts toward `all_checked` and never invokes the notifier.
//! - **An invocation whose check ends in an error MUST fail**, so that its message goes to the
//!   dead-letter queue: [`QueuedResponse::failed`] says so, and the binary returns an error. Every
//!   other outcome is an answer.
//!
//! The answer is one JSON object:
//!
//! ```json
//! {
//!   "day": "2026-12-03",
//!   "searchId": "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4",
//!   "outcome": "checked",
//!   "search": { "searchUrl": "https://www.celebritycruises.com/cruises?...",
//!              "searchId": "3068bd77...", "outcome": "checked",
//!              "check": { "day": "2026-12-03", "readAt": 1796292000, "requests": 1,
//!                         "result": { "outcome": "read", "sailings": 6 } },
//!              "changes": [] },
//!   "error": null,
//!   "notifier": "invoked"
//! }
//! ```
//!
//! - **`outcome` is `stale`, `dropped`, `already_attempted`, `checked`, `already_checked`,
//!   `not_after_last_success` or `error`.** `search` is the search's outcome in the checker's own
//!   JSON when a check ran, else `null`. `error` is `{"kind", "error"}` for an `error`, else `null`.
//! - **`notifier` is `not_asked`** (this invocation stored no check), **`not_configured`**
//!   ([`NOTIFIER_VARIABLE`] is not set), **`not_done`** (another search has no check yet),
//!   **`day_over`** (the UTC day turned before the notifier was asked for), **`invoked`**,
//!   **`invoke_failed`** or **`read_failed`**; `notifierError` holds a failed
//!   call's AWS error code, never a message, and is absent otherwise.

use std::fmt;

use aws_sdk_lambda::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_lambda::primitives::Blob;
use aws_sdk_lambda::types::InvocationType;
use checker::{Clock, DaySearch, all_checked, claim_attempt, days_searches};
use history::{AttemptClaim, AttemptStore, SearchId, UtcSeconds};
use sailing::{CruiseLine, Date, Fetch, FetchError};
use serde::Serialize;
use serde_json::Value;
use watch::WatchStore;

use crate::{
    ErrorKind, Refused, Search, SearchOutcome, SearchResult, SearchStore, aws_identity,
    bounded_retry, bounded_timeouts, check_one_reporting, table_config, utc_day,
};

/// The environment variable that holds the notifier's function name, which the checker invokes at
/// the day's last check. The application stack sets it (E0.7-T04-S01); where it is not set, the
/// checker invokes nothing (D110).
pub const NOTIFIER_VARIABLE: &str = "ITINERARYWATCH_NOTIFIER";

/// The SQS event's one key.
const RECORDS_KEY: &str = "Records";

/// The `eventSource` of a record SQS sends.
const SQS_SOURCE: &str = "aws:sqs";

/// The record's attributes, and the one that holds when SQS was sent the message.
const ATTRIBUTES_KEY: &str = "attributes";
const SENT_TIMESTAMP_KEY: &str = "SentTimestamp";

/// The message body's one key.
const SEARCH_ID_KEY: &str = "searchId";

/// The longest a Lambda function's name is.
const FUNCTION_NAME_LENGTH: usize = 64;

/// The configuration of the queue's path: the table, and the notifier's name where one is set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueConfig {
    /// The name of the table the history and the watches are kept in.
    pub table: String,
    /// The notifier's function name, or `None` where [`NOTIFIER_VARIABLE`] is not set.
    pub notifier: Option<String>,
}

/// Reads the queue path's configuration through `lookup`. **It MUST NOT need
/// `ITINERARYWATCH_SEARCHES`.**
///
/// # Errors
///
/// [`Refused::Missing`] when [`crate::TABLE_VARIABLE`] is not set, and [`Refused::Malformed`] when it is
/// not a table name, or [`NOTIFIER_VARIABLE`] is set and is not a function's name (1 to 64 letters,
/// digits, `-` and `_`). **No refusal holds a value.**
pub fn queue_config_from(lookup: impl Fn(&str) -> Option<String>) -> Result<QueueConfig, Refused> {
    let table = table_config(&lookup)?;
    let notifier = match lookup(NOTIFIER_VARIABLE) {
        None => None,
        Some(name) => {
            let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
            if (1..=FUNCTION_NAME_LENGTH).contains(&name.len()) && name.bytes().all(allowed) {
                Some(name)
            } else {
                return Err(Refused::Malformed {
                    variable: NOTIFIER_VARIABLE,
                    why: "It is not a Lambda function's name.".to_owned(),
                });
            }
        }
    };
    Ok(QueueConfig { table, notifier })
}

/// Whether `payload` is an SQS event rather than a schedule's `{"search": n}`: an object with a
/// `Records` key. [`queued_search`] then judges the rest.
#[must_use]
pub fn is_queue_event(payload: &Value) -> bool {
    payload
        .as_object()
        .is_some_and(|fields| fields.contains_key(RECORDS_KEY))
}

/// The id of the search the SQS event names.
///
/// The event MUST be an object whose one key is `Records`, a list of exactly one record, an object
/// whose `eventSource` is `aws:sqs` and whose `body` is a string holding exactly
/// `{"searchId": "<64 lowercase hex digits>"}`. Any other event is refused, with a sentence that
/// repeats nothing the event holds, so that no log line holds a body a caller chose.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other event.
pub fn queued_search(payload: &Value) -> Result<SearchId, Refused> {
    let refuse = |why: &str| Err(Refused::Payload(why.to_owned()));
    let Value::Object(fields) = payload else {
        return refuse("It is not a JSON object.");
    };
    if fields.len() != 1 {
        return refuse("It holds a key other than `Records`.");
    }
    let Some(Value::Array(records)) = fields.get(RECORDS_KEY) else {
        return refuse("Its `Records` is not a list.");
    };
    let [record] = records.as_slice() else {
        return refuse("It does not hold exactly one record.");
    };
    let Value::Object(record) = record else {
        return refuse("Its record is not a JSON object.");
    };
    if record.get("eventSource").and_then(Value::as_str) != Some(SQS_SOURCE) {
        return refuse("Its record is not from SQS.");
    }
    let Some(body) = record.get("body").and_then(Value::as_str) else {
        return refuse("Its record has no body text.");
    };
    let Ok(Value::Object(body)) = serde_json::from_str::<Value>(body) else {
        return refuse("Its record's body is not a JSON object.");
    };
    if body.len() != 1 {
        return refuse("Its record's body holds a key other than `searchId`.");
    }
    let id = body
        .get(SEARCH_ID_KEY)
        .and_then(Value::as_str)
        .filter(|id| {
            id.len() == 64
                && id
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        });
    match id.map(SearchId::new) {
        Some(Ok(id)) => Ok(id),
        _ => refuse("Its record's `searchId` is not 64 lowercase hexadecimal digits."),
    }
}

/// When SQS was sent the event's one message, from its record's `SentTimestamp` attribute,
/// milliseconds since the epoch as a string, in whole seconds; `None` when the attribute is absent
/// or is not such a number. The event is otherwise judged by [`queued_search`].
#[must_use]
pub fn queued_sent_at(payload: &Value) -> Option<UtcSeconds> {
    let millis: i64 = payload
        .get(RECORDS_KEY)?
        .get(0)?
        .get(ATTRIBUTES_KEY)?
        .get(SENT_TIMESTAMP_KEY)?
        .as_str()?
        .parse()
        .ok()?;
    Some(UtcSeconds(millis.div_euclid(1000)))
}

/// Starts the notifier, asynchronously.
pub trait Invoker {
    /// Invokes the notifier with `{}` and does not wait for it.
    ///
    /// # Errors
    ///
    /// The failure's AWS error code, or a word for its kind where AWS gave none. **It MUST NOT be
    /// a message, a payload or anything the response holds.**
    fn invoke_notifier(&self) -> Result<(), String>;
}

/// The Lambda client's configuration, from Lambda's variables through `lookup`, bounded by the
/// checker's constants as the `DynamoDB` client is.
///
/// # Errors
///
/// [`Refused::Missing`] when the region or a key is not set.
pub fn lambda_config(
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<aws_sdk_lambda::Config, Refused> {
    let (region, credentials) = aws_identity(lookup)?;
    Ok(aws_sdk_lambda::Config::builder()
        .behavior_version(aws_sdk_lambda::config::BehaviorVersion::latest())
        .region(region)
        .credentials_provider(credentials)
        .timeout_config(bounded_timeouts())
        .retry_config(bounded_retry())
        .build())
}

/// The real [`Invoker`]: Lambda's `Invoke` with `InvocationType::Event` and the payload `{}`.
///
/// Like `store::DynamoStore`, it runs the SDK's future on `runtime`, so **[`Invoker::invoke_notifier`]
/// MUST be called from outside that runtime's async context**, such as from `spawn_blocking`, and the
/// runtime MUST be a multi-thread one with its I/O and time drivers enabled.
pub struct LambdaInvoker {
    client: aws_sdk_lambda::Client,
    function: String,
    runtime: tokio::runtime::Handle,
}

impl LambdaInvoker {
    /// The invoker of the function `function`, through `client`, on `runtime`.
    #[must_use]
    pub fn new(
        client: aws_sdk_lambda::Client,
        function: impl Into<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            client,
            function: function.into(),
            runtime,
        }
    }
}

impl Invoker for LambdaInvoker {
    fn invoke_notifier(&self) -> Result<(), String> {
        let call = self
            .client
            .invoke()
            .function_name(&self.function)
            .invocation_type(InvocationType::Event)
            .payload(Blob::new(b"{}".to_vec()))
            .send();
        match self.runtime.block_on(call) {
            Ok(output) if output.status_code() == 202 => Ok(()),
            Ok(_) => Err("unexpected_status".to_owned()),
            Err(error) => Err(aws_error_code(&error)),
        }
    }
}

/// A failed AWS call's error code, or a word for its kind where it has none: **never its message**,
/// which MAY hold a name or an address. Every function's client reports a failure through it.
#[must_use]
pub fn aws_error_code<E, R>(error: &SdkError<E, R>) -> String
where
    E: ProvideErrorMetadata,
{
    match error {
        SdkError::ServiceError(service) => service
            .err()
            .code()
            .map_or_else(|| "service_error".to_owned(), str::to_owned),
        SdkError::TimeoutError(_) => "timeout".to_owned(),
        SdkError::DispatchFailure(_) => "dispatch_failure".to_owned(),
        SdkError::ResponseError(_) => "response_error".to_owned(),
        SdkError::ConstructionFailure(_) => "construction_failure".to_owned(),
        _ => "failed".to_owned(),
    }
}

/// What became of one message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QueuedOutcome {
    /// SQS was sent the message on an earlier UTC day: nothing was read, claimed or written.
    Stale,
    /// No watch holds the search any more: nothing was read, claimed or written.
    Dropped,
    /// The search's attempt for the day was claimed already: nothing more was read or written.
    AlreadyAttempted,
    /// The search was checked, and the check stored: a read or a failed read (D9).
    Checked,
    /// The search already has a check for the day. Nothing was fetched.
    AlreadyChecked,
    /// The day is not after the search's last successful check. Nothing was fetched.
    NotAfterLastSuccess,
    /// The search could not be checked.
    Error,
}

impl QueuedOutcome {
    /// The outcome's name, as on the wire.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stale => "stale",
            Self::Dropped => "dropped",
            Self::AlreadyAttempted => "already_attempted",
            Self::Checked => "checked",
            Self::AlreadyChecked => "already_checked",
            Self::NotAfterLastSuccess => "not_after_last_success",
            Self::Error => "error",
        }
    }
}

/// What became of the notifier's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifierStep {
    /// This invocation stored no check, so it did not ask whether the day is done.
    NotAsked,
    /// [`NOTIFIER_VARIABLE`] is not set, so nothing was asked or invoked (D110).
    NotConfigured,
    /// Another of the day's searches has no check yet.
    NotDone,
    /// Every search was checked, but the UTC day turned before the notifier was asked for, so it
    /// was not invoked (D113). The backstop schedule covers the day.
    DayOver,
    /// The notifier was invoked.
    Invoked,
    /// The notifier's invoke failed. The backstop schedule covers the day.
    InvokeFailed,
    /// The watches or the day's checks could not be read, so the notifier was not asked for.
    ReadFailed,
}

impl NotifierStep {
    /// The step's name, as on the wire.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotAsked => "not_asked",
            Self::NotConfigured => "not_configured",
            Self::NotDone => "not_done",
            Self::DayOver => "day_over",
            Self::Invoked => "invoked",
            Self::InvokeFailed => "invoke_failed",
            Self::ReadFailed => "read_failed",
        }
    }
}

/// An error's kind and sentence, in the answer only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct QueuedError {
    /// What failed.
    pub kind: ErrorKind,
    /// One sentence on why, which starts with a capital and holds no secret.
    pub error: String,
}

/// What one SQS invocation returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuedResponse {
    /// The UTC day the message was handled for.
    pub day: Date,
    /// The search the message named.
    pub search_id: SearchId,
    /// What became of the message.
    pub outcome: QueuedOutcome,
    /// The search's outcome in the checker's JSON, when a check ran; else `None`, written `null`.
    pub search: Option<SearchOutcome>,
    /// Why the outcome is `error`; else `None`, written `null`.
    pub error: Option<QueuedError>,
    /// What became of the notifier's start.
    pub notifier: NotifierStep,
    /// A failed call's AWS error code; absent unless the notifier's start failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notifier_error: Option<String>,
}

impl QueuedResponse {
    /// Whether the invocation MUST fail, so that its message goes to the dead-letter queue: only
    /// for an `error`.
    #[must_use]
    pub const fn failed(&self) -> bool {
        matches!(self.outcome, QueuedOutcome::Error)
    }

    /// An answer with no check and no notifier.
    const fn without_check(day: Date, search_id: SearchId, outcome: QueuedOutcome) -> Self {
        Self {
            day,
            search_id,
            outcome,
            search: None,
            error: None,
            notifier: NotifierStep::NotAsked,
            notifier_error: None,
        }
    }

    /// An `error` before any check.
    fn errored(day: Date, search_id: SearchId, kind: ErrorKind, error: impl fmt::Display) -> Self {
        Self {
            error: Some(QueuedError {
                kind,
                error: error.to_string(),
            }),
            ..Self::without_check(day, search_id, QueuedOutcome::Error)
        }
    }
}

/// Handles the message that names `search_id`, for the UTC day `day`, on the calling thread: the
/// crate's rustdoc gives the order. `notifier` is `None` where [`NOTIFIER_VARIABLE`] is not set.
/// A client for the search's line is made by `make_fetch` only once the attempt is claimed.
pub fn check_queued<W, S, F, M>(
    watches: &W,
    store: &mut S,
    search_id: &SearchId,
    day: Date,
    make_fetch: M,
    clock: &dyn Clock,
    notifier: Option<&dyn Invoker>,
) -> QueuedResponse
where
    W: WatchStore,
    S: SearchStore + AttemptStore,
    F: Fetch,
    M: FnOnce(CruiseLine) -> Result<F, FetchError>,
{
    let days = match days_searches(watches) {
        Ok(days) => days,
        Err(error) => {
            return QueuedResponse::errored(
                day,
                search_id.clone(),
                ErrorKind::Store,
                format!("The watches could not be read: {error}"),
            );
        }
    };
    let Some(found) = days.search(search_id).cloned() else {
        return QueuedResponse::without_check(day, search_id.clone(), QueuedOutcome::Dropped);
    };
    match claim_attempt(store, &found, day, clock) {
        Ok(AttemptClaim::Claimed) => {}
        Ok(AttemptClaim::AlreadyAttempted(_)) => {
            return QueuedResponse::without_check(
                day,
                search_id.clone(),
                QueuedOutcome::AlreadyAttempted,
            );
        }
        Err(error) => {
            return QueuedResponse::errored(
                day,
                search_id.clone(),
                ErrorKind::Store,
                format!("The attempt could not be claimed: {error}"),
            );
        }
    }
    let DaySearch {
        id,
        cruise_line,
        url,
    } = found;
    let search = Search {
        url,
        id,
        cruise_line,
    };
    let (result, cache) = check_one_reporting(store, &search, make_fetch(cruise_line), day, clock);
    let outcome = match &result {
        SearchResult::Checked { .. } => QueuedOutcome::Checked,
        SearchResult::AlreadyChecked => QueuedOutcome::AlreadyChecked,
        SearchResult::NotAfterLastSuccess { .. } => QueuedOutcome::NotAfterLastSuccess,
        SearchResult::Error { .. } => QueuedOutcome::Error,
    };
    let error = match &result {
        SearchResult::Error { kind, error } => Some(QueuedError {
            kind: *kind,
            error: error.clone(),
        }),
        _ => None,
    };
    let (notifier, notifier_error) = if outcome == QueuedOutcome::Checked {
        notifier_step(watches, store, day, clock, notifier)
    } else {
        (NotifierStep::NotAsked, None)
    };
    QueuedResponse {
        day,
        search_id: search.id.clone(),
        outcome,
        search: Some(SearchOutcome {
            search_url: search.url,
            search_id: search.id,
            result,
            cache,
        }),
        error,
        notifier,
        notifier_error,
    }
}

/// Asks whether the day's every search has its check stored, and, when so and while `clock` still
/// reads the UTC day `day` (D113), starts the notifier. The day's searches are read afresh from
/// `watches`, after this invocation's check is stored (`checker::all_checked`'s rule): a search
/// added to a watch while the read ran is among them.
fn notifier_step<W: WatchStore, S: SearchStore>(
    watches: &W,
    store: &S,
    day: Date,
    clock: &dyn Clock,
    notifier: Option<&dyn Invoker>,
) -> (NotifierStep, Option<String>) {
    let Some(notifier) = notifier else {
        return (NotifierStep::NotConfigured, None);
    };
    let Ok(days) = days_searches(watches) else {
        return (NotifierStep::ReadFailed, None);
    };
    match all_checked(store, day, &days.searches) {
        Err(_) => (NotifierStep::ReadFailed, None),
        Ok(false) => (NotifierStep::NotDone, None),
        Ok(true) if utc_day(clock.now()) != Some(day) => (NotifierStep::DayOver, None),
        Ok(true) => match notifier.invoke_notifier() {
            Ok(()) => (NotifierStep::Invoked, None),
            Err(code) => (NotifierStep::InvokeFailed, Some(code)),
        },
    }
}

/// Handles the message that names `search_id` for the UTC day the clock reads now, with
/// [`check_queued`] on the blocking pool (D50): the stores, the HTTP client and the invoker are
/// moved onto it. A check that panics becomes an [`ErrorKind::Stopped`] error. A message SQS was
/// sent (`sent`, from [`queued_sent_at`]) on an earlier UTC day is [`QueuedOutcome::Stale`], and
/// nothing is read.
///
/// # Errors
///
/// [`Refused::Clock`] when the clock reads before 1970-01-01; then nothing is read.
pub async fn check_queued_at<W, S, F, M, C, I>(
    watches: W,
    store: S,
    search_id: SearchId,
    sent: Option<UtcSeconds>,
    make_fetch: M,
    clock: C,
    notifier: Option<I>,
) -> Result<QueuedResponse, Refused>
where
    W: WatchStore + Send + 'static,
    S: SearchStore + AttemptStore + Send + 'static,
    F: Fetch,
    M: FnOnce(CruiseLine) -> Result<F, FetchError> + Send + 'static,
    C: Clock + Send + 'static,
    I: Invoker + Send + 'static,
{
    let day = utc_day(clock.now()).ok_or(Refused::Clock)?;
    if sent.and_then(utc_day).is_some_and(|sent| sent < day) {
        return Ok(QueuedResponse::without_check(
            day,
            search_id,
            QueuedOutcome::Stale,
        ));
    }
    let task = {
        let search_id = search_id.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = store;
            check_queued(
                &watches,
                &mut store,
                &search_id,
                day,
                make_fetch,
                &clock,
                notifier.as_ref().map(|invoker| invoker as &dyn Invoker),
            )
        })
    };
    Ok(task.await.unwrap_or_else(|error| {
        QueuedResponse::errored(
            day,
            search_id,
            ErrorKind::Stopped,
            format!("The check stopped before it returned: {error}"),
        )
    }))
}

#[cfg(test)]
mod tests;
