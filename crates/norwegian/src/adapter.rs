//! The Norwegian adapter (E0.5-T02-S01): a `/vacations` search URL in, the search, each
//! itinerary's sailings call and each sailing's events call out, one after another, and every
//! sailing of the search, with its days, read into the common record (D57, D59, D89), or a failure
//! with its reason (D9).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The requests MUST be made one after another, in this order**: the search; then, for each
//!   itinerary in the search's order, its sailings call, then the events call of each of its
//!   sailings in the search's months, in the order each `sailId` first appears. Each is a GET with
//!   v0.2's headers exactly and no body, and **no request MAY carry a cache-busting parameter** or
//!   any parameter Norwegian's own site does not send (D89).
//! - **A read MUST make at most [`MAX_REQUESTS`] requests.** Before each request, a read that
//!   already knows it needs more MUST stop and fail `incomplete`: after the search it knows of
//!   `1 + 2 × itineraries`, and after each sailings call, the requests made, plus that
//!   itinerary's events calls, plus `2 ×` the itineraries still to go.
//! - **A read MUST finish within [`DEADLINE`].** The clock is read once at the start, and before
//!   each request, if what is left of the deadline is less than [`REQUEST_ALLOWANCE`], the read
//!   MUST stop and fail `incomplete`.
//! - **A failing read MUST make no further request**, and MUST NOT return a short or empty list.
//!   An empty list MAY be returned only when the site said the search has no results (D9).
//! - **The market MUST be checked on every response** (D33): `x-nclh-country: us` on the search,
//!   every sailings and every events response, and `USD` on every itinerary and sailing row.
//! - **Every response's `cdn-cache` and `x-envoy-upstream-service-time` MUST be reported** with the
//!   read (D89), and a failure's detail MUST end with them, request by request, when any response
//!   came back.
//!
//! The checks of each response, in the order they run:
//!
//! - **Every response**: no response is `unreachable`; then v0.2's recognition: a refusal, a
//!   maintenance page, another status, or a 200 that is not JSON.
//! - **The search**: v0.2's shape (`total`, `itineraries`, each with a `code` and a ship), then each
//!   itinerary's `code` (ASCII letters and digits), `packageId`, `ship.title`, `title` and
//!   `duration.days`; the market; the filters echoed; more itineraries than `total`; `total` over
//!   [`LIMIT`](crate::search::LIMIT) or more than held; the search's months; each itinerary's
//!   duration against the search's `durations`.
//! - **A sailings response**: its shape, row by row; the market; its `itineraryCode`; no rows; the
//!   rows of each `sailId` agreeing; then the sailings outside the search's months are dropped, an
//!   itinerary left with none fails, and each sailing kept MUST have its itinerary's nights. A
//!   sailing dropped is not the search's, so its nights MUST NOT fail the read.
//! - **Before each events call**: the same ship and departure date twice in the read fails it,
//!   before the call is made.
//! - **An events response**: its shape; the market; its `itineraryCode` and `packageId`; no events;
//!   then the days, and their match with the sailing, as the `days` module describes.

use std::collections::HashSet;
use std::time::Duration;

use sailing::{
    Adapter, CruiseLine, Date, FailureReason, Fetch, HttpRequest, HttpResponse, Itinerary,
    ReadError, Sailing,
};
use serde_json::Value;

use crate::clock::{Clock, MonotonicClock};
use crate::days::{self, Expected, date_time, shorten};
use crate::response::{
    COUNTRY, CURRENCY, Failure, Listing, cache_status, check_echo, check_market, header,
    no_response, parse_listing, plural, recognise,
};
use crate::search::{LIMIT, Search, events_request};

/// The most requests one read MAY make (D89): the search, and a sailings call and an events call
/// for each of at most 24 itineraries.
pub const MAX_REQUESTS: usize = 49;

/// The time one read MUST finish within (D89), 780 seconds, so that it never outlasts Lambda's 900
/// seconds.
// Written in minutes because pedantic clippy refuses `from_secs(780)`: 13 minutes is 780 seconds.
pub const DEADLINE: Duration = Duration::from_mins(13);

