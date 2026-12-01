//! The rehearsal Lambda function's logic (E0.4-T03-S02, E0.6-T01-S04): one of the rehearsal's four
//! steps, a check of two fixed searches, Celebrity's and then Norwegian's, through
//! [`checker::check_search`] (by way of [`checker_lambda::check_one_reporting`]) from recorded
//! responses, on a simulated UTC day, into the rehearsal's own table, and the searches' history
//! after it.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The function MUST take only `{"step": n}`, `n` a whole number from 1 to 4** ([`StepRequest`]).
//!   Any other payload MUST be refused before the table is touched: an unknown or repeated field, a
//!   missing step, a step of another type (`"2"`, `2.0`, `null`) or out of range (`0`, `5`, `-1`).
//!   The Lambda runtime reads the payload into [`StepRequest`] before the handler runs, so a refusal
//!   is a function error carrying its reason, and nothing is read or written.
//! - **It MUST make no request.** Its [`sailing::Fetch`]es hold no HTTP client. [`RecordedFetch`]
//!   answers Celebrity's one expected request, page 1 of [`REHEARSAL_CELEBRITY_URL`]'s search, with
//!   the step's response from `fixtures/celebrity/rehearsal/`, compiled into the binary, and
//!   refuses any other, such as a second page. [`RecordedNorwegianFetch`] answers Norwegian's three
//!   expected requests, those the adapter makes for [`REHEARSAL_NORWEGIAN_URL`]'s search, in the
//!   adapter's order and once each, with the step's responses from
//!   `fixtures/norwegian/rehearsal/`, and refuses any other. A refused request is a failed read to
//!   the adapter, so it is recorded as a failed check (D9).
//! - **It MUST write the rehearsal's table only**, [`REHEARSAL_TABLE`], fixed here and not read
//!   from configuration, so that the rehearsal's sailings, derived from real ones, never mix with
//!   the history (D66). Its role MAY reach no other table.
//! - **Step 1 MUST first empty the table**, every item ([`RehearsalStore::empty`]), so that the
//!   rehearsal MAY be run again from the start. No other step deletes anything.
//! - **Each step is two checks on its own simulated UTC day**, fixed so that every run shows the
//!   same days and times: step `n` is checked for 2026-12-0`n`, Celebrity's search read at 10:00
//!   UTC that day, the schedule's default time, and Norwegian's 15 minutes later, at 10:15 UTC, as
//!   the checker's schedules are (D91) ([`Step::day`], [`Step::read_at`],
//!   [`Step::norwegian_read_at`]). Later steps are later days.
//!
//! # Steps out of order, or run twice
//!
//! **A step is an ordinary check of each search, so the check routine's own rules decide each**,
//! and every step, refused or not, returns the searches' history as it then stands:
//!
//! - **A step run again on the same table is `already_checked`** for each search: its day has a
//!   check. Nothing is fetched, and nothing is written but each search's item, unchanged. Step 1 is
//!   the exception, as it empties the table first: it is always a new baseline.
//! - **A step whose day has no check, run after a later step that read, is
//!   `not_after_last_success`**, such as step 3 after steps 1, 2 and 4: its day is not after the last
//!   successful check's. Nothing is fetched, and nothing is written but each search's item,
//!   unchanged.
//! - **A step run after an earlier one was skipped is checked against the last successful check**
//!   of each search: step 4 straight after step 2 reports no change on Celebrity, as after step 3,
//!   but Norwegian's one port time changed, since step 3 is the step that changes it and was
//!   skipped; step 3 straight after step 1 adds nothing on Celebrity, as it is a failed read
//!   whatever came before, and shows Norwegian's one port time changed.
//! - **A step run on an empty table, with no step 1 before it, is that table's baseline**, from that
//!   step's responses; Celebrity's step 3, a failed read, is not, and stores its check alone.
//!
//! **The demo is steps 1 to 4 in order**, which show:
//!
//! 1. Both searches' baselines.
//! 2. Celebrity's one sailing changed (a port's time), one new and one removed; Norwegian's
//!    sailing unchanged.
//! 3. Celebrity's failed read (another market), which adds nothing; Norwegian's sailing with one
//!    port's time changed.
//! 4. No change on either (`fixtures/celebrity/rehearsal/README.md`,
//!    `fixtures/norwegian/README.md`).
//!
//! The answer is one JSON object:
//!
//! ```json
//! {
//!   "step": 2,
//!   "day": "2026-12-02",
//!   "emptied": null,
//!   "outcomes": [
//!     { "searchUrl": "...", "searchId": "...", "outcome": "checked",
//!       "check": { "...": "..." }, "changes": [ { "...": "..." } ] },
//!     { "searchUrl": "...", "searchId": "...", "outcome": "checked",
//!       "check": { "...": "..." }, "changes": [],
//!       "responses": [ { "...": "..." } ], "droppedOutsideMonths": 0 }
//!   ],
//!   "history": { "searches": [ { "...": "..." } ], "sailings": [ { "...": "..." } ] }
//! }
//! ```
//!
//! `emptied` is the number of items step 1 deleted, and `null` for another step. `outcomes` holds
//! each search's outcome in the checker's JSON (`checker_lambda::SearchOutcome`), **Celebrity's
//! first and Norwegian's second, the order of `history`'s `searches`**: `checked`,
//! `already_checked`, `not_after_last_success` or `error`; Norwegian's also has `responses` and
//! `droppedOutsideMonths`, as the checker's answer does for a Norwegian read. `history` is the two
//! searches' history in `history_view`'s JSON, the same shape the history function returns.

