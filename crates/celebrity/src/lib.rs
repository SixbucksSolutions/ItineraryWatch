//! Celebrity Cruises (E0.3-T02-S01): a user's search URL in, and every sailing of the search, with
//! its days, out, as the common record (D57, D59), through [`CelebrityAdapter`]'s
//! [`sailing::Adapter`]; or a failure with its reason (D9). Celebrity's `cruiseSearch` GraphQL
//! query is asked one page after another.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The adapter MUST read every page of a search, one request after another, at most
//!   [`MAX_PAGES`] pages of [`PAGE_SIZE`] cruises** (D57), with no retry and no redirect followed:
//!   `POST https://www.celebritycruises.com/cruises/graph` (D24). A search with more cruises, or a
//!   page with fewer than expected, MUST be a failure, `incomplete`, never a short list.
//! - **Each request MUST carry `Brand: C`**, or the shared endpoint answers with Royal Caribbean's
//!   results, **and the desktop Chrome 142 `User-Agent`**, or Akamai refuses it (D24). It MUST NOT
//!   pretend to be a browser beyond that `User-Agent`, and MUST NOT carry a cookie, `X-Session-Id`
//!   or an `Apollographql-*` header (D33).
//! - **The adapter MUST state the market in the headers Celebrity's own site sends**, `Country`,
//!   `Currency`, `Language` and `Office` (D33, D50), **and MUST check it on every sailing**: the
//!   statement and the check are in one place, the `market` module.
//! - **The adapter MUST send the search URL's `sort` as the site maps it**, so that the order is
//!   the same from page to page, and MUST refuse a `sort` it cannot map before anything is fetched.
//! - **Each sailing's days MUST be read from the sailing's own itinerary**, each day an ordered
//!   list of stops in Celebrity's order (D59), and a day not as the `days` module describes MUST
//!   fail the read as `unexpected_shape`, never be guessed at.
//! - **Every answer other than one positively recognised as the search's results MUST be a
//!   failure** with its reason (D9); a 200 alone is not a read.
//!
//! **The one-request reader, [`read`] and [`search_request`], is no longer used by the probe**,
//! which has run the adapter since E0.3-T03-S01. It is kept, with its request and its report
//! unchanged, until a later cleanup removes it: one request of [`PAGE_SIZE`] cruises with no sort,
//! the market stated by a `currency` GraphQL variable and no header, and the answer read into a
//! [`report::ProbeReport`]. Its response checks are the adapter's, in the `reader` module.
//!
//! The facts about Celebrity's API this crate uses are D24's, from Terry: the endpoint, its method,
//! the `Brand: C` header, the `cruiseSearch` query's `filters` and `pagination`, the `currency`
//! variable of Terry's working request, and each sailing's `stateroomClassPricing` with its
//! `price.currency.code` and `stateroomClass.id`; and `docs/research/celebrity-days.md`'s: each
//! sailing's `itinerary.days`, the cruise's `id` and the ship's `name`, the `sort` and its
//! `CruiseSearchSort` type, how `pagination` and `total` count cruises, and the market headers.
//! The query text is this crate's own.

mod adapter;
mod days;
mod market;
mod reader;
mod search;
mod transport;
mod utc;

use std::time::SystemTime;

use report::{CruiseLine, ProbeMethod, ProbeReport};
use serde_json::{Value, json};

pub use adapter::CelebrityAdapter;
pub use sailing::{Fetch, FetchError, HttpRequest, HttpResponse};
pub use transport::ReqwestFetch;

/// The URL given is not a search this reader can read: another site, another path, no `search=`,
/// a parameter the reader reads with a value it cannot use, another market. It is the caller's
/// mistake, not a failed read, so it is not a [`report::ProbeReport`]; the adapter returns its
/// sentence as [`sailing::ReadError::NotASearch`]. Parameters the reader does
/// not read, such as `utm_source`, are ignored rather than refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchUrlError(String);

impl SearchUrlError {
    /// An error with this sentence, which MUST start with a capital.
    pub(crate) fn new(sentence: impl Into<String>) -> Self {
        Self(sentence.into())
    }
}

impl std::fmt::Display for SearchUrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SearchUrlError {}

/// Celebrity's GraphQL endpoint (D24).
const GRAPH_URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// The desktop Chrome 142 `User-Agent` v0.1's probes sent (D24), which Akamai let through in
/// `docs/research/rust-http-client.md`.
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

/// How many cruises one request asks for: each of the adapter's pages, and the one-request
/// reader's only page, as v0.1's did, which reads a search with more as `incomplete`.
pub const PAGE_SIZE: u32 = 24;

/// The most pages the adapter reads of one search (D57). A search of more than
/// `MAX_PAGES * PAGE_SIZE` cruises is read as `incomplete` after its first page.
pub const MAX_PAGES: u32 = 5;