/// The most one request can take: reqwest's two 15-second windows, one for the headers and one for
/// the body (E0.4-T01-S02). A request MUST NOT start with less than this left of [`DEADLINE`].
pub const REQUEST_ALLOWANCE: Duration = Duration::from_secs(30);

/// One of a search's months: its year, and its month from 1 to 12.
type Month = (u16, u8);

/// The month abbreviations of a search's `dates`, as Norwegian writes them, January first.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The Norwegian adapter: every sailing of one Norwegian search, with its days, through
/// [`sailing::Adapter`].
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **[`Adapter::read`] MUST be exactly [`NorwegianAdapter::read_with_cache`]'s `result`**, with
///   the real [`MonotonicClock`].
/// - **[`Adapter::canonical_search`] MUST be exactly [`crate::canonical_search`]**, which says what
///   the form holds, and refuses exactly the URLs [`Adapter::read`] refuses, as
///   [`ReadError::NotASearch`]. Its text for a given search MUST NOT change once ids are stored.
#[derive(Clone, Copy, Debug, Default)]
pub struct NorwegianAdapter;

/// A read, and every response's cache values beside it (D89).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NorwegianRead {
    /// What `Adapter::read` returns.
    pub result: Result<Vec<Sailing>, ReadError>,
    /// One entry for each response that came back, in request order (a request with no response
    /// has none).
    pub responses: Vec<ResponseCache>,
    /// How many distinct sailings were dropped for departing outside the search's months.
    pub dropped_outside_months: usize,
}

/// One response's cache values (D89), which tell two copies of one URL apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResponseCache {
    /// The request's URL, exactly as sent.
    pub url: String,
    /// The `desc` of `server-timing`'s `cdn-cache` entry, such as `HIT`, or `None`.
    pub cdn_cache: Option<String>,
    /// `x-envoy-upstream-service-time`, trimmed, as sent, such as `156`, or `None`.
    pub upstream_service_time: Option<String>,
}

impl Adapter for NorwegianAdapter {
    fn cruise_line(&self) -> CruiseLine {
        CruiseLine::Norwegian
    }

    fn read(&self, search_url: &str, fetch: &dyn Fetch) -> Result<Vec<Sailing>, ReadError> {
        self.read_with_cache(search_url, fetch, &MonotonicClock::new())
            .result
    }

    fn canonical_search(&self, search_url: &str) -> Result<String, ReadError> {
        crate::canonical_search(search_url)
            .map_err(|error| ReadError::NotASearch(error.to_string()))
    }
}

impl NorwegianAdapter {
    /// The read, and every response's cache values beside it. The trait's `read` calls this.
    ///
    /// `clock` measures [`DEADLINE`]: it is read once at the start, before the first request, and
    /// again before each request. When `search_url` is not a search this adapter can read, the
    /// result is [`ReadError::NotASearch`], and nothing is fetched.
    #[must_use]
    pub fn read_with_cache(
        &self,
        search_url: &str,
        fetch: &dyn Fetch,
        clock: &dyn Clock,
    ) -> NorwegianRead {
        let not_a_search = |error: crate::SearchUrlError| NorwegianRead {
            result: Err(ReadError::NotASearch(error.to_string())),
            responses: Vec::new(),
            dropped_outside_months: 0,
        };
        let search = match Search::parse(search_url) {
            Ok(search) => search,
            Err(error) => return not_a_search(error),
        };
        let request = match search.request() {
            Ok(request) => request,
            Err(error) => return not_a_search(error),
        };
        let mut reader = Reader {
            fetch,
            clock,
            start: clock.now(),
            made: 0,
            needed: 1,
            responses: Vec::new(),
            dropped: 0,
        };
        let result = reader
            .read(&search, request)
            .map_err(|failure| ReadError::Failed(reader.failure(failure)));
        NorwegianRead {
            result,
            responses: reader.responses,
            dropped_outside_months: reader.dropped,
        }
    }
}

/// One itinerary of the search, as the adapter reads it.
struct Listed {
    /// Its `code`, ASCII letters and digits, such as `JOY9MIANASCBRORJWILFMHMIA`.
    code: String,
    /// Its `ship.title`, such as "Norwegian Joy".
    ship: String,
    /// Its `title`.
    title: String,
    /// Its `duration.days`: a sailing's nights.
    days: u64,
}

