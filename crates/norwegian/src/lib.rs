//! Norwegian Cruise Line: a user's `/vacations` search URL in, and every sailing of the search,
//! with its days, out, as the common record (D57, D59), through [`NorwegianAdapter`]'s
//! [`sailing::Adapter`] (E0.5-T02-S01); or a failure with its reason (D9). It also holds v0.2's
//! reader, [`read`], which the probe uses until E0.5-T03-S02 moves it to the adapter.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The adapter (D89):
//!
//! - **A read MUST be the search, then, for each itinerary it lists, one sailings call, and one
//!   events call for each of its sailings in the search's months**, one after another, in the
//!   search's order, each events call with the sailing row's own `packageId`. The adapter module
//!   says the order of every request and every check.
//! - **A read MUST make at most [`MAX_REQUESTS`] requests and MUST finish within [`DEADLINE`]**:
//!   before each request, a read that knows it needs more requests, or has less than
//!   [`REQUEST_ALLOWANCE`] of the deadline left, MUST stop and fail `incomplete`. A test MAY give
//!   the read its own [`Clock`].
//! - **A read MUST take what Akamai's cache serves and MUST NOT try to get round it**: no request
//!   MAY carry a cache-busting parameter, or any parameter Norwegian's own site does not send.
//!   [`NorwegianAdapter::read_with_cache`] reports every response's `cdn-cache` and
//!   `x-envoy-upstream-service-time` beside the read, and a failure's detail ends with them.
//! - **A sailing's days MUST come from its events, and MUST match the sailing** (its dates, its
//!   nights and its `sailingEventSequence`), or the read fails `unexpected_shape`. An event the
//!   adapter does not know MUST fail the read rather than be guessed at.
//! - **The market MUST be checked on every response** (D33): `x-nclh-country: us` on the search,
//!   every sailings call and every events call, and `USD` on every itinerary and sailing row. Every
//!   request states it with `Cookie: ak_country=USA`, and sends no other cookie.
//!
//! v0.2's reader (E0.2-T03-S02), kept unchanged until E0.5-T03-S02:
//!
//! - [`read`] MUST make one search request, then at most one sailings request for each of the
//!   first 3 itineraries (D23), and no more, with no loop and no retry.
//! - A report MUST be a read only when the response is positively recognised as the search's own
//!   results (D9): JSON with a `total` and `itineraries`, the market checked (D33) and the filters
//!   echoed. Every other response is a failed report with its reason.
//! - The market MUST be checked on every read: the search's response MUST say `x-nclh-country: us`
//!   and price every itinerary in `USD`, and each sailings response MUST say `x-nclh-country: us`.
//!
//! [`canonical_search`] gives a search's canonical form (E0.5-T01-S02), which the adapter's
//! `Adapter::canonical_search` returns, and which `infra/itinerarywatch_infra/searches.py` mirrors
//! for `cdk synth`. The shared table `fixtures/norwegian/search-urls.json` is run by both, so that
//! the two cannot drift without a test failing.
//!
//! [`ReqwestFetch`] is the real transport for both: it implements [`sailing::Fetch`] for the
//! adapter and this crate's own [`Fetch`] for v0.2's reader.

mod adapter;
mod clock;
mod days;
mod read;
mod search;
mod transport;

use std::time::SystemTime;

pub use adapter::{
    DEADLINE, MAX_REQUESTS, NorwegianAdapter, NorwegianRead, REQUEST_ALLOWANCE, ResponseCache,
};
pub use clock::{Clock, MonotonicClock};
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

/// The search's canonical form: text that two URLs share exactly when they are read as the same
/// search. Nothing is fetched.
///
/// For `https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc`
/// it is `norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14`.
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **It is `norwegian:destinations=<D>&dates=<T>&durations=<U>`, in that order** whatever the
///   URL's order. Its hash is the search's id (E0.4-T02-S02), so **its text for a given search
///   MUST NOT change once ids are stored**: a change splits every stored search's history. The
///   prefix `norwegian:` is this line's alone, so no two lines' searches share a form.
/// - **It is built from the same parse as [`search_request`]**, and refuses exactly the URLs
///   `search_request` refuses, so the two never disagree on what a URL means.
/// - **Each value is the parameter's value as the URL gives it, percent-decoded, then encoded as
///   the search request encodes it**: RFC 3986's unreserved characters and the comma kept, every
///   other byte `%XX` in uppercase. So a value is in the form exactly when the request carries it.
/// - **A value MUST NOT be reordered, split or have its case changed.** Nothing shows that
///   Norwegian reads `durations=15,9-14` and `durations=9-14,15` as the same search, and a history
///   split between two forms of one search is a smaller harm than one merged from two searches.
/// - **It leaves out what does not decide the itineraries**: the tracking parameters the request
///   ignores (`utm_*`, `gclid` and the like), the fragment, the case of the scheme and host, a
///   default port, and the order of the URL's parameters; and the `sort`, which orders the results
///   but cannot change the itineraries of a complete read, since a read of more than one page of
///   them is `incomplete`.
///
/// # Errors
///
/// A `SearchUrlError` exactly when [`search_request`] refuses `search_url`.
pub fn canonical_search(search_url: &str) -> Result<String, SearchUrlError> {
    Ok(search::Search::parse(search_url)?.canonical())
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