/// The one-request reader's `cruiseSearch` query: each cruise's itinerary name, code, nights and
/// ship code, and each of its sailings' start date and the currency of its prices, with the total.
///
/// **No sort is sent**, as when the reader was written, before `docs/research/celebrity-days.md`
/// found the sort's shape: the reader reads one page, and a search of more than one page is
/// `incomplete` in any order. The adapter sends one.
fn query() -> String {
    format!(
        "query ItineraryWatchSearch($filters: String, $pagination: CruiseSearchPagination) \
         {{ cruiseSearch(filters: $filters, pagination: $pagination) {{ results {{ total \
         cruises {{ masterSailing {{ itinerary {{ name code sailingNights ship {{ code }} }} }} \
         sailings {{ startDate {} }} }} }} }} }}",
        market::SAILING_FIELDS
    )
}

/// The search request's JSON body for the search's filters.
fn request_body(filters: &str) -> Value {
    let mut variables = json!({
        "filters": filters,
        "pagination": { "count": PAGE_SIZE, "skip": 0 },
    });
    if let Some(variables) = variables.as_object_mut() {
        let (name, value) = market::VARIABLE;
        variables.insert(name.to_owned(), Value::from(value));
    }
    json!({ "query": query(), "variables": variables })
}

/// The request for a search already read.
fn build_request(search: &search::Search) -> HttpRequest {
    let body = request_body(&search.filters).to_string().into_bytes();
    http::Request::builder()
        .method(http::Method::POST)
        .uri(GRAPH_URL)
        .header(http::header::USER_AGENT, BROWSER_USER_AGENT)
        .header(http::header::ACCEPT, "application/json")
        .header(http::header::CONTENT_TYPE, "application/json")
        .header("Brand", "C")
        .header(http::header::CACHE_CONTROL, "no-cache")
        .body(body)
        .unwrap_or_else(|_| unreachable!("The request's method, URL and headers are constants"))
}

/// The search request this reader makes for a user's search URL, without sending it.
///
/// # Errors
///
/// A [`SearchUrlError`] when `search_url` is not a search this reader can read.
pub fn search_request(search_url: &str) -> Result<HttpRequest, SearchUrlError> {
    search::parse(search_url).map(|search| build_request(&search))
}

/// Reads one search: makes its one request through `fetch` and reads its answer into a report.
/// Every answer other than one positively recognised as the search's results is a `Failed` report
/// with its reason (D9). `fetched_at` is when the search request is sent; the report's
/// `fetchedAt` is it in UTC as `YYYY-MM-DDTHH:MM:SSZ` (whole seconds).
///
/// # Errors
///
/// A [`SearchUrlError`] when `search_url` is not a search this reader can read; then nothing is
/// fetched.
pub fn read(
    search_url: &str,
    fetch: &impl Fetch,
    fetched_at: SystemTime,
) -> Result<ProbeReport, SearchUrlError> {
    let search = search::parse(search_url)?;
    let answer = fetch.fetch(build_request(&search));
    let reading = reader::read(&search, GRAPH_URL, answer);
    Ok(ProbeReport {
        line: CruiseLine::Celebrity,
        method: ProbeMethod::PlainFetch,
        search_url: search_url.to_owned(),
        request_url: GRAPH_URL.to_owned(),
        fetched_at: utc::iso8601(fetched_at),
        verdict: reading.verdict,
        http: reading.http,
        detail: reading.detail,
        count: reading.count,
        per_ship: reading.per_ship,
        results: reading.results,
        market: reading.market,
        subrequests: Vec::new(),
        notes: reading.notes,
        browser: None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{BROWSER_USER_AGENT, search_request};

    const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

    #[test]
    fn the_request_is_the_graphql_post() {
        let request = search_request(TERRY).expect("Terry's example is a search");
        assert_eq!(request.method(), http::Method::POST);
        assert_eq!(
            request.uri().to_string(),
            "https://www.celebritycruises.com/cruises/graph"
        );
        let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
        assert_eq!(header("user-agent"), Some(BROWSER_USER_AGENT));
        assert_eq!(header("accept"), Some("application/json"));
        assert_eq!(header("content-type"), Some("application/json"));
        assert_eq!(header("brand"), Some("C"));
        assert_eq!(header("cache-control"), Some("no-cache"));
        assert!(request.headers().get("cookie").is_none());

        let body: Value = serde_json::from_slice(request.body()).expect("The body is JSON");
        assert_eq!(
            body.pointer("/variables/filters").and_then(Value::as_str),
            Some("nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI")
        );
        assert_eq!(
            body.pointer("/variables/pagination/count"),
            Some(&Value::from(24))
        );
        assert_eq!(
            body.pointer("/variables/pagination/skip"),
            Some(&Value::from(0))
        );
        assert_eq!(
            body.pointer("/variables/currency"),
            Some(&Value::from("USD"))
        );
        let query = body
            .pointer("/query")
            .and_then(Value::as_str)
            .unwrap_or_default();
        for field in [
            "cruiseSearch(filters: $filters, pagination: $pagination)",
            "total",
            "sailingNights",
            "ship { code }",
            "startDate",
            "stateroomClassPricing { price { currency { code } } stateroomClass { id } }",
        ] {
            assert!(query.contains(field), "The query asks for {field}");
        }
        assert!(
            !query.contains("amount"),
            "The query asks for no price value"
        );
    }
}
