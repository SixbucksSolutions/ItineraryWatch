//! The rehearsal Lambda function's logic (E0.4-T03-S02): one of the rehearsal's four steps, a
//! check of one fixed search through [`checker::check_search`] (by way of
//! [`checker_lambda::check_one`]) from a recorded Celebrity response, on a simulated UTC day, into
//! the rehearsal's own table, and the search's history after it.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The function MUST take only `{"step": n}`, `n` a whole number from 1 to 4** ([`StepRequest`]).
//!   Any other payload MUST be refused before the table is touched: an unknown or repeated field, a
//!   missing step, a step of another type (`"2"`, `2.0`, `null`) or out of range (`0`, `5`, `-1`).
//!   The Lambda runtime reads the payload into [`StepRequest`] before the handler runs, so a refusal
//!   is a function error carrying its reason, and nothing is read or written.
//! - **It MUST make no request.** Its [`sailing::Fetch`] is [`RecordedFetch`], which holds no HTTP
//!   client: it answers the adapter's one expected request, page 1 of [`REHEARSAL_SEARCH_URL`]'s
//!   search, with the step's response from `fixtures/celebrity/rehearsal/`, compiled into the
//!   binary, and refuses any other request, such as a second page, which it has no recording of.
//!   A refused request is a failed read to the adapter, so it is recorded as a failed check (D9).
//! - **It MUST write the rehearsal's table only**, [`REHEARSAL_TABLE`], fixed here and not read
//!   from configuration, so that the rehearsal's sailings, derived from real ones, never mix with
//!   the history (D66). Its role MAY reach no other table.
//! - **Step 1 MUST first empty the table**, every item ([`RehearsalStore::empty`]), so that the
//!   rehearsal MAY be run again from the start. No other step deletes anything.
//! - **Each step is a check on its own simulated UTC day**, fixed so that every run shows the same
//!   days and times: step `n` is checked for 2026-12-0`n`, and its read is at 10:00 UTC that day,
//!   the schedule's default time ([`Step::day`], [`Step::read_at`]). Later steps are later days.
//!
//! # Steps out of order, or run twice
//!
//! **A step is an ordinary check, so the check routine's own rules decide it**, and every step,
//! refused or not, returns the search's history as it then stands:
//!
//! - **A step run again on the same table is `already_checked`**: its day has a check. Nothing is
//!   fetched, and nothing is written but the search's item, unchanged. Step 1 is the exception, as it empties the table first: it is always a new
//!   baseline.
//! - **A step whose day has no check, run after a later step that read, is
//!   `not_after_last_success`**, such as step 3 after steps 1, 2 and 4: its day is not after the last
//!   successful check's. Nothing is fetched, and nothing is written but the search's item,
//!   unchanged.
//! - **A step run after an earlier one was skipped is checked against the last successful check**:
//!   step 4 straight after step 2 reports no change, as after step 3; step 3 straight after step 1
//!   adds nothing, as it is a failed read whatever came before.
//! - **A step run on an empty table, with no step 1 before it, is that table's baseline**, from that
//!   step's response; step 3's, a failed read, is not, and stores its check alone.
//!
//! **The demo is steps 1 to 4 in order**, which show the baseline, one sailing changed (a port's
//! time), one new and one removed, a failed read (another market) that adds nothing, and no change
//! (`fixtures/celebrity/rehearsal/README.md`).
//!
//! The answer is one JSON object:
//!
//! ```json
//! {
//!   "step": 2,
//!   "day": "2026-12-02",
//!   "emptied": null,
//!   "search": { "searchUrl": "...", "searchId": "...", "outcome": "checked",
//!               "check": { "...": "..." }, "changes": [ { "...": "..." } ] },
//!   "history": { "searches": [ { "...": "..." } ], "sailings": [ { "...": "..." } ] }
//! }
//! ```
//!
//! `emptied` is the number of items step 1 deleted, and `null` for another step. `search` is the
//! step's outcome in the checker's JSON (`checker_lambda::SearchOutcome`): `checked`,
//! `already_checked`, `not_after_last_success` or `error`. `history` is the rehearsal search's
//! history in `history_view`'s JSON, the same shape the history function returns.

use std::cell::Cell;
use std::fmt;