use std::cell::Cell;
use std::fmt;

use celebrity::CelebrityAdapter;
use checker::search_id;
use checker_lambda::{
    CacheReport, Search, SearchOutcome, SearchResult, SearchStore, check_one_reporting,
};
use history::UtcSeconds;
use history_view::{HistoryView, SearchToShow, history_of};
use norwegian::NorwegianAdapter;
use sailing::{Adapter, Date, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use store::{DynamoStore, StoreError};

mod norwegian_fetch;

pub use norwegian_fetch::RecordedNorwegianFetch;

/// The rehearsal's table, the only one it writes (D66).
pub const REHEARSAL_TABLE: &str = "itinerarywatch-rehearsal";

/// The rehearsal's Celebrity search: Terry's Jan 2028 Caribbean search (D2), the search the
/// recorded response was read for (`fixtures/celebrity/README.md`).
///
/// A watch fixed in code (E0.6-T02-S01's notifier decides one for the rehearsal) holds this URL and
/// [`REHEARSAL_NORWEGIAN_URL`], which the checker's rules match to the rehearsal's searches by id.
pub const REHEARSAL_CELEBRITY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The rehearsal's Norwegian search: the filters of the recorded search of 2026-11-30, a Jan 2028
/// Caribbean search of 15 days and over, and 9 to 14 days (D2, `fixtures/norwegian/README.md`),
/// with no `sort`, which Norwegian's canonical form leaves out.
///
/// It is in the form the adapter and `infra/` accept, and the notifier's rehearsal watch holds it
/// beside [`REHEARSAL_CELEBRITY_URL`].
pub const REHEARSAL_NORWEGIAN_URL: &str =
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

/// The rehearsal's two search URLs, Celebrity's first and Norwegian's second: the order of each
/// step's checks, of the answer's `outcomes` and of its history's `searches`.
pub const REHEARSAL_URLS: [&str; 2] = [REHEARSAL_CELEBRITY_URL, REHEARSAL_NORWEGIAN_URL];

/// The one URL the recorded Celebrity response came from, which the adapter's request MUST name.
const RECORDED_URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// The rehearsal Celebrity search's filters, as the adapter sends them.
const RECORDED_FILTERS: &str = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// Each step's Celebrity response, step 1 first, compiled into the binary.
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

/// 10:00 UTC, the schedule's default time (D66), when each step's Celebrity read is made.
const READ_AT_SECONDS_IN_DAY: i64 = 36_000;

/// 15 minutes, the gap between one configured search's slot and the next (D91).
const SEARCH_GAP_SECONDS: i64 = 900;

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

    /// When the step's Celebrity read is made: 10:00 UTC on its day.
    #[must_use]
    pub fn read_at(self) -> UtcSeconds {
        UtcSeconds(FIRST_DAY_SECONDS + i64::from(self.0 - 1) * DAY_SECONDS + READ_AT_SECONDS_IN_DAY)
    }

    /// When the step's Norwegian read is made: 10:15 UTC on its day, a search's gap after
    /// Celebrity's, as the checker's schedules are (D91).
    #[must_use]
    pub fn norwegian_read_at(self) -> UtcSeconds {
        UtcSeconds(self.read_at().0 + SEARCH_GAP_SECONDS)
    }

    /// The step's recorded Celebrity response, from `fixtures/celebrity/rehearsal/`.
    #[must_use]
    pub fn response(self) -> &'static [u8] {
        RESPONSES[usize::from(self.0 - 1)]
    }

    /// The step's three Norwegian responses, in the order the adapter asks for them: the search,
    /// Joy's sailings and Joy's events, from `fixtures/norwegian/rehearsal/`.
    #[must_use]
    pub fn norwegian_responses(self) -> [&'static [u8]; 3] {
        norwegian_fetch::recordings(self).map(|recording| recording.body)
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

/// A search of `adapter`'s line at `url`, with its id, as the checker configures a search.
fn configured(adapter: &dyn Adapter, url: &str) -> Result<Search, String> {
    let canonical = adapter.canonical_search(url).map_err(|error| match error {
        ReadError::NotASearch(sentence) => sentence,
        ReadError::Failed(failure) => failure.detail,
    })?;
    Ok(Search {
        url: url.to_owned(),
        id: search_id(&canonical),
        cruise_line: adapter.cruise_line(),
    })
}

/// The rehearsal's Celebrity search, with its id, as the checker configures a search.
///
/// # Errors
///
/// The adapter's sentence, were it ever to refuse [`REHEARSAL_CELEBRITY_URL`]; a test shows it
/// does not.
pub fn rehearsal_celebrity_search() -> Result<Search, String> {
    configured(&CelebrityAdapter, REHEARSAL_CELEBRITY_URL)
}

/// The rehearsal's Norwegian search, with its id, as the checker configures a search.
///
/// # Errors
///
/// The adapter's sentence, were it ever to refuse [`REHEARSAL_NORWEGIAN_URL`]; a test shows it
/// does not.
pub fn rehearsal_norwegian_search() -> Result<Search, String> {
    configured(&NorwegianAdapter, REHEARSAL_NORWEGIAN_URL)
}

/// A [`Fetch`] that never reaches the network: it answers one request, page 1 of the rehearsal's
/// Celebrity search, with a step's recorded response, and refuses every other.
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
/// for page 1 of the rehearsal's Celebrity search. Its error says what differs.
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
    /// The step's outcomes, in the checker's JSON: Celebrity's search first and Norwegian's second,
    /// the order of the history's `searches`.
    pub outcomes: Vec<SearchOutcome>,
    /// The rehearsal searches' history after the step.
    pub history: HistoryView,
}

