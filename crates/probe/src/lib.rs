//! The probe Lambda's logic (E0.2-T04-S01, E0.3-T03-S01, E0.5-T03-S02): one fixed Celebrity search,
//! read once by the Celebrity adapter, and one fixed Norwegian search, read once by the Norwegian
//! adapter, with both outcomes returned together.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **An invocation MUST read each search once**, within its adapter's own limits: for
//!   Celebrity, [`celebrity::CelebrityAdapter`]'s pages, one request after another, at most
//!   [`celebrity::MAX_PAGES`] (D57), which is one request for this search's one page of results;
//!   for Norwegian, [`norwegian::NorwegianAdapter`]'s requests, one after another, at most
//!   [`norwegian::MAX_REQUESTS`] within [`norwegian::DEADLINE`] (D89). There MUST be no loop, no
//!   retry and no redirect followed. Nothing here calls a cruise line a second time, and each half
//!   MUST NOT make any request but its adapter's.
//! - **The searches MUST be the fixed US-market ones below** ([`CELEBRITY_SEARCH_URL`] and
//!   [`NORWEGIAN_SEARCH_URL`]). The invocation's payload MUST be ignored, so that no caller can make
//!   the probe read another URL. The market is checked on every read (D33).
//! - **The adapters are blocking** (D50), so each MUST run inside `tokio::task::spawn_blocking`,
//!   which is also where its HTTP client MUST be built and dropped. The two lines run at once, so
//!   the invocation lasts as long as the slower line, which is Norwegian's [`norwegian::DEADLINE`]
//!   at most. The function's timeout in `infra/` MUST be above it.
//! - **The Norwegian half MUST be read with [`norwegian::NorwegianAdapter::read_with_cache`]**, so
//!   that the answer also carries each response's cache values (D89), which tell two copies of one
//!   URL apart.
//! - **A line that cannot be read at all MUST be an entry in `errors`, never a panic of the
//!   function**: a search URL its adapter refuses, an HTTP client that cannot be built, or a read
//!   that panics. The other line's outcome still comes back.
//!
//! The response is one JSON object with three keys, `celebrity`, `norwegian` and `errors`:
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
//!   "norwegian": {
//!     "searchUrl": "https://www.ncl.com/vacations?destinations=CARIBBEAN&...",
//!     "readAt": "2026-11-30T15:54:07Z",
//!     "requests": 3,
//!     "outcome": "read",
//!     "sailings": [ { "cruiseLine": "norwegian", "ship": "Norwegian Joy",
//!                     "departure": "2028-01-31", "itinerary": { "...": "..." }, "days": [] } ],
//!     "responses": [ { "url": "https://www.ncl.com/api/v2/vacations/search?...",
//!                      "cdnCache": "HIT", "upstreamServiceTime": null } ],
//!     "droppedOutsideMonths": 0
//!   },
//!   "errors": []
//! }
//! ```
//!
//! - **`celebrity` and `norwegian` MUST each be a [`LineRead`] when the line's adapter returned**,
//!   whether it read the search or failed. `searchUrl` is the search read; `readAt` is when the
//!   read started, in UTC as `YYYY-MM-DDTHH:MM:SSZ`; `requests` MUST count every request the
//!   adapter made, one that got no response included. `outcome` is then either `"read"`, with
//!   `sailings`, every [`sailing::Sailing`] of the search in the `sailing` crate's own JSON, days
//!   included, or `"failed"`, with `reason`, the D9 [`report::FailureReason`] in its wire
//!   spelling, and `detail`, the failure's sentence:
//!
//!   ```json
//!   { "searchUrl": "https://www.celebritycruises.com/cruises?search=...",
//!     "readAt": "2026-11-30T15:54:07Z", "requests": 1,
//!     "outcome": "failed", "reason": "unreachable", "detail": "..." }
//!   ```
//!
//!   **A failed read MUST be a `failed` outcome, not an entry in `errors`** (D9).
//! - **Norwegian's read also holds its cache values** (D89), beside the outcome, whether it read
//!   or failed: `responses`, one `{url, cdnCache, upstreamServiceTime}` for each response that
//!   came back, in request order, each value `null` when the response did not carry it; and
//!   `droppedOutsideMonths`, how many distinct sailings were dropped for departing outside the
//!   search's months. Celebrity's read has neither.
//! - **A line's place MUST be `null` when that line could not be read at all**, and the line then
//!   MUST have an entry in `errors`: the adapter refused the search URL
//!   ([`sailing::ReadError::NotASearch`]), the HTTP client could not be built, or the read
//!   panicked.
//! - **`errors` holds a [`LineError`] for each line with no outcome**, Celebrity before Norwegian.
//!   Each line MUST be either in `errors` or in its own place, `celebrity` or `norwegian`, never
//!   both and never neither.