use celebrity::CelebrityAdapter;
use checker::search_id;
use checker_lambda::{Search, SearchOutcome, SearchStore, check_one};
use history::UtcSeconds;
use history_view::{HistoryView, SearchToShow, history_of};
use sailing::{Adapter, Date, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use store::{DynamoStore, StoreError};

/// The rehearsal's table, the only one it writes (D66).
pub const REHEARSAL_TABLE: &str = "itinerarywatch-rehearsal";

/// The rehearsal's search: Terry's Jan 2028 Caribbean search (D2), the search the recorded
/// response was read for (`fixtures/celebrity/README.md`).
pub const REHEARSAL_SEARCH_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The one URL the recorded response came from, which the adapter's request MUST name.
const RECORDED_URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// The rehearsal search's filters, as the adapter sends them.
const RECORDED_FILTERS: &str = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// Each step's response, step 1 first, compiled into the binary.
const RESPONSES: [&[u8]; 4] = [
    include_bytes!("../../../fixtures/celebrity/rehearsal/step-1-baseline.json"),
    include_bytes!("../../../fixtures/celebrity/rehearsal/step-2-changed-added-removed.json"),
    include_bytes!("../../../fixtures/celebrity/rehearsal/step-3-other-market.json"),
    include_bytes!("../../../fixtures/celebrity/rehearsal/step-4-same-as-step-2.json"),
];

/// 2026-12-01 00:00:00 UTC, step 1's day, as whole seconds since the epoch.
const FIRST_DAY_SECONDS: i64 = 1_796_083_200;

/// A day, in seconds.
const DAY_SECONDS: i64 = 86_400;

/// 10:00 UTC, the schedule's default time (D66), when each step's read is made.
const READ_AT_SECONDS_IN_DAY: i64 = 36_000;

/// The number of steps.
pub const STEPS: u8 = 4;

/// One of the rehearsal's steps, 1 to 4. On the wire it is a whole number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u8")]
pub struct Step(u8);

impl Step {
    /// The step `number`, if it is 1 to 4.
    #[must_use]
    pub const fn new(number: u8) -> Option<Self> {
        if number >= 1 && number <= STEPS {
            Some(Self(number))
        } else {
            None
        }
    }

    /// The step's number, 1 to 4.
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// The step's simulated UTC day: 2026-12-01 for step 1, a day later for each step after it.
    #[must_use]
    pub fn day(self) -> Date {
        let first =
            Date::new(2026, 12, 1).unwrap_or_else(|| unreachable!("2026-12-01 is a real date"));
        first
            .add_days(u16::from(self.0 - 1))
            .unwrap_or_else(|| unreachable!("Three days after 2026-12-01 is a real date"))
    }

    /// When the step's read is made: 10:00 UTC on its day.
    #[must_use]
    pub fn read_at(self) -> UtcSeconds {
        UtcSeconds(FIRST_DAY_SECONDS + i64::from(self.0 - 1) * DAY_SECONDS + READ_AT_SECONDS_IN_DAY)
    }

    /// The step's recorded response, from `fixtures/celebrity/rehearsal/`.
    #[must_use]
    pub fn response(self) -> &'static [u8] {
        RESPONSES[usize::from(self.0 - 1)]
    }
}

impl TryFrom<u64> for Step {
    type Error = StepRefused;

    fn try_from(number: u64) -> Result<Self, StepRefused> {
        u8::try_from(number)
            .ok()
            .and_then(Self::new)
            .ok_or(StepRefused(number))
    }
}

impl From<Step> for u8 {
    fn from(step: Step) -> Self {
        step.0
    }
}

/// A step number out of range. Its text is a sentence for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepRefused(pub u64);

impl fmt::Display for StepRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The step MUST be 1, 2, 3 or 4, not {}", self.0)
    }
}

impl std::error::Error for StepRefused {}

/// The function's payload: `{"step": n}` and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRequest {
    /// The step to run.
    pub step: Step,
}

/// The rehearsal's search, with its id, as the checker configures a search.
///
/// # Errors
///
/// The adapter's sentence, were it ever to refuse [`REHEARSAL_SEARCH_URL`]; a test shows it does
/// not.
pub fn rehearsal_search() -> Result<Search, String> {
    let adapter = CelebrityAdapter;
    let canonical =
        adapter
            .canonical_search(REHEARSAL_SEARCH_URL)
            .map_err(|error| match error {
                ReadError::NotASearch(sentence) => sentence,
                ReadError::Failed(failure) => failure.detail,
            })?;
    Ok(Search {
        url: REHEARSAL_SEARCH_URL.to_owned(),
        id: search_id(&canonical),
        cruise_line: adapter.cruise_line(),
    })
}

/// A [`Fetch`] that never reaches the network: it answers one request, page 1 of the rehearsal's
/// search, with a step's recorded response, and refuses every other.
pub struct RecordedFetch {
    step: Step,
    answered: Cell<bool>,
}

impl RecordedFetch {
    /// The fetch for `step`, which has answered nothing yet.
    #[must_use]
    pub const fn new(step: Step) -> Self {
        Self {
            step,
            answered: Cell::new(false),
        }
    }
}

