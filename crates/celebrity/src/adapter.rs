//! The Celebrity adapter (E0.3-T02-S01): a search URL in, one request per page of Celebrity's
//! `cruiseSearch` query out, and every sailing of the search, with its days, read into the common
//! record (D57, D59), or a failure with its reason (D9).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The pages MUST be requested one after another**, page 1 first (`skip: 0`), then page `n + 1`
//!   (`skip: 24 * n`) while fewer than `total` cruises are held. **No page MAY be requested once
//!   `total` cruises are held, nor past [`MAX_PAGES`]**, and a page 1 whose `total` is over
//!   [`MAX_PAGES`] × [`PAGE_SIZE`] MUST end the read as `incomplete` with no further request.
//! - **Every page but the last MUST hold exactly [`PAGE_SIZE`] cruises, and the last exactly what
//!   is left of `total`.** A page with fewer is `incomplete`, and so is a later page with no cruises,
//!   whatever its `total`, since Celebrity answers a page past the end of a search with `total` 0
//!   and no cruises, as it would if the search shrank between two pages. A page with more, or a
//!   later page with cruises whose `total` is not page 1's, is `unexpected_shape`. A page 1 with no
//!   cruises is `empty_unconfirmed`, whatever its `total`: nothing shows what Celebrity answers for
//!   a search with no results (`docs/research/celebrity-days.md`).
//! - **Every page MUST pass every check, in this order**, and the first that fails ends the read:
//!   no response; the response's status, body and GraphQL `errors`; the shape, ids, codes, names,
//!   dates and `itinerary.days`, and each sailing's own `itinerary.code`; an empty later page; the
//!   page's `total` and its count; an empty page 1; a ship that is not Celebrity's or a sailing
//!   outside the search's `nights:` or `startDate:` filter; the market, on every sailing; each
//!   sailing's days; each sailing's own itinerary code against its cruise's; each sailing's
//!   cruise's `sailingNights` against the sailing's number of days less one; the same ship and
//!   departure date twice in the read; a page with fewer cruises than expected; and last, on page
//!   1, a `total` over [`MAX_PAGES`] × [`PAGE_SIZE`].
//!   **A failure MUST NOT be a short or empty list.**
//! - **A sailing's own `itinerary.code` MUST equal its cruise's `masterSailing.itinerary.code`**,
//!   and **its cruise's `masterSailing.itinerary.sailingNights` MUST equal the number of entries
//!   of the sailing's own `itinerary.days`, less one** (D61). A sailing has no nights of its own in
//!   the response (`docs/research/celebrity-days.md`), so the cruise's are the ones compared. A day
//!   with several stops (D59) is one entry, so counts as one day. A sailing that fails either
//!   check ends the read as `unexpected_shape`, since the response then holds a sailing that is
//!   not the cruise's, or days that are not its nights.
//! - **The request MUST NOT carry a cookie, `X-Session-Id` or any `Apollographql-*` header** (D33):
//!   the first carries another session's identity, and the others pose as the site's own client.

use std::collections::HashSet;

use sailing::{
    Adapter, CruiseLine, Date, Failure, FailureReason, Fetch, HttpRequest, Itinerary, ReadError,
    Sailing, SailingKey,
};
use serde_json::{Value, json};

use crate::checks::{self, Cruise, another_market, not_the_search};
use crate::days::read_days;
use crate::search::{self, Search, shorten};
use crate::{BROWSER_USER_AGENT, GRAPH_URL, MAX_PAGES, PAGE_SIZE, market};

/// The Celebrity adapter: every sailing of one Celebrity search, with its days, through
/// [`sailing::Adapter`].
///
/// # The canonical form
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// **A search's canonical form ([`Adapter::canonical_search`]) is
/// `celebrity:country=USA&currency=USD&search=` followed by the search's filters**, such as this,
/// for Terry's search (D2):
///
/// ```text
/// celebrity:country=USA&currency=USD&search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI
/// ```
///
/// Its hash is the search's id (E0.4-T02-S02), so **its text for a given
/// search MUST NOT change once ids are stored**: a change splits every stored search's history.
///
/// - **It is built from the same parse as [`Adapter::read`]**, and refuses exactly the URLs `read`
///   refuses, a `sort` it cannot map among them, so the two never disagree on what a URL means.
/// - **It holds exactly what decides which sailings a complete read returns**: the filters as the
///   adapter sends them to `cruiseSearch`, the `search=` value after percent-decoding, byte for
///   byte; and the market the request states, which is always the US market in US dollars, since
///   the adapter refuses any other and reads an absent `country` or `currency` as it (D33, D50,
///   D61).
/// - **The filters MUST NOT be reordered, deduplicated or otherwise rewritten.** Nothing shows that
///   Celebrity reads `nights:10|visiting:CARI` and `visiting:CARI|nights:10` as the same search,
///   and a history split between two forms of one search is a smaller harm than one merged from
///   two searches.
/// - **It leaves out what does not decide the sailings**: every parameter the adapter ignores
///   (`utm_*`, `gclid` and the like), the fragment, the case of the scheme and host, a default
///   port, and the order of the URL's parameters, none of which reach the request; and the `sort`,
///   which orders the pages but cannot change the sailings of a complete read, since a read that
///   cannot hold every page fails `incomplete`.
/// - **The filters come last**, after a fixed prefix, so that whatever bytes they hold, two
///   searches never share a form.
#[derive(Clone, Copy, Debug, Default)]
pub struct CelebrityAdapter;

