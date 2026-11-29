//! Norwegian Cruise Line's reader (E0.2-T03-S02): a user's `/vacations` search URL in, the search
//! API's response read into a [`report::ProbeReport`] out.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - [`read`] MUST make one search request, then at most one sailings request for each of the
//!   first 3 itineraries (D23), and no more, with no loop and no retry.
//! - A report MUST be a read only when the response is positively recognised as the search's own
//!   results (D9): JSON with a `total` and `itineraries`, the market checked (D33) and the filters
//!   echoed. Every other response is a failed report with its reason.
//! - The market MUST be checked on every read: the search's response MUST say `x-nclh-country: us`
//!   and price every itinerary in `USD`, and each sailings response MUST say `x-nclh-country: us`.
//!
//! The shape of this crate's public API is shared with the `celebrity` reader, so that the probe
//! drives both the same way.

mod read;
mod search;
mod transport;
mod utc;

use std::time::SystemTime;

pub use transport::ReqwestFetch;

/// A request a reader makes: the `http` crate's type, body as bytes.
pub type HttpRequest = http::Request<Vec<u8>>;

/// A response a reader reads: the `http` crate's type, body as bytes.
pub type HttpResponse = http::Response<Vec<u8>>;

/// Makes exactly one HTTP request: no redirect followed, no retry, no cookie kept, no proxy.
pub trait Fetch {
    /// Makes the one request and returns its whole response.
    ///
    /// # Errors
    ///
    /// A `FetchError` when no response came back: DNS, TLS, a reset or a timeout.
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError>;
}

/// Why no response came back. Its text is for a person, and MUST NOT hold a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchError(pub String);

/// The URL given is not a search this reader can read: another site, another path, a missing or
/// unsupported parameter, another market. It is the caller's mistake, not a failed read, so it is
/// not a `ProbeReport`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchUrlError(String);

impl SearchUrlError {
    /// An error with its one sentence, which starts with a capital and ends with a full stop.
    fn new(sentence: impl Into<String>) -> Self {
        Self(sentence.into())
    }
}

impl std::fmt::Display for SearchUrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SearchUrlError {}

/// The search request this reader makes for a user's search URL, without sending it.
///
/// For `https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc`
/// it is a GET of
/// `https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0`
/// with the Chrome 142 `User-Agent`, `Accept: application/json, text/plain, */*`,
/// `Cookie: ak_country=USA` (D33) and `Cache-Control: no-cache`, and no other header.
///
/// # Errors
///
/// A `SearchUrlError` when `search_url` is not a search this reader can read: another scheme,
/// host, port or path than `https://www.ncl.com/vacations`, a user name or password, a missing,
/// empty or repeated `destinations`, `dates` or `durations`, a parameter other than those three,
/// `sort` and a tracking parameter such as `utm_source` or `gclid` (which is ignored), or a
/// duration other than `1-4`, `5-8`, `9-14` and `15` (D24). A refusal of an unknown parameter
/// names it.
pub fn search_request(search_url: &str) -> Result<HttpRequest, SearchUrlError> {
    search::Search::parse(search_url)?.request()
}

/// Reads one search: makes its requests through `fetch` and reads them into a report. Every
/// response other than one positively recognised as the search's results is a `Failed` report
/// with its reason (D9). `fetched_at` is when the search request is sent; the report's
/// `fetchedAt` is it in UTC as `YYYY-MM-DDTHH:MM:SSZ` (whole seconds).
///
/// # Errors
///
/// A `SearchUrlError` when `search_url` is not a search this reader can read; then nothing is
/// fetched.
pub fn read(
    search_url: &str,
    fetch: &impl Fetch,
    fetched_at: SystemTime,
) -> Result<report::ProbeReport, SearchUrlError> {
    let search = search::Search::parse(search_url)?;
    let request = search.request()?;
    Ok(read::read(search_url, &search, request, fetch, fetched_at))
}