/// One sailing of an itinerary's sailings call: one distinct `sailId`.
struct Departure {
    /// Its `sailId`, as text.
    sail_id: String,
    /// Its `packageId`, as text, ASCII letters and digits.
    package_id: String,
    /// Its `sailStartDate`'s date.
    start: Date,
    /// Its `sailEndDate`'s date.
    end: Date,
    /// Its `sailingEventSequence`.
    sequence: String,
}

/// One row of a sailings response, as read.
struct Row {
    /// Its `sailId`, as text.
    sail_id: String,
    /// The rest of the sailing it is a row of.
    departure: Departure,
    /// Its `currencyCode`.
    currency: String,
}

/// A read in progress: what it has made, knows it needs, and has seen.
struct Reader<'a> {
    /// The transport.
    fetch: &'a dyn Fetch,
    /// The clock the deadline is measured on.
    clock: &'a dyn Clock,
    /// The clock's reading at the start.
    start: Duration,
    /// How many requests have been sent.
    made: usize,
    /// How many requests the read knows it needs in all.
    needed: usize,
    /// Each response's cache values, in request order.
    responses: Vec<ResponseCache>,
    /// How many distinct sailings were dropped for departing outside the search's months.
    dropped: usize,
}

impl Reader<'_> {
    /// Reads the search, then each itinerary's sailings and each sailing's events, into records.
    fn read(&mut self, search: &Search, request: HttpRequest) -> Result<Vec<Sailing>, Failure> {
        let url = request.uri().to_string();
        let response = self.send(request)?;
        let (itineraries, months) = read_search(search, &response, &url)?;
        let count = itineraries.len();
        self.needed = 1 + 2 * count;
        let mut sailings = Vec::new();
        let mut seen: HashSet<(String, Date)> = HashSet::new();
        for (index, itinerary) in itineraries.iter().enumerate() {
            let request = search.sailings_request(&itinerary.code).map_err(|_| {
                shape(format!(
                    "The sailings request for {} could not be built.",
                    itinerary.code
                ))
            })?;
            let url = request.uri().to_string();
            let response = self.send(request)?;
            let departures = read_sailings(&response, &url, itinerary, &months, &mut self.dropped)?;
            self.needed = self.made + departures.len() + 2 * (count - index - 1);
            for departure in &departures {
                let whose = format!(
                    "{}'s sailing of {}",
                    shorten(&itinerary.ship),
                    departure.start
                );
                // Checked before its events call, so a read already certain to fail asks nothing
                // more of Norwegian.
                if !seen.insert((itinerary.ship.clone(), departure.start)) {
                    return Err(shape(format!(
                        "{} is listed twice in the search's results.",
                        capitalised(&whose)
                    )));
                }
                let request =
                    events_request(&itinerary.code, &departure.package_id).map_err(|_| {
                        shape(format!(
                            "The events request for {whose} could not be built."
                        ))
                    })?;
                let url = request.uri().to_string();
                let response = self.send(request)?;
                let days = read_events(&response, &url, itinerary, departure, &whose)?;
                sailings.push(Sailing {
                    cruise_line: CruiseLine::Norwegian,
                    ship: itinerary.ship.clone(),
                    departure: departure.start,
                    itinerary: Itinerary {
                        code: itinerary.code.clone(),
                        title: itinerary.title.clone(),
                    },
                    days,
                });
            }
        }
        Ok(sailings)
    }

    /// Sends one request, once the limit and the deadline allow it, and keeps its response's cache
    /// values.
    fn send(&mut self, request: HttpRequest) -> Result<HttpResponse, Failure> {
        if self.needed > MAX_REQUESTS {
            return Err(Failure::new(
                FailureReason::Incomplete,
                format!(
                    "The read would need more than {MAX_REQUESTS} requests: {} were known to be needed after {} made.",
                    self.needed,
                    plural(self.made as u64, "request was", "requests were")
                ),
            ));
        }
        let spent = self.clock.now().saturating_sub(self.start);
        if DEADLINE.saturating_sub(spent) < REQUEST_ALLOWANCE {
            return Err(Failure::new(
                FailureReason::Incomplete,
                format!(
                    "The {}-second deadline ran out: {} seconds were spent after {} made, leaving less than the {} seconds a request can take.",
                    DEADLINE.as_secs(),
                    spent.as_secs(),
                    plural(self.made as u64, "request was", "requests were"),
                    REQUEST_ALLOWANCE.as_secs()
                ),
            ));
        }
        let url = request.uri().to_string();
        self.made += 1;
        let response = self
            .fetch
            .fetch(request)
            .map_err(|error| Failure::new(FailureReason::Unreachable, no_response(&error.0)))?;
        self.responses.push(ResponseCache {
            url,
            cdn_cache: cache_status(&response),
            upstream_service_time: header(&response, "x-envoy-upstream-service-time")
                .map(str::to_owned),
        });
        Ok(response)
    }

    /// The read's failure, its detail ending with each response's cache values when any came back.
    fn failure(&self, failure: Failure) -> sailing::Failure {
        let detail = if self.responses.is_empty() {
            failure.detail
        } else {
            let pairs: Vec<String> = self
                .responses
                .iter()
                .map(|response| {
                    format!(
                        "{}/{}",
                        response.cdn_cache.as_deref().map_or("none".into(), shorten),
                        response
                            .upstream_service_time
                            .as_deref()
                            .map_or("none".into(), shorten)
                    )
                })
                .collect();
            format!(
                "{} Cache (cdn-cache/x-envoy-upstream-service-time), request by request: {}.",
                failure.detail,
                pairs.join(", ")
            )
        };
        sailing::Failure {
            reason: failure.reason,
            detail,
        }
    }
}