impl Adapter for CelebrityAdapter {
    fn cruise_line(&self) -> CruiseLine {
        CruiseLine::Celebrity
    }

    fn read(&self, search_url: &str, fetch: &dyn Fetch) -> Result<Vec<Sailing>, ReadError> {
        let not_a_search = |error: crate::SearchUrlError| ReadError::NotASearch(error.to_string());
        let search = search::parse(search_url).map_err(not_a_search)?;
        let sort = search::sort_variable(search.sort.as_deref()).map_err(not_a_search)?;
        read_pages(&search, &sort, fetch).map_err(ReadError::Failed)
    }

    fn canonical_search(&self, search_url: &str) -> Result<String, ReadError> {
        search::canonical(search_url).map_err(|error| ReadError::NotASearch(error.to_string()))
    }
}

/// The adapter's `cruiseSearch` query: each cruise's id, itinerary name, code, nights and ship,
/// and each of its sailings' id, start date, own itinerary code and days, and the currency of its
/// prices. No price value is asked for. The sailing's own code is asked for only to be checked
/// against its cruise's.
fn query() -> String {
    format!(
        "query ItineraryWatchSearch($filters: String, $sort: CruiseSearchSort, \
         $pagination: CruiseSearchPagination) {{ cruiseSearch(filters: $filters, sort: $sort, \
         pagination: $pagination) {{ results {{ total cruises {{ id masterSailing {{ itinerary {{ \
         name code sailingNights ship {{ code name }} }} }} sailings {{ id startDate itinerary {{ \
         code days {{ number type ports {{ activity arrivalTime departureTime port {{ code name \
         region }} }} }} }} {} }} }} }} }} }}",
        market::SAILING_FIELDS
    )
}

/// The request for page `index`, counting from 0, of a search already read, with its sort.
fn page_request(search: &Search, sort: &Value, index: u32) -> HttpRequest {
    let body = json!({
        "query": query(),
        "variables": {
            "filters": search.filters,
            "sort": sort,
            "pagination": { "count": PAGE_SIZE, "skip": PAGE_SIZE * index },
        },
    });
    let mut request = http::Request::builder()
        .method(http::Method::POST)
        .uri(GRAPH_URL)
        .header(http::header::USER_AGENT, BROWSER_USER_AGENT)
        .header(http::header::ACCEPT, "application/json")
        .header(http::header::CONTENT_TYPE, "application/json")
        .header("Brand", "C");
    for (name, value) in market::HEADERS {
        request = request.header(name, value);
    }
    request
        .header(http::header::CACHE_CONTROL, "no-cache")
        .body(body.to_string().into_bytes())
        .unwrap_or_else(|_| unreachable!("The request's method, URL and headers are constants"))
}

/// A failure with its reason and detail.
fn failed(reason: FailureReason, detail: String) -> Failure {
    Failure { reason, detail }
}

