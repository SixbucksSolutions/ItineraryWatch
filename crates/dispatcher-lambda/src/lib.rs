//! The dispatcher Lambda function's logic (E0.7-T02-S02, E0.7-T04-S01, D104, D112): the day's
//! searches, read from the watches, sent to the checker's FIFO queue, one message a search.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The payload MUST be exactly `{}`** ([`check_payload`]); anything else is refused before
//!   anything is read ([`Refused::Payload`]).
//! - **The configuration MUST be [`TABLE_VARIABLE`] and [`QUEUE_VARIABLE`]**, checked at start
//!   ([`config_from`]): the table's name, and an `https` SQS queue URL whose path ends in `.fifo`.
//!   **A refusal names the variable and MUST NOT hold its value.**
//! - **The settings MUST be read before the watches** (E0.9-T02-S03, D147, 5, D152), with one
//!   `SettingsStore::settings` call, no item meaning the defaults, none paused. **When they cannot
//!   be read, the call failing or the item malformed, the invocation MUST queue nothing and fail**
//!   ([`Unreadable::Settings`]); queuing every search was refused, since it would un-pause a paused
//!   line. **Its error and its log say only that the settings could not be read**, none of their
//!   content: no item text, URL or address.
//! - **For the UTC day the clock reads as the invocation starts, it MUST send one message for each
//!   distinct search the watches hold whose cruise line is not paused** (`checker::days_searches`),
//!   and nothing else ([`dispatch`]):
//!   - **The body is exactly the search's id**, `{"searchId":"<64 hex>"}`, never a URL: the checker
//!     reads the URL from the table (D86).
//!   - **`MessageGroupId` is the cruise line's name** as the `sailing` crate writes it in JSON,
//!     `celebrity` or `norwegian`, so that the lines are checked in parallel and each line one
//!     search at a time.
//!   - **`MessageDeduplicationId` is `<YYYY-MM-DD>-<search id>`**, so that a second run within
//!     SQS's five-minute deduplication window queues nothing twice.
//! - **Messages MUST be sent in batches of at most [`BATCH_SIZE`]**, SQS's most, behind the
//!   [`Queue`] trait. **A failed entry, or a failed batch, MUST be reported and MUST NOT stop the
//!   rest**: every other batch is still sent.
//! - **A paused line's search MUST NOT be queued** (D147, 5): it is counted in
//!   [`DispatchResponse::paused`] and in no other count, and **it MUST NOT count as a failure to
//!   queue**.
//! - **An invocation that queued fewer messages than the searches it meant to queue, the day's
//!   searches but the paused ones, MUST fail, after sending every one it can** (D112,
//!   [`DispatchResponse::short`]), so that a search left unqueued shows as the function's error,
//!   never as a success.
//! - **An invocation MUST fail when any watch item could not be read, or any watch's search URL was
//!   refused by its adapter, but only after every readable watch's searches are queued** (D117,
//!   [`DispatchResponse::incomplete`]): one bad item MUST NOT cost the other watches their day.
//!   Its error and its log name how many, never a URL, a watch's id or an address.
//! - **No answer and no log line MAY hold a URL, a queue's address, a message's body or an error's
//!   message.** A failure is its search's id and its error's code only.
//!
//! The answer is one JSON object:
//!
//! ```json
//! {
//!   "day": "2026-12-03",
//!   "searches": 3,
//!   "paused": 1,
//!   "queued": 1,
//!   "failed": [ { "searchId": "3068bd77...", "code": "InternalError" } ],
//!   "refusedUrls": 0,
//!   "unreadableWatches": 0
//! }
//! ```
//!
//! `searches` is the day's distinct searches, `paused` those among them whose line is paused, which
//! are not queued, `queued` those SQS accepted, and `refusedUrls` and `unreadableWatches` the counts
//! `checker::days_searches` reports beside them, which stop no other watch's searches being queued
//! but fail the invocation (D117).

use std::fmt;