/// An `unexpected_shape` failure with its sentence.
fn shape(detail: impl Into<String>) -> Failure {
    Failure::new(FailureReason::UnexpectedShape, detail)
}

/// `text` with its first letter in capitals, for a sentence that starts with it.
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Whether `text` is non-empty ASCII letters and digits, as a code or `packageId` in a URL MUST be.
fn is_alphanumeric(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// A string at `key`, or a number at it as its text: a `sailId` or `packageId`.
fn text_or_number(value: &Value, key: &str) -> Option<String> {
    match value.get(key)? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// A non-empty string at `pointer`.
fn non_empty<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The check that a sailings or events response says it is for the US market (D33).
fn check_country(response: &HttpResponse, what: &str) -> Result<(), Failure> {
    match header(response, "x-nclh-country") {
        Some(country) if country.eq_ignore_ascii_case(COUNTRY) => Ok(()),
        Some(country) => Err(Failure::new(
            FailureReason::OtherMarket,
            format!(
                "The {what} is for the market {}, not the US market the search is for.",
                shorten(country)
            ),
        )),
        None => Err(Failure::new(
            FailureReason::OtherMarket,
            format!(
                "The {what} did not say which market it answered for: it had no x-nclh-country header."
            ),
        )),
    }
}

/// The search's itineraries and months, once its response is positively the search's results, or
/// why it is not. No itinerary means the site said the search has no results (D9).
fn read_search(
    search: &Search,
    response: &HttpResponse,
    url: &str,
) -> Result<(Vec<Listed>, Vec<Month>), Failure> {
    let body = recognise(response, url)?;
    let listing: Listing = parse_listing(&body)?;
    let list = body
        .get("itineraries")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let itineraries = list
        .iter()
        .enumerate()
        .map(|(index, value)| listed(index, value))
        .collect::<Result<Vec<_>, _>>()?;
    check_market(header(response, "x-nclh-country"), &listing)?;
    check_echo(search, &body)?;
    let held = itineraries.len() as u64;
    if held > listing.total {
        return Err(shape(format!(
            "The search's response held {} but its total is {}.",
            plural(held, "itinerary", "itineraries"),
            listing.total
        )));
    }
    if listing.total > held || listing.total > u64::from(LIMIT) {
        return Err(Failure::new(
            FailureReason::Incomplete,
            format!(
                "The site said the search has {}, the response held {held}, and one read holds at most {LIMIT}.",
                plural(listing.total, "itinerary", "itineraries")
            ),
        ));
    }
    let months = months(search)?;
    let buckets = search.requested("durations").unwrap_or_default();
    for itinerary in &itineraries {
        if !buckets
            .iter()
            .any(|bucket| in_bucket(itinerary.days, bucket))
        {
            return Err(shape(format!(
                "The itinerary {} lasts {}, outside the search's durations {}.",
                itinerary.code,
                plural(itinerary.days, "day", "days"),
                buckets.join(", ")
            )));
        }
    }
    Ok((itineraries, months))
}

/// One itinerary of the search's response, or why it is not as the adapter needs it.
fn listed(index: usize, value: &Value) -> Result<Listed, Failure> {
    let lacks = |what: &str| {
        shape(format!(
            "Itinerary {} of the search's response {what}.",
            index + 1
        ))
    };
    let code = non_empty(value, "/code").ok_or_else(|| lacks("has no code"))?;
    if !is_alphanumeric(code) {
        return Err(lacks(
            "has a code that is not ASCII letters and digits alone",
        ));
    }
    text_or_number(value, "packageId").ok_or_else(|| lacks("has no packageId"))?;
    let ship = non_empty(value, "/ship/title").ok_or_else(|| lacks("has no ship title"))?;
    let title = non_empty(value, "/title").ok_or_else(|| lacks("has no title"))?;
    let days = value
        .pointer("/duration/days")
        .and_then(Value::as_u64)
        .ok_or_else(|| lacks("has no whole number of duration days"))?;
    Ok(Listed {
        code: code.to_owned(),
        ship: ship.to_owned(),
        title: title.to_owned(),
        days,
    })
}

/// The search's months, each `(year, month)`, from its `dates` written `Mon-YYYY` and split at
/// commas, or why one is not.
fn months(search: &Search) -> Result<Vec<Month>, Failure> {
    let dates = search.requested("dates").unwrap_or_default();
    dates
        .iter()
        .map(|value| {
            month(value).ok_or_else(|| {
                shape(format!(
                    "The search's dates value {} is not a month written Mon-YYYY.",
                    shorten(value)
                ))
            })
        })
        .collect()
}

/// The `(year, month)` of one `Mon-YYYY`, such as `Jan-2028`.
fn month(value: &str) -> Option<Month> {
    let (name, year) = value.split_once('-')?;
    let index = MONTHS.iter().position(|month| *month == name)?;
    if year.len() != 4 || !year.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((year.parse().ok()?, u8::try_from(index + 1).ok()?))
}

/// Whether `days` falls in the duration bucket `bucket` (D24).
fn in_bucket(days: u64, bucket: &str) -> bool {
    match bucket {
        "1-4" => (1..=4).contains(&days),
        "5-8" => (5..=8).contains(&days),
        "9-14" => (9..=14).contains(&days),
        "15" => days >= 15,
        _ => false,
    }
}

/// One itinerary's sailings in the search's months, in the order each `sailId` first appears, once
/// its sailings response is positively that itinerary's; the sailings outside the months are
/// counted in `dropped`.
fn read_sailings(
    response: &HttpResponse,
    url: &str,
    itinerary: &Listed,
    months: &[Month],
    dropped: &mut usize,
) -> Result<Vec<Departure>, Failure> {
    let code = &itinerary.code;
    let body = recognise(response, url)?;
    let listed_code = body
        .get("itineraryCode")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            shape(format!(
                "The sailings response for {code} has no itineraryCode."
            ))
        })?;
    let list = body
        .get("pricingStateRooms")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            shape(format!(
                "The sailings response for {code} has no pricingStateRooms list."
            ))
        })?;
    let rows = list
        .iter()
        .enumerate()
        .map(|(index, row)| read_row(index, row, code))
        .collect::<Result<Vec<_>, _>>()?;
    check_country(response, &format!("sailings response for {code}"))?;
    for (index, row) in rows.iter().enumerate() {
        if row.currency != CURRENCY {
            return Err(Failure::new(
                FailureReason::OtherMarket,
                format!(
                    "Row {} of the sailings response for {code} is priced in {}, not USD.",
                    index + 1,
                    shorten(&row.currency)
                ),
            ));
        }
    }
    if listed_code != code {
        return Err(shape(format!(
            "The sailings response for {code} is for {}.",
            shorten(listed_code)
        )));
    }
    if rows.is_empty() {
        return Err(shape(format!(
            "The sailings response for {code} lists no sailing."
        )));
    }
    let mut departures: Vec<Departure> = Vec::new();
    for row in rows {
        if let Some(seen) = departures.iter().find(|seen| seen.sail_id == row.sail_id) {
            let row = &row.departure;
            if seen.package_id != row.package_id
                || seen.start != row.start
                || seen.end != row.end
                || seen.sequence != row.sequence
            {
                return Err(shape(format!(
                    "The sailings response for {code} gives the sailing {} rows that differ in packageId, dates or sailingEventSequence.",
                    shorten(&seen.sail_id)
                )));
            }
        } else {
            departures.push(row.departure);
        }
    }
    let before = departures.len();
    departures
        .retain(|departure| months.contains(&(departure.start.year(), departure.start.month())));
    *dropped += before - departures.len();
    if departures.is_empty() {
        return Err(shape(format!(
            "The itinerary {code} has no sailing departing in the search's months."
        )));
    }
    let nights = u16::try_from(itinerary.days).ok();
    for departure in &departures {
        if nights.and_then(|nights| departure.start.add_days(nights)) != Some(departure.end) {
            return Err(shape(format!(
                "The sailing {} of {code} runs from {} to {}, which is not its itinerary's {}.",
                shorten(&departure.sail_id),
                departure.start,
                departure.end,
                plural(itinerary.days, "night", "nights")
            )));
        }
    }
    Ok(departures)
}