use std::cell::Cell;
use std::time::SystemTime;

use celebrity::CelebrityAdapter;
use norwegian::{Clock, MonotonicClock, NorwegianAdapter};
use report::{CruiseLine, FailureReason};
use sailing::{Adapter, Failure, Fetch, FetchError, HttpRequest, HttpResponse, ReadError, Sailing};
use serde::Serialize;

/// The Celebrity search the probe reads: Terry's example search (D24), US market in US dollars,
/// Caribbean cruises of 9 to 11 or 12 and more nights sailing in January 2028. It is the search
/// E0.2-T03-S01 read live (D50). Its dates MUST be moved to a later month before January 2028.
pub const CELEBRITY_SEARCH_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The Norwegian search the probe reads: the same trip as [`CELEBRITY_SEARCH_URL`], Caribbean
/// cruises of 9 to 14 or 15 and more days in January 2028, from
/// `docs/research/norwegian-search.md`. It is the search E0.2-T03-S02 read live (D50), in the US
/// market that the adapter states and checks (D33). Its dates MUST be moved to a later month
/// before January 2028.
pub const NORWEGIAN_SEARCH_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// What one invocation of the probe returns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResponse {
    /// What the Celebrity adapter returned, or `None`, written as `null`, when Celebrity has an
    /// entry in `errors`.
    pub celebrity: Option<CelebrityRead>,
    /// What the Norwegian adapter returned, or `None`, written as `null`, when Norwegian has an
    /// entry in `errors`.
    pub norwegian: Option<NorwegianRead>,
    /// Each line that could not be read at all, and why, Celebrity first.
    pub errors: Vec<LineError>,
}

/// What one line's adapter returned for one read of a search: the same for every line, with what
/// only some lines report, `extra`, beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRead<E> {
    /// The search URL read.
    pub search_url: String,
    /// When the read started, in UTC as `YYYY-MM-DDTHH:MM:SSZ` (whole seconds).
    pub read_at: String,
    /// How many requests the adapter made, one that got no response included.
    pub requests: u32,
    /// The sailings read, or the failure.
    #[serde(flatten)]
    pub outcome: LineOutcome,
    /// What the line reports beside its outcome, written into the same object.
    #[serde(flatten)]
    pub extra: E,
}

/// What the Celebrity adapter returned: a [`LineRead`] with nothing beside the outcome.
pub type CelebrityRead = LineRead<NoExtra>;

/// What the Norwegian adapter returned: a [`LineRead`] with the read's cache values (D89).
pub type NorwegianRead = LineRead<NorwegianCache>;

/// What a line reports beside its outcome when it has nothing to report: it writes no key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct NoExtra {}

/// What the Norwegian adapter reports beside its outcome (D89), written beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NorwegianCache {
    /// One entry for each response that came back, in request order; a request with no response
    /// has none.
    pub responses: Vec<ResponseCache>,
    /// How many distinct sailings were dropped for departing outside the search's months.
    pub dropped_outside_months: usize,
}

/// One response's cache values (D89), which tell two copies of one URL apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResponseCache {
    /// The request's URL, exactly as sent.
    pub url: String,
    /// The `desc` of the response's `cdn-cache` entry, such as `HIT`, or `None`, written `null`.
    pub cdn_cache: Option<String>,
    /// The response's `x-envoy-upstream-service-time`, as sent, or `None`, written `null`.
    pub upstream_service_time: Option<String>,
}