/// Reads every page of a search, one after another, into its sailings.
fn read_pages(search: &Search, sort: &Value, fetch: &dyn Fetch) -> Result<Vec<Sailing>, Failure> {
    let page_size = u64::from(PAGE_SIZE);
    let most = page_size * u64::from(MAX_PAGES);
    let mut sailings: Vec<Sailing> = Vec::new();
    let mut seen: HashSet<SailingKey> = HashSet::new();
    let mut total = None;
    let mut held: u64 = 0;
    for index in 0..MAX_PAGES {
        let page = index + 1;
        let response = fetch
            .fetch(page_request(search, sort, index))
            .map_err(|error| failed(FailureReason::Unreachable, checks::no_response(&error)))?;
        let body = checks::json_body(GRAPH_URL, &response)
            .map_err(|(reason, detail)| failed(reason, detail))?;
        let (page_total, cruises, extras) = read_page(&body, page)
            .map_err(|detail| failed(FailureReason::UnexpectedShape, detail))?;

        let count = cruises.len() as u64;
        let total = *total.get_or_insert(page_total);
        if page > 1 && count == 0 {
            return Err(failed(
                FailureReason::Incomplete,
                format!(
                    "Page {page} holds no cruises, with a total of {page_total}, after {held} of page 1's total of {total}."
                ),
            ));
        }
        if page_total != total {
            return Err(failed(
                FailureReason::UnexpectedShape,
                format!("Page {page}'s total is {page_total} cruises, and page 1's was {total}."),
            ));
        }
        let left = total - held;
        let expected = left.min(page_size);
        if count > page_size || count > left {
            return Err(failed(
                FailureReason::UnexpectedShape,
                format!(
                    "Page {page} holds {count} cruises, more than the {expected} asked for or left of Celebrity's total of {total}."
                ),
            ));
        }
        if page == 1 && count == 0 {
            return Err(failed(
                FailureReason::EmptyUnconfirmed,
                format!(
                    "The first page holds no cruises and a total of {total}, and nothing in it says the site itself found none (D9)."
                ),
            ));
        }
        if let Some(detail) = not_the_search(search, &cruises) {
            return Err(failed(FailureReason::FiltersNotEchoed, detail));
        }
        let on_page = cruises.iter().map(|cruise| cruise.sailings.len()).sum();
        if let Some(detail) = another_market(&cruises, on_page, &mut None) {
            return Err(failed(FailureReason::OtherMarket, detail));
        }
        let records =
            records(&extras).map_err(|detail| failed(FailureReason::UnexpectedShape, detail))?;
        for record in records {
            if !seen.insert(record.key()) {
                return Err(failed(
                    FailureReason::UnexpectedShape,
                    format!(
                        "{}'s sailing of {} is listed twice in the search's results.",
                        shorten(&record.ship, 60),
                        record.departure
                    ),
                ));
            }
            sailings.push(record);
        }
        held += count;
        if count < expected {
            return Err(failed(
                FailureReason::Incomplete,
                format!(
                    "Page {page} holds {count} cruises, and {expected} were expected of Celebrity's total of {total}."
                ),
            ));
        }
        if total > most {
            return Err(failed(
                FailureReason::Incomplete,
                format!(
                    "Celebrity's total is {total} cruises, more than the {most} that {MAX_PAGES} pages of {PAGE_SIZE} hold."
                ),
            ));
        }
        if held == total {
            return Ok(sailings);
        }
    }
    // Unreachable while each page holds what it is expected to and `total` is at most `most`;
    // kept so that no path returns a short list.
    Err(failed(
        FailureReason::Incomplete,
        format!("The read held {held} cruises after {MAX_PAGES} pages."),
    ))
}

/// What a cruise of a page holds beyond its [`Cruise`].
struct CruiseExtra<'a> {
    /// The ship's name, such as "Celebrity Eclipse".
    ship: &'a str,
    /// The itinerary's code and name.
    itinerary: Itinerary,
    /// The itinerary's `sailingNights`.
    nights: u64,
    /// The cruise's sailings, in the response's order.
    sailings: Vec<SailingExtra<'a>>,
}

/// What a sailing of a page holds beyond its [`Sailing`](crate::checks::Sailing).
struct SailingExtra<'a> {
    /// The sailing's id, such as `EC12D059_2028-01-17`.
    id: &'a str,
    /// The departure date, its `startDate`.
    departure: Date,
    /// Its own `itinerary.code`, such as `EC12D059`.
    itinerary_code: &'a str,
    /// Its own `itinerary.days`, unread.
    days: &'a [Value],
}

/// A page's `total`, its cruises as the shared checks read them, and what the adapter reads
/// beyond that, or a sentence on what is not as asked for.
fn read_page(body: &Value, page: u32) -> Result<(u64, Vec<Cruise>, Vec<CruiseExtra<'_>>), String> {
    let (total, listed) = checks::results(body)?;
    let mut cruises = Vec::with_capacity(listed.len());
    let mut extras = Vec::with_capacity(listed.len());
    for (index, cruise) in listed.iter().enumerate() {
        let in_place = |what: String| format!("Cruise {} of page {page} {what}", index + 1);
        let read = checks::read_cruise(cruise).map_err(in_place)?;
        extras.push(read_extra(cruise, &read).map_err(|what| in_place(what.to_owned()))?);
        cruises.push(read);
    }
    Ok((total, cruises, extras))
}