impl Fetch for RecordedFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        if self.answered.get() {
            return Err(FetchError(
                "The rehearsal has a recording of one request a step, page 1 of its search, and \
                 was asked for another; nothing was sent"
                    .to_owned(),
            ));
        }
        expected(&request).map_err(|why| {
            FetchError(format!(
                "The rehearsal has no recording of this request, and sent nothing: {why}"
            ))
        })?;
        self.answered.set(true);
        http::Response::builder()
            .status(200)
            .header(
                http::header::CONTENT_TYPE,
                "application/json; charset=utf-8",
            )
            .header(http::header::SERVER, "istio-envoy")
            .body(self.step.response().to_vec())
            .map_err(|_| FetchError("The recorded response could not be built".to_owned()))
    }
}

/// Whether `request` is the one the recordings answer: a `POST` to Celebrity's `/cruises/graph`
/// for page 1 of the rehearsal's search. Its error says what differs.
fn expected(request: &HttpRequest) -> Result<(), String> {
    if request.method() != http::Method::POST {
        return Err(format!("its method is {}, not POST", request.method()));
    }
    if request.uri() != RECORDED_URL {
        return Err(format!("it is for {}, not {RECORDED_URL}", request.uri()));
    }
    let body: Value =
        serde_json::from_slice(request.body()).map_err(|_| "its body is not JSON".to_owned())?;
    let variables = &body["variables"];
    if variables["filters"] != RECORDED_FILTERS {
        return Err("its filters are not the rehearsal search's".to_owned());
    }
    if variables["pagination"]["skip"] != 0 {
        return Err("it is not for page 1".to_owned());
    }
    Ok(())
}

/// The rehearsal's store: the checker's, and a way to empty it.
pub trait RehearsalStore: SearchStore {
    /// Deletes every item, and returns how many. MUST be safe to repeat.
    ///
    /// # Errors
    ///
    /// When the store fails; items deleted before the failure MAY stay deleted.
    fn empty(&mut self) -> Result<usize, Self::Error>;
}

impl RehearsalStore for DynamoStore {
    fn empty(&mut self) -> Result<usize, StoreError> {
        self.delete_every_item()
    }
}

/// What one step returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StepResponse {
    /// The step.
    pub step: Step,
    /// Its simulated UTC day.
    pub day: Date,
    /// How many items step 1 deleted first; `None` for another step.
    pub emptied: Option<usize>,
    /// The step's outcome, in the checker's JSON.
    pub search: SearchOutcome,
    /// The rehearsal search's history after the step.
    pub history: HistoryView,
}

/// Why a step returned no answer. Its text is a sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RehearsalError {
    /// The rehearsal's search URL is not one the adapter reads; a test shows it is.
    NotASearch(String),
    /// Step 1 could not empty the table, so nothing was checked.
    Empty(String),
    /// The history could not be read after the step. The step's check, if any, is stored.
    History(String),
}

impl fmt::Display for RehearsalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotASearch(why) => write!(f, "The rehearsal's search is not one: {why}"),
            Self::Empty(why) => write!(
                f,
                "Step 1 could not empty the rehearsal's table, so nothing was checked: {why}"
            ),
            Self::History(why) => write!(
                f,
                "The step ran, but its history could not be read; run it again to see it: {why}"
            ),
        }
    }
}

impl std::error::Error for RehearsalError {}

/// Runs `step` on the calling thread: step 1 empties `store` first; then one check of the
/// rehearsal's search for the step's day, with a clock that reads its `read_at`, through
/// [`checker_lambda::check_one`] and a [`RecordedFetch`]; then the search's history.
///
/// # Errors
///
/// A [`RehearsalError`] when step 1 cannot empty the store, or the history cannot be read after the
/// step. A refused or failed check is not an error: it is the answer's outcome.
pub fn run_step<S: RehearsalStore>(
    store: &mut S,
    step: Step,
) -> Result<StepResponse, RehearsalError> {
    let search = rehearsal_search().map_err(RehearsalError::NotASearch)?;
    let emptied = if step.number() == 1 {
        Some(
            store
                .empty()
                .map_err(|error| RehearsalError::Empty(error.to_string()))?,
        )
    } else {
        None
    };
    let clock = move || step.read_at();
    let result = check_one(
        store,
        &search,
        Ok(RecordedFetch::new(step)),
        step.day(),
        &clock,
    );
    let shown = SearchToShow {
        id: search.id.clone(),
        url: search.url.clone(),
    };
    let history = history_of(&*store, &[shown])
        .map_err(|error| RehearsalError::History(error.to_string()))?;
    Ok(StepResponse {
        step,
        day: step.day(),
        emptied,
        search: SearchOutcome {
            search_url: search.url,
            search_id: search.id,
            result,
            cache: None,
        },
        history,
    })
}

#[cfg(test)]
mod tests;
