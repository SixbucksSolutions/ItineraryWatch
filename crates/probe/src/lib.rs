//! The probe Lambda's logic (E0.2-T04-S01, E0.3-T03-S01): one fixed Celebrity search, read once
//! by the Celebrity adapter, and one fixed Norwegian search, read once by Norwegian's reader, with
//! both outcomes returned together.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An invocation MUST read each search once**, within its adapter's or reader's own limits:
//!   for Celebrity, [`celebrity::CelebrityAdapter`]'s pages, one request after another, at most
//!   [`celebrity::MAX_PAGES`] (D57), which is one request for this search's one page of results;
//!   for Norwegian, one search request and at most 3 sailings requests (D23). There MUST be no
//!   loop, no retry and no redirect followed. Nothing here calls a cruise line a second time, and
//!   the Celebrity half MUST NOT make any request but the adapter's.
//! - **The searches MUST be the fixed US-market ones below** ([`CELEBRITY_SEARCH_URL`] and
//!   [`NORWEGIAN_SEARCH_URL`]). The invocation's payload MUST be ignored, so that no caller can make
//!   the probe read another URL. The market is checked on every read (D33).
//! - **The adapter and the reader are blocking** (D50), so each MUST run inside
//!   `tokio::task::spawn_blocking`, which is also where its HTTP client MUST be built and dropped.
//!   The two lines run at once.
//! - **A line that cannot be read at all MUST be an entry in `errors`, never a panic of the
//!   function**: a search URL its adapter or reader refuses, an HTTP client that cannot be built,
//!   or a read that panics. The other line's outcome still comes back.
//!
//! The response is one JSON object with three keys, `celebrity`, `reports` and `errors`:
//!
//! ```json
//! {
//!   "celebrity": {
//!     "searchUrl": "https://www.celebritycruises.com/cruises?search=...",
//!     "readAt": "2026-11-30T15:54:07Z",
//!     "requests": 1,
//!     "outcome": "read",
//!     "sailings": [ { "cruiseLine": "celebrity", "ship": "Celebrity Eclipse",
//!                     "departure": "2028-01-17", "itinerary": { "...": "..." }, "days": [] } ]
//!   },
//!   "reports": [ { "line": "norwegian", "outcome": "read", "...": "..." } ],
//!   "errors": []
//! }
//! ```
//!
//! - **`celebrity` MUST be [`CelebrityRead`] when the adapter returned**, whether it read the
//!   search or failed. `searchUrl` is the search read; `readAt` is when the read started, in UTC
//!   as `YYYY-MM-DDTHH:MM:SSZ`, the form of a report's `fetchedAt`; `requests` MUST count every
//!   request the adapter made, one that got no response included. `outcome` is then either
//!   `"read"`, with `sailings`, every [`sailing::Sailing`] of the search in the `sailing` crate's
//!   own JSON, or `"failed"`, with `reason`, the D9 [`report::FailureReason`] in its wire
//!   spelling, and `detail`, the failure's sentence:
//!
//!   ```json
//!   { "searchUrl": "https://www.celebritycruises.com/cruises?search=...",
//!     "readAt": "2026-11-30T15:54:07Z", "requests": 1,
//!     "outcome": "failed", "reason": "unreachable", "detail": "..." }
//!   ```
//!
//!   **A failed read MUST be a `failed` outcome, not an entry in `errors`** (D9).
//! - **`celebrity` MUST be `null` when Celebrity could not be read at all**, and Celebrity then
//!   MUST have an entry in `errors`: the adapter refused the search URL
//!   ([`sailing::ReadError::NotASearch`]), the HTTP client could not be built, or the read
//!   panicked.
//! - **`reports` holds Norwegian's [`report::ProbeReport`] only**, in the `report` crate's wire
//!   format, a failed read included. Celebrity MUST NOT have a report.
//! - **`errors` holds a [`LineError`] for each line with no outcome**, Celebrity before Norwegian.
//!   Each line MUST be either in `errors` or in its own place, `celebrity` or `reports`, never
//!   both and never neither.

mod utc;

use std::cell::Cell;
use std::time::SystemTime;