use checker::{DaySearch, DaysSearches, days_searches};
use history::SearchId;
use sailing::{CruiseLine, Date};
use serde::Serialize;
use serde_json::{Value, json};
use store::SettingsStore;
use watch::WatchStore;

mod sqs;

pub use sqs::{DEADLINE_CODE, SqsQueue, sqs_config};

/// The environment variable that holds the name of the table the watches are kept in.
pub use checker_lambda::TABLE_VARIABLE;

/// The environment variable that holds the checks queue's URL: an `https` SQS URL whose path ends
/// in `.fifo`. The application stack sets it (E0.7-T04-S01).
pub const QUEUE_VARIABLE: &str = "ITINERARYWATCH_QUEUE_URL";

/// The most messages one `SendMessageBatch` takes, which is SQS's limit.
pub const BATCH_SIZE: usize = 10;

/// The function's configuration, read and checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// The name of the table the watches are kept in.
    pub table: String,
    /// The checks queue's URL. **It MUST NOT be logged or answered.**
    pub queue_url: String,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("table", &self.table)
            .field("queue_url", &"..")
            .finish()
    }
}

/// Why an invocation sent nothing at all. Its text is a sentence for a person, which names a
/// variable but never holds its value, a credential or anything the payload holds.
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
    /// The payload is not exactly `{}`.
    Payload(&'static str),
    /// The clock reads before 1970-01-01, which a working clock never does.
    Clock,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(variable) => write!(
                f,
                "The function's configuration has no {variable}, so nothing was queued."
            ),
            Self::Malformed { variable, why } => write!(
                f,
                "The function's {variable} is malformed, so nothing was queued: {why}"
            ),
            Self::Payload(why) => write!(
                f,
                "The invocation's payload is refused, so nothing was queued: {why}"
            ),
            Self::Clock => f.write_str("The clock reads before 1970-01-01, so nothing was queued."),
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
            // The checker's payload is never read here; its sentence is not this function's.
            checker_lambda::Refused::Payload(_) => {
                Self::Payload("It is not the dispatcher's payload.")
            }
            checker_lambda::Refused::Clock => Self::Clock,
        }
    }
}

/// Reads the configuration through `lookup`, which gives an environment variable's value.
///
/// # Errors
///
/// [`Refused::Missing`] when [`TABLE_VARIABLE`] or [`QUEUE_VARIABLE`] is not set, and
/// [`Refused::Malformed`] when the table's name is not one `DynamoDB` allows, or the queue's value
/// is not an `https` URL with a host whose path ends in `.fifo`. **No refusal holds a value.**
pub fn config_from(lookup: impl Fn(&str) -> Option<String>) -> Result<Config, Refused> {
    let table = checker_lambda::table_config(&lookup)?;
    let queue_url = lookup(QUEUE_VARIABLE).ok_or(Refused::Missing(QUEUE_VARIABLE))?;
    if !is_fifo_queue_url(&queue_url) {
        return Err(Refused::Malformed {
            variable: QUEUE_VARIABLE,
            why: "It is not an https URL of a FIFO queue, whose path ends in `.fifo`.".to_owned(),
        });
    }
    Ok(Config { table, queue_url })
}

/// Whether `text` is a value [`QUEUE_VARIABLE`] MAY hold: an `https` URL with a host whose path
/// ends in `.fifo`. The API function checks its own copy of the variable by it too.
#[must_use]
pub fn is_fifo_queue_url(text: &str) -> bool {
    url::Url::parse(text).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some()
            && std::path::Path::new(url.path())
                .extension()
                .is_some_and(|extension| extension == "fifo")
    })
}

/// Checks the payload: **exactly `{}`**.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other payload. **No sentence repeats anything the
/// payload holds.**
pub fn check_payload(payload: &Value) -> Result<(), Refused> {
    match payload {
        Value::Object(fields) if fields.is_empty() => Ok(()),
        Value::Object(_) => Err(Refused::Payload("It holds a key; it MUST be `{}`.")),
        _ => Err(Refused::Payload("It is not a JSON object.")),
    }
}