/// Why a step returned no answer. Its text is a sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RehearsalError {
    /// A rehearsal search URL is not one its adapter reads; a test shows each is.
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

/// Runs `step` on the calling thread: step 1 empties `store` first; then one check of each
/// rehearsal search for the step's day, Celebrity's read at [`Step::read_at`] through a
/// [`RecordedFetch`], then Norwegian's read at [`Step::norwegian_read_at`] through a
/// [`RecordedNorwegianFetch`], each through [`checker_lambda::check_one_reporting`] with a clock
/// that reads its time; then the searches' history.
///
/// # Errors
///
/// A [`RehearsalError`] when step 1 cannot empty the store, or the history cannot be read after the
/// step. A refused or failed check is not an error: it is an answer's outcome.
pub fn run_step<S: RehearsalStore>(
    store: &mut S,
    step: Step,
) -> Result<StepResponse, RehearsalError> {
    let celebrity = rehearsal_celebrity_search().map_err(RehearsalError::NotASearch)?;
    let norwegian = rehearsal_norwegian_search().map_err(RehearsalError::NotASearch)?;
    let emptied = if step.number() == 1 {
        Some(
            store
                .empty()
                .map_err(|error| RehearsalError::Empty(error.to_string()))?,
        )
    } else {
        None
    };
    let celebrity_clock = move || step.read_at();
    let (result, cache) = check_one_reporting(
        store,
        &celebrity,
        Ok(RecordedFetch::new(step)),
        step.day(),
        &celebrity_clock,
    );
    let celebrity_outcome = outcome(&celebrity, result, cache);
    let norwegian_clock = move || step.norwegian_read_at();
    let (result, cache) = check_one_reporting(
        store,
        &norwegian,
        Ok(RecordedNorwegianFetch::new(step)),
        step.day(),
        &norwegian_clock,
    );
    let norwegian_outcome = outcome(&norwegian, result, cache);
    let shown = [&celebrity, &norwegian].map(|search| SearchToShow {
        id: search.id.clone(),
        url: search.url.clone(),
    });
    let history =
        history_of(&*store, &shown).map_err(|error| RehearsalError::History(error.to_string()))?;
    Ok(StepResponse {
        step,
        day: step.day(),
        emptied,
        outcomes: vec![celebrity_outcome, norwegian_outcome],
        history,
    })
}

/// A search's outcome in the checker's JSON.
fn outcome(search: &Search, result: SearchResult, cache: Option<CacheReport>) -> SearchOutcome {
    SearchOutcome {
        search_url: search.url.clone(),
        search_id: search.id.clone(),
        result,
        cache,
    }
}

#[cfg(test)]
mod tests;