impl From<norwegian::ResponseCache> for ResponseCache {
    fn from(cache: norwegian::ResponseCache) -> Self {
        Self {
            url: cache.url,
            cdn_cache: cache.cdn_cache,
            upstream_service_time: cache.upstream_service_time,
        }
    }
}

/// An adapter's answer: every sailing of the search, or a failure with its D9 reason.
///
/// On the wire it is tagged by `outcome`: `"read"` with `sailings`, or `"failed"` with `reason`
/// and `detail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum LineOutcome {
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

impl LineOutcome {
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

/// Norwegian's outcome: what the adapter returned, or why it could not be asked.
pub type NorwegianResult = Result<NorwegianRead, LineError>;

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

/// An adapter's result as a line's outcome: its sailings, or its D9 failure; or, for a search URL
/// it refuses, the sentence that says so.
fn outcome_of(result: Result<Vec<Sailing>, ReadError>) -> Result<LineOutcome, String> {
    match result {
        Ok(sailings) => Ok(LineOutcome::Read { sailings }),
        Err(ReadError::Failed(Failure { reason, detail })) => {
            Ok(LineOutcome::Failed { reason, detail })
        }
        Err(ReadError::NotASearch(sentence)) => Err(sentence),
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
    let result = CelebrityAdapter.read(search_url, &counting);
    let outcome =
        outcome_of(result).map_err(|sentence| LineError::new(line, search_url, sentence))?;
    Ok(LineRead {
        search_url: search_url.to_owned(),
        read_at: utc::iso8601(read_at),
        requests: counting.requests.get(),
        outcome,
        extra: NoExtra {},
    })
}

/// Reads `search_url` once with the Norwegian adapter's [`NorwegianAdapter::read_with_cache`]
/// through `fetch`, the HTTP client or why it could not be built, counting the requests it makes.
/// `clock` measures the adapter's deadline; `read_at` is when the read starts.
///
/// # Errors
///
/// A [`LineError`] when the client could not be built or the adapter refuses the search URL; then
/// nothing is fetched.
pub fn read_norwegian<F: Fetch>(
    search_url: &str,
    fetch: Result<F, FetchError>,
    clock: &dyn Clock,
    read_at: SystemTime,
) -> NorwegianResult {
    let line = CruiseLine::Norwegian;
    let fetch = fetch.map_err(|error| LineError::new(line, search_url, error.0))?;
    let counting = Counting {
        fetch: &fetch,
        requests: Cell::new(0),
    };
    let read = NorwegianAdapter.read_with_cache(search_url, &counting, clock);
    let outcome =
        outcome_of(read.result).map_err(|sentence| LineError::new(line, search_url, sentence))?;
    Ok(LineRead {
        search_url: search_url.to_owned(),
        read_at: utc::iso8601(read_at),
        requests: counting.requests.get(),
        outcome,
        extra: NorwegianCache {
            responses: read
                .responses
                .into_iter()
                .map(ResponseCache::from)
                .collect(),
            dropped_outside_months: read.dropped_outside_months,
        },
    })
}

/// Runs the two reads at once, each on the blocking pool, and gathers their outcomes. A read that
/// panics becomes a [`LineError`] for its line's fixed search URL.
pub async fn read_both<C, N>(celebrity: C, norwegian: N) -> ProbeResponse
where
    C: FnOnce() -> CelebrityResult + Send + 'static,
    N: FnOnce() -> NorwegianResult + Send + 'static,
{
    let (celebrity, norwegian) = tokio::join!(
        tokio::task::spawn_blocking(celebrity),
        tokio::task::spawn_blocking(norwegian),
    );
    let mut response = ProbeResponse {
        celebrity: None,
        norwegian: None,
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
        Ok(Ok(read)) => response.norwegian = Some(read),
        Ok(Err(error)) => response.errors.push(error),
        Err(error) => response.errors.push(LineError::new(
            CruiseLine::Norwegian,
            NORWEGIAN_SEARCH_URL,
            format!("The Norwegian read stopped before the adapter returned: {error}"),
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
            let read_at = SystemTime::now();
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                norwegian::ReqwestFetch::new(),
                &MonotonicClock::new(),
                read_at,
            )
        },
    )
    .await
}

#[cfg(test)]
mod tests;