/// One message to queue: a search's id, and how SQS groups and deduplicates it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The batch entry's id: the search's id, which is distinct in a batch and 64 characters of
    /// SQS's allowed 80.
    pub id: String,
    /// The body, exactly `{"searchId":"<id>"}`.
    pub body: String,
    /// `MessageGroupId`: the cruise line's name.
    pub group: String,
    /// `MessageDeduplicationId`: `<YYYY-MM-DD>-<search id>`.
    pub deduplication: String,
}

impl Message {
    /// The message that queues `search` for the UTC day `day`.
    #[must_use]
    pub fn of(day: Date, search: &DaySearch) -> Self {
        let id = search.id.as_str();
        Self {
            id: id.to_owned(),
            body: json!({ "searchId": id }).to_string(),
            group: line_name(search.cruise_line),
            deduplication: format!("{day}-{id}"),
        }
    }
}

/// The cruise line's name as the `sailing` crate writes it in JSON: `celebrity` or `norwegian`.
fn line_name(line: CruiseLine) -> String {
    match serde_json::to_value(line) {
        Ok(Value::String(name)) => name,
        // A unit variant is always a string; a test pins both names.
        _ => unreachable!("A cruise line is a JSON string"),
    }
}

/// What the queue did with one entry of a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    /// The entry's id: [`Message::id`].
    pub id: String,
    /// `Ok` when the queue accepted it, or the error's **code**, never its message.
    pub result: Result<(), String>,
}

/// The queue the messages are sent to: the dispatcher's, and the API function's for a search no
/// watch held before (E0.7-T03-S01), which shares this trait and [`queue_searches`].
pub trait Queue {
    /// Sends one batch of at most [`BATCH_SIZE`] messages and says what became of each entry.
    ///
    /// # Errors
    ///
    /// The whole batch's failure: its AWS error code, or a word for its kind, **never a message**.
    /// Every entry of the batch then counts as failed with it.
    fn send_batch(&mut self, batch: &[Message]) -> Result<Vec<Delivery>, String>;
}

/// One search that was not queued.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    /// The search's id.
    pub search_id: SearchId,
    /// The failure's error code.
    pub code: String,
}

/// What one invocation returns. **It holds no URL, queue address, body or error message.**
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchResponse {
    /// The UTC day the searches were queued for.
    pub day: Date,
    /// How many distinct searches the watches held, those of a paused line included.
    pub searches: usize,
    /// How many of them were not queued because their cruise line is paused (E0.9-T02-S03, D147,
    /// 5). **A paused search is no failure to queue**: `searches - paused` is what the invocation
    /// meant to queue.
    pub paused: usize,
    /// How many the queue accepted.
    pub queued: usize,
    /// Each search the queue did not accept, in the order of its id.
    pub failed: Vec<Failed>,
    /// How many watch search URLs their adapter refused, so that they are no search of the day's.
    pub refused_urls: usize,
    /// How many watch items could not be read.
    pub unreadable_watches: usize,
}

impl DispatchResponse {
    /// Whether fewer messages were queued than the searches the invocation meant to queue, the
    /// day's searches but the paused ones, so that it MUST fail (D112), once every one it could
    /// send is sent.
    #[must_use]
    pub const fn short(&self) -> bool {
        self.queued < self.searches.saturating_sub(self.paused)
    }

    /// Whether a watch item could not be read, or a watch's search URL was refused by its adapter,
    /// so that the invocation MUST fail (D117), once every readable watch's searches are queued.
    #[must_use]
    pub const fn incomplete(&self) -> bool {
        self.unreadable_watches > 0 || self.refused_urls > 0
    }