use celebrity::CelebrityAdapter;
use report::{CruiseLine, FailureReason, ProbeReport};
use sailing::{Adapter, Failure, Fetch, FetchError, HttpRequest, HttpResponse, ReadError, Sailing};
use serde::Serialize;

/// The Celebrity search the probe reads: Terry's example search (D24), US market in US dollars,
/// Caribbean cruises of 9 to 11 or 12 and more nights sailing in January 2028. It is the search
/// E0.2-T03-S01 read live (D50). Its dates MUST be moved to a later month before January 2028.
pub const CELEBRITY_SEARCH_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The Norwegian search the probe reads: the same trip as [`CELEBRITY_SEARCH_URL`], Caribbean
/// cruises of 9 to 14 or 15 and more days in January 2028, from
/// `docs/research/norwegian-search.md`. It is the search E0.2-T03-S02 read live (D50), in the US
/// market that the reader states and checks (D33). Its dates MUST be moved to a later month before
/// January 2028.
pub const NORWEGIAN_SEARCH_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// What one invocation of the probe returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResponse {
    /// What the Celebrity adapter returned, or `None`, written as `null`, when Celebrity has an
    /// entry in `errors`.
    pub celebrity: Option<CelebrityRead>,
    /// Norwegian's report, when it was read or its read failed.
    pub reports: Vec<ProbeReport>,
    /// Each line that could not be read at all, and why, Celebrity first.
    pub errors: Vec<LineError>,
}

/// What the Celebrity adapter returned for one read of a search.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CelebrityRead {
    /// The search URL read.
    pub search_url: String,
    /// When the read started, in UTC as `YYYY-MM-DDTHH:MM:SSZ` (whole seconds).
    pub read_at: String,
    /// How many requests the adapter made, one that got no response included.
    pub requests: u32,
    /// The sailings read, or the failure.
    #[serde(flatten)]
    pub outcome: CelebrityOutcome,
}

/// The adapter's answer: every sailing of the search, or a failure with its D9 reason.
///
/// On the wire it is tagged by `outcome`: `"read"` with `sailings`, or `"failed"` with `reason`
/// and `detail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum CelebrityOutcome {
    /// The search was read.
    Read {
        /// Every sailing of the search, in the order the adapter returned them.
        sailings: Vec<Sailing>,
    },
    /// The read failed (D9).
    Failed {
        /// Why, in its wire spelling, such as `unreachable`.
        reason: FailureReason,
        /// One sentence on what was seen, for a person, which holds no secret.
        detail: String,
    },
}

impl CelebrityOutcome {
    /// `"read"` or `"failed"`, as on the wire.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Read { .. } => "read",
            Self::Failed { .. } => "failed",
        }
    }

    /// The failure's reason, or `None` for a read.
    #[must_use]
    pub const fn reason(&self) -> Option<FailureReason> {
        match self {
            Self::Read { .. } => None,
            Self::Failed { reason, .. } => Some(*reason),
        }
    }

    /// The sailings read, or `None` for a failure.
    #[must_use]
    pub fn sailings(&self) -> Option<&[Sailing]> {
        match self {
            Self::Read { sailings } => Some(sailings),
            Self::Failed { .. } => None,
        }
    }
}

/// A line the probe could not read at all, so that it has no outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineError {
    /// The line.
    pub line: CruiseLine,
    /// The search URL it was to read.
    pub search_url: String,
    /// One sentence on why, which starts with a capital and holds no secret.
    pub error: String,
}

impl LineError {
    /// An error for `line`'s read of `search_url`.
    fn new(line: CruiseLine, search_url: &str, error: impl Into<String>) -> Self {
        Self {
            line,
            search_url: search_url.to_owned(),
            error: error.into(),
        }
    }
}

/// Celebrity's outcome: what the adapter returned, or why it could not be asked.
pub type CelebrityResult = Result<CelebrityRead, LineError>;

/// One line's outcome as a report: its report, or why it has none.
pub type LineResult = Result<ProbeReport, LineError>;

/// A [`Fetch`] that counts the requests it passes on, each counted before it is made.
struct Counting<'a> {
    /// The transport each request goes to.
    fetch: &'a dyn Fetch,
    /// The requests passed on so far.
    requests: Cell<u32>,
}