/// One row of a sailings response, or why it is not as the adapter needs it.
fn read_row(index: usize, row: &Value, code: &str) -> Result<Row, Failure> {
    let lacks = |what: &str| {
        shape(format!(
            "Row {} of the sailings response for {code} {what}.",
            index + 1
        ))
    };
    let sail_id = text_or_number(row, "sailId").ok_or_else(|| lacks("has no sailId"))?;
    let package_id = text_or_number(row, "packageId").ok_or_else(|| lacks("has no packageId"))?;
    if !is_alphanumeric(&package_id) {
        return Err(lacks(
            "has a packageId that is not ASCII letters and digits alone",
        ));
    }
    let date = |key: &str| {
        row.get(key)
            .and_then(Value::as_str)
            .and_then(date_time)
            .filter(|(_, time)| time.to_string() == "00:00")
            .map(|(date, _)| date)
    };
    let start = date("sailStartDate")
        .ok_or_else(|| lacks("has no sailStartDate written YYYY-MM-DDT00:00"))?;
    let end =
        date("sailEndDate").ok_or_else(|| lacks("has no sailEndDate written YYYY-MM-DDT00:00"))?;
    let sequence = row
        .get("sailingEventSequence")
        .and_then(Value::as_str)
        .ok_or_else(|| lacks("has no sailingEventSequence"))?;
    let currency = row
        .get("currencyCode")
        .and_then(Value::as_str)
        .ok_or_else(|| lacks("has no currencyCode"))?;
    Ok(Row {
        sail_id: sail_id.clone(),
        departure: Departure {
            sail_id,
            package_id,
            start,
            end,
            sequence: sequence.to_owned(),
        },
        currency: currency.to_owned(),
    })
}