    /// Why the invocation MUST fail, as a sentence of counts that holds no URL, id or address, or
    /// `None` when it succeeds: it is [`short`](Self::short) (D112) or
    /// [`incomplete`](Self::incomplete) (D117), or both.
    #[must_use]
    pub fn failure(&self) -> Option<String> {
        let mut reasons = Vec::new();
        if self.short() {
            let meant = self.searches.saturating_sub(self.paused);
            reasons.push(format!(
                "{} of the day's {} searches were not queued",
                meant - self.queued,
                meant
            ));
        }
        if self.unreadable_watches > 0 {
            reasons.push(format!(
                "{} watch items could not be read",
                self.unreadable_watches
            ));
        }
        if self.refused_urls > 0 {
            reasons.push(format!(
                "{} watch search URLs were refused",
                self.refused_urls
            ));
        }
        if reasons.is_empty() {
            None
        } else {
            Some(format!("Day {}: {}", self.day, reasons.join("; ")))
        }
    }
}

/// The settings or the watches could not be read at all, so nothing was queued. Its text is a
/// sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// The watches could not be read, with why.
    Watches(String),
    /// The settings could not be read (E0.9-T02-S03, D152): the call failed, or the item is
    /// malformed. **It holds no why**, so that none of the item's content reaches a log or an
    /// error.
    Settings,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Watches(why) => write!(
                f,
                "The watches could not be read, so nothing was queued: {why}"
            ),
            Self::Settings => f.write_str("The settings could not be read, so nothing was queued."),
        }
    }
}

impl std::error::Error for Unreadable {}

/// Queues each of the day's searches, read from `watches`, in batches of [`BATCH_SIZE`], in the
/// order of the searches' ids, **but those of a line `settings` pauses** (E0.9-T02-S03, D147, 5).
/// A failed entry or batch is in the answer, and the rest are sent. **The settings are read
/// first, before the watches.**
///
/// # Errors
///
/// [`Unreadable::Settings`] when the settings cannot be read, and [`Unreadable::Watches`] when
/// the watches cannot be read at all; then nothing is sent. **The settings' error is dropped**: it
/// is the item's content that MUST NOT reach a log (D152).
pub fn dispatch<W: WatchStore, S: SettingsStore, Q: Queue>(
    watches: &W,
    settings: &S,
    queue: &mut Q,
    day: Date,
) -> Result<DispatchResponse, Unreadable> {
    let settings = settings.settings().map_err(|_| Unreadable::Settings)?;
    let DaysSearches {
        searches,
        refused,
        unreadable,
    } = days_searches(watches).map_err(|error| Unreadable::Watches(error.to_string()))?;
    let held = searches.len();
    let (paused, to_queue): (Vec<DaySearch>, Vec<DaySearch>) = searches
        .into_iter()
        .partition(|search| settings.is_paused(search.cruise_line));
    let (queued, failed) = queue_searches(queue, day, &to_queue);
    Ok(DispatchResponse {
        day,
        searches: held,
        paused: paused.len(),
        queued,
        failed,
        refused_urls: refused.len(),
        unreadable_watches: unreadable.len(),
    })
}

/// Queues each of `searches` for the UTC day `day`, one [`Message::of`] each, in batches of
/// [`BATCH_SIZE`] in the order given, and says how many the queue accepted and which it did not.
/// **A failed entry or batch MUST NOT stop the rest.** The dispatcher sends the day's searches
/// through it, and the API a search no watch held before (E0.7-T03-S01, D104).
pub fn queue_searches<Q: Queue>(
    queue: &mut Q,
    day: Date,
    searches: &[DaySearch],
) -> (usize, Vec<Failed>) {
    let mut queued = 0;
    let mut failed = Vec::new();
    for batch in searches.chunks(BATCH_SIZE) {
        let messages: Vec<Message> = batch
            .iter()
            .map(|search| Message::of(day, search))
            .collect();
        let sent = queue.send_batch(&messages);
        for (search, message) in batch.iter().zip(&messages) {
            let result = match &sent {
                Err(code) => Err(code.clone()),
                Ok(deliveries) => deliveries
                    .iter()
                    .find(|delivery| delivery.id == message.id)
                    .map_or_else(|| Err("missing_result".to_owned()), |d| d.result.clone()),
            };
            match result {
                Ok(()) => queued += 1,
                Err(code) => failed.push(Failed {
                    search_id: search.id.clone(),
                    code,
                }),
            }
        }
    }
    (queued, failed)
}

#[cfg(test)]
mod tests;