/// A non-empty string at `pointer`.
fn text<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// What the adapter reads of a cruise beyond `read`, or what about it is not as asked for, as the
/// end of a sentence.
fn read_extra<'a>(cruise: &'a Value, read: &Cruise) -> Result<CruiseExtra<'a>, &'static str> {
    text(cruise, "/id").ok_or("has no `id`.")?;
    let ship = text(cruise, "/masterSailing/itinerary/ship/name").ok_or("has no ship name.")?;
    let title = text(cruise, "/masterSailing/itinerary/name").ok_or("has no itinerary name.")?;
    if read.itinerary_code.is_empty() {
        return Err("has an empty itinerary code.");
    }
    let listed = cruise
        .get("sailings")
        .and_then(Value::as_array)
        .ok_or("has no list of `sailings`.")?;
    let sailings = listed
        .iter()
        .zip(&read.sailings)
        .map(|(sailing, read)| {
            let id = text(sailing, "/id").ok_or("has a sailing with no `id`.")?;
            let departure = read
                .start_date
                .parse()
                .map_err(|_| "has a sailing whose `startDate` is not a real date.")?;
            let itinerary_code = text(sailing, "/itinerary/code")
                .ok_or("has a sailing with no `itinerary.code`.")?;
            let days = sailing
                .pointer("/itinerary/days")
                .and_then(Value::as_array)
                .ok_or("has a sailing with no list of `itinerary.days`.")?;
            Ok(SailingExtra {
                id,
                departure,
                itinerary_code,
                days,
            })
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    Ok(CruiseExtra {
        ship,
        itinerary: Itinerary {
            code: read.itinerary_code.clone(),
            title: title.to_owned(),
        },
        nights: read.nights,
        sailings,
    })
}

/// One record per sailing of a page, in the response's order, or a sentence on the first day that
/// is not as described in the `days` module, or on the first sailing whose own itinerary code is
/// not its cruise's, or whose cruise's nights are not its days less one. Each sailing's days are
/// read first, then its code, then its nights.
fn records(cruises: &[CruiseExtra<'_>]) -> Result<Vec<Sailing>, String> {
    let mut records = Vec::new();
    for cruise in cruises {
        for sailing in &cruise.sailings {
            let days = read_days(sailing.id, sailing.departure, sailing.days)?;
            let whose = || {
                format!(
                    "{}'s sailing of {}",
                    shorten(cruise.ship, 60),
                    sailing.departure
                )
            };
            if sailing.itinerary_code != cruise.itinerary.code {
                return Err(format!(
                    "{} has its own itinerary code {}, and its cruise's is {}.",
                    whose(),
                    shorten(sailing.itinerary_code, 40),
                    shorten(&cruise.itinerary.code, 40)
                ));
            }
            // `read_days` fails on no days, so `days` is never empty.
            if days.len() as u64 != cruise.nights.saturating_add(1) {
                return Err(format!(
                    "{} lists {} days, and its cruise's {} nights are not its days less one.",
                    whose(),
                    days.len(),
                    cruise.nights
                ));
            }
            records.push(Sailing {
                cruise_line: CruiseLine::Celebrity,
                ship: cruise.ship.to_owned(),
                departure: sailing.departure,
                itinerary: cruise.itinerary.clone(),
                days,
            });
        }
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{page_request, query};
    use crate::{BROWSER_USER_AGENT, search};

    const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

    #[test]
    fn the_query_asks_for_the_contracts_fields() {
        let query = query();
        for part in [
            "$sort: CruiseSearchSort",
            "$pagination: CruiseSearchPagination",
            "cruiseSearch(filters: $filters, sort: $sort, pagination: $pagination) { results { total cruises { id masterSailing { itinerary { name code sailingNights ship { code name } } } sailings { id startDate itinerary { code days { number type ports { activity arrivalTime departureTime port { code name region } } } } stateroomClassPricing { price { currency { code } } stateroomClass { id } } } } } } }",
        ] {
            assert!(query.contains(part), "The query holds {part}");
        }
        assert_eq!(query.matches('{').count(), query.matches('}').count());
        assert!(!query.contains("amount"));
    }

    #[test]
    fn each_page_states_the_market_in_headers_and_skips_by_pages() {
        let search = search::parse(TERRY).expect("Terry's example is a search");
        let sort = search::sort_variable(search.sort.as_deref()).expect("Its sort maps");
        let request = page_request(&search, &sort, 2);
        let names: Vec<&str> = request
            .headers()
            .keys()
            .map(http::HeaderName::as_str)
            .collect();
        assert_eq!(
            names,
            [
                "user-agent",
                "accept",
                "content-type",
                "brand",
                "country",
                "currency",
                "language",
                "office",
                "cache-control"
            ]
        );
        let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
        assert_eq!(header("user-agent"), Some(BROWSER_USER_AGENT));
        assert_eq!(header("country"), Some("USA"));
        assert_eq!(header("currency"), Some("USD"));
        assert_eq!(header("language"), Some("en"));
        assert_eq!(header("office"), Some("MIA"));
        let body: Value = serde_json::from_slice(request.body()).expect("The body is JSON");
        assert_eq!(
            body.get("variables"),
            Some(&json!({
                "filters": "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
                "sort": {"by": "NIGHTS", "order": "DESC"},
                "pagination": {"count": 24, "skip": 48},
            }))
        );
    }
}