/// One sailing's days, once its events response is positively that sailing's.
fn read_events(
    response: &HttpResponse,
    url: &str,
    itinerary: &Listed,
    departure: &Departure,
    whose: &str,
) -> Result<Vec<sailing::Day>, Failure> {
    let what = format!("events response for {whose}");
    let body = recognise(response, url)?;
    let listed_code = body
        .get("itineraryCode")
        .and_then(Value::as_str)
        .ok_or_else(|| shape(format!("The {what} has no itineraryCode.")))?;
    let package_id = text_or_number(&body, "packageId")
        .ok_or_else(|| shape(format!("The {what} has no packageId.")))?;
    let list = body
        .get("events")
        .and_then(Value::as_array)
        .ok_or_else(|| shape(format!("The {what} has no events list.")))?;
    let events = days::parse_events(list, whose).map_err(shape)?;
    check_country(response, &what)?;
    if listed_code != itinerary.code || package_id != departure.package_id {
        return Err(shape(format!(
            "The {what} is for {} package {}, not {} package {}.",
            shorten(listed_code),
            shorten(&package_id),
            itinerary.code,
            departure.package_id
        )));
    }
    if events.is_empty() {
        return Err(shape(format!("The {what} lists no events.")));
    }
    let nights = u16::try_from(itinerary.days).map_err(|_| {
        shape(format!(
            "The itinerary {} lasts too many days to read.",
            itinerary.code
        ))
    })?;
    let expected = Expected {
        departure: departure.start,
        end: departure.end,
        nights,
        sequence: &departure.sequence,
    };
    days::read_days(&events, &expected, whose).map_err(shape)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    use sailing::{Adapter, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
    use serde_json::Value;

    use super::{Clock, NorwegianAdapter, ResponseCache, in_bucket, month};
    use sailing::{CruiseLine, FailureReason};

    const TERRY: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";
    const JOY: &str = "JOY9MIANASCBRORJWILFMHMIA";

    /// Serves each request the next reply, in order, and keeps each request's URL.
    struct Replies {
        replies: RefCell<Vec<HttpResponse>>,
        urls: RefCell<Vec<String>>,
    }

    impl Fetch for Replies {
        fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
            self.urls.borrow_mut().push(request.uri().to_string());
            let mut replies = self.replies.borrow_mut();
            if replies.is_empty() {
                return Err(FetchError("No reply is left.".to_owned()));
            }
            Ok(replies.remove(0))
        }
    }

    /// A clock that moves on by `step` each time it is read.
    struct Stepping {
        now: Cell<Duration>,
        step: Duration,
    }

    impl Clock for Stepping {
        fn now(&self) -> Duration {
            let now = self.now.get();
            self.now.set(now + self.step);
            now
        }
    }

    fn fixture(name: &str) -> Value {
        let path = format!(
            "{}/../../fixtures/norwegian/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_str(&std::fs::read_to_string(path).expect("The fixture reads"))
            .expect("The fixture is JSON")
    }

    fn reply(body: &Value, cdn: &str, upstream: Option<&str>) -> HttpResponse {
        let mut builder = http::Response::builder()
            .status(200)
            .header("content-type", "application/json")
            .header("x-nclh-country", "us")
            .header("server-timing", format!("cdn-cache; desc={cdn}"));
        if let Some(upstream) = upstream {
            builder = builder.header("x-envoy-upstream-service-time", upstream);
        }
        builder
            .body(body.to_string().into_bytes())
            .expect("A response")
    }

    /// The recorded search cut to Joy alone.
    fn joy_search() -> Value {
        let mut search = fixture("recorded-2026-11-30-search.json");
        let itineraries = search["itineraries"].as_array_mut().expect("A list");
        itineraries.retain(|itinerary| itinerary["code"] == JOY);
        search["total"] = 1.into();
        search
    }

    fn joy_replies() -> Vec<HttpResponse> {
        vec![
            reply(&joy_search(), "REVALIDATE", Some("156")),
            reply(
                &fixture(&format!("recorded-2026-11-30-sailings-{JOY}.json")),
                "HIT",
                Some("108"),
            ),
            reply(
                &fixture(&format!("recorded-2026-11-30-events-{JOY}-27216624.json")),
                "HIT",
                None,
            ),
        ]
    }

    fn read(replies: Vec<HttpResponse>, step: Duration) -> (super::NorwegianRead, Vec<String>) {
        let fetch = Replies {
            replies: RefCell::new(replies),
            urls: RefCell::new(Vec::new()),
        };
        let clock = Stepping {
            now: Cell::new(Duration::ZERO),
            step,
        };
        let read = NorwegianAdapter.read_with_cache(TERRY, &fetch, &clock);
        (read, fetch.urls.into_inner())
    }

    #[test]
    fn joys_recorded_sailing_reads_end_to_end() {
        let (read, urls) = read(joy_replies(), Duration::from_secs(1));
        let sailings = read.result.expect("Joy's sailing reads");
        assert_eq!(
            urls,
            [
                "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0",
                "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028",
                "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624",
            ]
        );
        assert_eq!(sailings.len(), 1);
        let joy = &sailings[0];
        assert_eq!(joy.cruise_line, CruiseLine::Norwegian);
        assert_eq!(joy.ship, "Norwegian Joy");
        assert_eq!(joy.departure.to_string(), "2028-01-31");
        assert_eq!(joy.itinerary.code, JOY);
        assert_eq!(
            joy.itinerary.title,
            "9-Day Caribbean Round-Trip Miami: Aruba, Jamaica & Domincan Republic"
        );
        assert_eq!(joy.days.len(), 10);
        assert_eq!(read.dropped_outside_months, 0);
        assert_eq!(
            read.responses[0],
            ResponseCache {
                url: urls[0].clone(),
                cdn_cache: Some("REVALIDATE".to_owned()),
                upstream_service_time: Some("156".to_owned()),
            }
        );
        assert_eq!(read.responses.len(), 3);
        assert_eq!(read.responses[2].upstream_service_time, None);
    }

    #[test]
    fn a_failure_ends_with_each_responses_cache_values() {
        let mut replies = joy_replies();
        replies.pop();
        let (read, _) = read(replies, Duration::from_secs(1));
        let Err(ReadError::Failed(failure)) = read.result else {
            panic!("The read fails with no events response");
        };
        assert_eq!(failure.reason, FailureReason::Unreachable);
        assert_eq!(
            failure.detail,
            "No response came back: no reply is left. Cache (cdn-cache/x-envoy-upstream-service-time), request by request: REVALIDATE/156, HIT/108."
        );
    }

    #[test]
    fn the_deadline_stops_a_read_before_a_request() {
        // Readings 0 (the start), 375, 750 and 1125: the second request starts with exactly 750
        // seconds spent, and the third does not start.
        let (read, urls) = read(joy_replies(), Duration::from_secs(375));
        let Err(ReadError::Failed(failure)) = read.result else {
            panic!("The read runs out of time");
        };
        assert_eq!(failure.reason, FailureReason::Incomplete);
        assert!(
            failure
                .detail
                .starts_with("The 780-second deadline ran out"),
            "{}",
            failure.detail
        );
        assert_eq!(urls.len(), 2);
    }

    #[test]
    fn a_sailing_outside_the_months_is_dropped_and_none_left_fails() {
        let mut replies = joy_replies();
        replies.pop();
        let mut sailings = fixture(&format!("recorded-2026-11-30-sailings-{JOY}.json"));
        for row in sailings["pricingStateRooms"].as_array_mut().expect("Rows") {
            row["sailStartDate"] = "2028-02-01T00:00".into();
            row["sailEndDate"] = "2028-02-10T00:00".into();
        }
        replies[1] = reply(&sailings, "HIT", None);
        let (read, urls) = read(replies, Duration::ZERO);
        assert_eq!(read.dropped_outside_months, 1);
        assert_eq!(urls.len(), 2);
        let Err(ReadError::Failed(failure)) = read.result else {
            panic!("An itinerary with no sailing in the months fails");
        };
        assert_eq!(failure.reason, FailureReason::UnexpectedShape);
    }

    #[test]
    fn a_url_that_is_not_a_search_fetches_nothing() {
        let (fetch_urls, result) = {
            let fetch = Replies {
                replies: RefCell::new(Vec::new()),
                urls: RefCell::new(Vec::new()),
            };
            let result = NorwegianAdapter.read("https://www.ncl.com/cruises", &fetch);
            (fetch.urls.into_inner(), result)
        };
        assert_eq!(fetch_urls.len(), 0);
        assert!(matches!(result, Err(ReadError::NotASearch(_))));
        assert_eq!(
            NorwegianAdapter.canonical_search(TERRY).as_deref(),
            Ok("norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14")
        );
    }

    #[test]
    fn months_and_buckets_read_as_norwegian_writes_them() {
        assert_eq!(month("Jan-2028"), Some((2028, 1)));
        assert_eq!(month("Dec-2027"), Some((2027, 12)));
        for value in [
            "jan-2028",
            "Jan-28",
            "January-2028",
            "Jan2028",
            "Jan-20280",
            "Jan-+028",
        ] {
            assert_eq!(month(value), None, "{value}");
        }
        assert!(in_bucket(4, "1-4") && !in_bucket(0, "1-4") && !in_bucket(5, "1-4"));
        assert!(in_bucket(9, "9-14") && in_bucket(14, "9-14") && !in_bucket(15, "9-14"));
        assert!(in_bucket(15, "15") && in_bucket(40, "15") && !in_bucket(14, "15"));
    }
}
