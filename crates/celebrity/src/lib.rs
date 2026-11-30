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
//! - **A sailing's own itinerary code MUST be its cruise's, and its cruise's nights MUST be its days
//!   less one** (D61), or the read fails as `unexpected_shape`; `adapter.rs` says how.
//! - **Every answer other than one positively recognised as the search's results MUST be a
//!   failure** with its reason (D9); a 200 alone is not a read.
//!
//! The facts about Celebrity's API this crate uses are D24's, from Terry: the endpoint, its method,
//! the `Brand: C` header, the `cruiseSearch` query's `filters` and `pagination`, the `currency`
//! variable of Terry's working request, and each sailing's `stateroomClassPricing` with its
//! `price.currency.code` and `stateroomClass.id`; and `docs/research/celebrity-days.md`'s: each
//! sailing's `itinerary.days`, the cruise's `id` and the ship's `name`, the `sort` and its
//! `CruiseSearchSort` type, how `pagination` and `total` count cruises, and the market headers.
//! The query text is this crate's own.

mod adapter;
mod checks;
mod days;
mod market;
mod search;
mod transport;

pub use adapter::CelebrityAdapter;
pub use sailing::{Fetch, FetchError, HttpRequest, HttpResponse};
pub use transport::ReqwestFetch;

/// The URL given is not a search this adapter can read: another site, another path, no `search=`,
/// a parameter the adapter reads with a value it cannot use, another market. It is the caller's
/// mistake, not a failed read; the adapter returns its sentence as
/// [`sailing::ReadError::NotASearch`]. Parameters the adapter does not read, such as
/// `utm_source`, are ignored rather than refused.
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

/// How many cruises one request asks for: each of the adapter's pages.
pub const PAGE_SIZE: u32 = 24;

/// The most pages the adapter reads of one search (D57). A search of more than
/// `MAX_PAGES * PAGE_SIZE` cruises is read as `incomplete` after its first page.
pub const MAX_PAGES: u32 = 5;