impl Fetch for Counting<'_> {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.requests.set(self.requests.get().saturating_add(1));
        self.fetch.fetch(request)
    }
}

/// Reads `search_url` once with the Celebrity adapter through `fetch`, the HTTP client or why it
/// could not be built, counting the requests it makes. `read_at` is when the read starts.
///
/// # Errors
///
/// A [`LineError`] when the client could not be built or the adapter refuses the search URL; then
/// nothing is fetched.
pub fn read_celebrity<F: Fetch>(
    search_url: &str,
    fetch: Result<F, FetchError>,
    read_at: SystemTime,
) -> CelebrityResult {
    let line = CruiseLine::Celebrity;
    let fetch = fetch.map_err(|error| LineError::new(line, search_url, error.0))?;
    let counting = Counting {
        fetch: &fetch,
        requests: Cell::new(0),
    };
    let outcome = match CelebrityAdapter.read(search_url, &counting) {
        Ok(sailings) => CelebrityOutcome::Read { sailings },
        Err(ReadError::Failed(Failure { reason, detail })) => {
            CelebrityOutcome::Failed { reason, detail }
        }
        Err(ReadError::NotASearch(sentence)) => {
            return Err(LineError::new(line, search_url, sentence));
        }
    };
    Ok(CelebrityRead {
        search_url: search_url.to_owned(),
        read_at: utc::iso8601(read_at),
        requests: counting.requests.get(),
        outcome,
    })
}

/// Reads `search_url` with Norwegian's reader through `fetch`, the HTTP client or why it could not
/// be built.
///
/// # Errors
///
/// A [`LineError`] when the client could not be built or the reader refuses the search URL; then
/// nothing is fetched.
pub fn read_norwegian<F: norwegian::Fetch>(
    search_url: &str,
    fetch: Result<F, norwegian::FetchError>,
    fetched_at: SystemTime,
) -> LineResult {
    let line = CruiseLine::Norwegian;
    let fetch = fetch.map_err(|error| LineError::new(line, search_url, error.0))?;
    norwegian::read(search_url, &fetch, fetched_at)
        .map_err(|error| LineError::new(line, search_url, error.to_string()))
}

/// Runs the two reads at once, each on the blocking pool, and gathers their outcomes. A read that
/// panics becomes a [`LineError`] for its line's fixed search URL.
pub async fn read_both<C, N>(celebrity: C, norwegian: N) -> ProbeResponse
where
    C: FnOnce() -> CelebrityResult + Send + 'static,
    N: FnOnce() -> LineResult + Send + 'static,
{
    let (celebrity, norwegian) = tokio::join!(
        tokio::task::spawn_blocking(celebrity),
        tokio::task::spawn_blocking(norwegian),
    );
    let mut response = ProbeResponse {
        celebrity: None,
        reports: Vec::new(),
        errors: Vec::new(),
    };
    match celebrity {
        Ok(Ok(read)) => response.celebrity = Some(read),
        Ok(Err(error)) => response.errors.push(error),
        Err(error) => response.errors.push(LineError::new(
            CruiseLine::Celebrity,
            CELEBRITY_SEARCH_URL,
            format!("The Celebrity read stopped before the adapter returned: {error}"),
        )),
    }
    match norwegian {
        Ok(Ok(report)) => response.reports.push(report),
        Ok(Err(error)) => response.errors.push(error),
        Err(error) => response.errors.push(LineError::new(
            CruiseLine::Norwegian,
            NORWEGIAN_SEARCH_URL,
            format!("The Norwegian read stopped before it returned a report: {error}"),
        )),
    }
    response
}

/// Reads both fixed searches once, live, each with its line's real transport.
pub async fn read_live() -> ProbeResponse {
    read_both(
        || {
            read_celebrity(
                CELEBRITY_SEARCH_URL,
                celebrity::ReqwestFetch::new(),
                SystemTime::now(),
            )
        },
        || {
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                norwegian::ReqwestFetch::new(),
                SystemTime::now(),
            )
        },
    )
    .await
}

#[cfg(test)]
mod tests;
