//! Reading the search's response, and its sailings responses, into a report.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A search response is a read only when, in this order, it is a 200 whose body is JSON; it has
//!   a `total` and an `itineraries` list whose every itinerary has a code and a ship; it says
//!   `x-nclh-country: us` and prices every itinerary in `USD` (D33); every filter the search asked
//!   for is echoed with exactly the values asked selected; and `total` is the number of
//!   itineraries it held. The first check that fails gives the report's reason.
//! - A sailings call MUST be made only after the search was read with at least one itinerary, for
//!   each of the first [`SAILINGS_CALLS`] itineraries, once (D23). A failed sailings call MUST NOT
//!   fail the search's read: its itinerary is listed without a departure date, and a note says
//!   why.
//! - The adapter (E0.5-T02-S01) runs this module's recognition, market and echo checks on its own
//!   responses, so **a change to them MUST keep both v0.2's reader and the adapter as their
//!   documentation says**.

use std::collections::BTreeSet;
use std::time::SystemTime;

use report::{
    CountUnit, CruiseLine, FailureReason, HttpFacts, Market, ProbeMethod, ProbeReport, Redirect,
    ResultCount, ResultSummary, ShipCount, Subrequest, Verdict, redirect_sentence,
};
use serde_json::Value;

use crate::search::{FILTERS, Search};
use crate::{Fetch, FetchError, HttpRequest, HttpResponse};

/// How many itineraries' sailings a read MAY request, at most (D23).
const SAILINGS_CALLS: usize = 3;

/// The country the search's market is in, as `x-nclh-country` names it.
pub(crate) const COUNTRY: &str = "us";

/// The currency the search's market prices in, as `currencyCode` names it.
pub(crate) const CURRENCY: &str = "USD";

/// Why a response is not what the reader looks for, and the one sentence that says so.
#[derive(Debug)]
pub(crate) struct Failure {
    /// The report's reason.
    pub(crate) reason: FailureReason,
    /// The sentence for the report's `detail`.
    pub(crate) detail: String,
}

impl Failure {
    /// A failure with its reason and its one sentence.
    pub(crate) fn new(reason: FailureReason, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }
}

/// One itinerary as the search lists it.
#[derive(Debug)]
pub(crate) struct Itinerary {
    /// The itinerary's code, such as `GEM9MIANPICBRORJWILFMHMIA`.
    pub(crate) code: String,
    /// The ship's name, or its code when the response names none.
    ship: String,
    /// The ship's code, such as `GEM`.
    ship_code: Option<String>,
    /// The itinerary's title.
    title: Option<String>,
    /// The currency it is priced in.
    currency: Option<String>,
}

impl Itinerary {
    /// The summary of this itinerary with one sailing's departure date, or none.
    fn summary(&self, departure_date: Option<String>) -> ResultSummary {
        ResultSummary {
            ship: self.ship.clone(),
            departure_date,
            itinerary_code: Some(self.code.clone()),
            title: self.title.clone(),
        }
    }
}

/// The search's results, as the response lists them.
#[derive(Debug)]
pub(crate) struct Listing {
    /// How many itineraries the site says the search has.
    pub(crate) total: u64,
    /// The itineraries the response held, in its order.
    pub(crate) itineraries: Vec<Itinerary>,
}

/// Sends the search request, then the sailings requests a read allows, and reads them.
pub(crate) fn read(
    search_url: &str,
    search: &Search,
    request: HttpRequest,
    fetch: &impl Fetch,
    fetched_at: SystemTime,
) -> ProbeReport {
    let request_url = request.uri().to_string();
    let mut report = ProbeReport {
        line: CruiseLine::Norwegian,
        method: ProbeMethod::PlainFetch,
        search_url: search_url.to_owned(),
        request_url: request_url.clone(),
        fetched_at: utc::iso8601(fetched_at),
        verdict: Verdict::Failed(FailureReason::Unreachable),
        http: HttpFacts::NO_RESPONSE,
        detail: String::new(),
        count: None,
        per_ship: None,
        results: None,
        market: None,
        subrequests: Vec::new(),
        notes: Vec::new(),
        browser: None,
    };
    let response = match fetch.fetch(request) {
        Ok(response) => response,
        Err(FetchError(text)) => {
            report.detail = no_response(&text);
            return report;
        }
    };
    report.http = http_facts(&response);
    let listing = match read_listing(search, &response, &request_url, &mut report.market) {
        Ok(listing) => listing,
        Err(failure) => {
            report.verdict = Verdict::Failed(failure.reason);
            report.detail = failure.detail;
            return report;
        }
    };
    report.verdict = Verdict::Read;
    report.count = Some(ResultCount {
        value: listing.total,
        unit: CountUnit::Itineraries,
    });
    report.per_ship = Some(per_ship(&listing.itineraries));
    if listing.itineraries.is_empty() {
        report.results = Some(Vec::new());
        report.detail = String::from(
            "The site said the search has no results: total 0 and no itineraries, with its \
             filters echoed, on the US market.",
        );
        report.notes.push(
            "The site itself said this search has no results (D9): it answered total 0 and an \
             empty itineraries list, with the search's filters echoed as selected."
                .to_owned(),
        );
        return report;
    }
    let results = read_sailings(search, &listing.itineraries, fetch, &mut report);
    let calls = report.subrequests.len();
    let read_calls = report
        .subrequests
        .iter()
        .filter(|subrequest| subrequest.verdict.is_read())
        .count();
    report.results = Some(results);
    report.detail = format!(
        "Read the search's {} on the US market in USD, with its filters echoed, and {read_calls} of its {calls} sailings calls.",
        plural(listing.total, "itinerary", "itineraries"),
    );
    report
}

/// Reads the search's response into its listing, or says why it is not the search's results.
/// `market` is set to what the response states, whether or not it is read.
fn read_listing(
    search: &Search,
    response: &HttpResponse,
    request_url: &str,
    market: &mut Option<Market>,
) -> Result<Listing, Failure> {
    let country = header(response, "x-nclh-country");
    *market = country.map(|country| Market {
        country: Some(country.to_owned()),
        currency: None,
    });
    let body = recognise(response, request_url)?;
    let listing = parse_listing(&body)?;
    let currencies: BTreeSet<&str> = listing
        .itineraries
        .iter()
        .filter_map(|itinerary| itinerary.currency.as_deref())
        .collect();
    let currency = (!currencies.is_empty()).then(|| join(&currencies));
    if country.is_some() || currency.is_some() {
        *market = Some(Market {
            country: country.map(str::to_owned),
            currency,
        });
    }
    check_market(country, &listing)?;
    check_echo(search, &body)?;
    let held = listing.itineraries.len() as u64;
    if listing.total > held {
        return Err(Failure::new(
            FailureReason::Incomplete,
            format!(
                "The site said the search has {} and the response held {held}.",
                plural(listing.total, "itinerary", "itineraries")
            ),
        ));
    }
    if listing.total < held {
        return Err(Failure::new(
            FailureReason::UnexpectedShape,
            format!(
                "The response held {} but its total is {}.",
                plural(held, "itinerary", "itineraries"),
                listing.total
            ),
        ));
    }
    Ok(listing)
}

/// The body of a response positively recognised as JSON from the site's API, or why it is not.
pub(crate) fn recognise(response: &HttpResponse, request_url: &str) -> Result<Value, Failure> {
    let status = response.status().as_u16();
    if matches!(status, 401 | 403 | 429) {
        return Err(Failure::new(
            FailureReason::Refused,
            format!("The site refused the request with a {status}."),
        ));
    }
    let json = serde_json::from_slice::<Value>(response.body());
    if json.is_err() {
        let text = String::from_utf8_lossy(response.body()).to_lowercase();
        if is_access_denied(&text) {
            return Err(Failure::new(
                FailureReason::Refused,
                format!("The site answered {status} with Akamai's \"Access Denied\" page."),
            ));
        }
        if is_maintenance(&text) {
            return Err(Failure::new(
                FailureReason::MaintenancePage,
                format!("The site answered {status} with a maintenance page."),
            ));
        }
    }
    if status != 200 {
        let location = header(response, "location");
        let redirect = redirect_sentence(
            Some(status),
            Some(Redirect {
                location,
                request_url,
            }),
        );
        return Err(Failure::new(
            FailureReason::HttpStatus,
            format!("The site answered {status}, not 200.{redirect}"),
        ));
    }
    json.map_err(|_| {
        Failure::new(
            FailureReason::NotJson,
            "The site answered 200 with a body that is not JSON.",
        )
    })
}

/// Whether a body that is not JSON is Akamai's "Access Denied" block page.
fn is_access_denied(lowercased: &str) -> bool {
    lowercased.contains("<title>access denied</title>")
        || lowercased.contains("<h1>access denied</h1>")
}

/// Whether a body that is not JSON is a maintenance page.
fn is_maintenance(lowercased: &str) -> bool {
    let in_title = lowercased
        .split_once("<title>")
        .and_then(|(_, rest)| rest.split_once("</title>"))
        .is_some_and(|(title, _)| title.contains("maintenance"));
    in_title
        || [
            "under maintenance",
            "down for maintenance",
            "scheduled maintenance",
        ]
        .iter()
        .any(|phrase| lowercased.contains(phrase))
}

/// The search response's `total` and itineraries, or why the body does not hold them.
pub(crate) fn parse_listing(body: &Value) -> Result<Listing, Failure> {
    let total = body.get("total").and_then(Value::as_u64).ok_or_else(|| {
        Failure::new(
            FailureReason::UnexpectedShape,
            "The response has no total count of itineraries.",
        )
    })?;
    let list = body
        .get("itineraries")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Failure::new(
                FailureReason::UnexpectedShape,
                "The response has no itineraries list.",
            )
        })?;
    let itineraries = list
        .iter()
        .enumerate()
        .map(|(index, value)| {
            itinerary(value).ok_or_else(|| {
                Failure::new(
                    FailureReason::UnexpectedShape,
                    format!(
                        "Itinerary {} of the response has no code or no ship.",
                        index + 1
                    ),
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Listing { total, itineraries })
}

/// One itinerary of the search's response, when it has a code and a ship.
fn itinerary(value: &Value) -> Option<Itinerary> {
    let code = text(value, "/code")?;
    let ship_code = text(value, "/ship/code");
    let ship = text(value, "/ship/title").or_else(|| ship_code.clone())?;
    Some(Itinerary {
        code,
        ship,
        ship_code,
        title: text(value, "/title"),
        currency: text(value, "/currencyCode"),
    })
}

/// The check that the response is the US market in US dollars (D33).
pub(crate) fn check_market(country: Option<&str>, listing: &Listing) -> Result<(), Failure> {
    let Some(country) = country else {
        return Err(Failure::new(
            FailureReason::OtherMarket,
            "The response did not say which market it answered for: it had no x-nclh-country header.",
        ));
    };
    if !country.eq_ignore_ascii_case(COUNTRY) {
        return Err(Failure::new(
            FailureReason::OtherMarket,
            format!(
                "The response is for the market {country}, not the US market the search is for."
            ),
        ));
    }
    for itinerary in &listing.itineraries {
        match itinerary.currency.as_deref() {
            Some(CURRENCY) => {}
            Some(currency) => {
                return Err(Failure::new(
                    FailureReason::OtherMarket,
                    format!(
                        "The itinerary {} is priced in {currency}, not USD.",
                        itinerary.code
                    ),
                ));
            }
            None => {
                return Err(Failure::new(
                    FailureReason::OtherMarket,
                    format!(
                        "The itinerary {} gives no currency, so its market is not stated.",
                        itinerary.code
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The check that the response selected exactly the filters the search asked for.
pub(crate) fn check_echo(search: &Search, body: &Value) -> Result<(), Failure> {
    for filter in FILTERS {
        let Some(requested) = search.requested(filter) else {
            continue;
        };
        let requested: BTreeSet<&str> = requested.into_iter().collect();
        let Some(options) = body
            .pointer(&format!("/filters/{filter}/options"))
            .and_then(Value::as_array)
        else {
            return Err(Failure::new(
                FailureReason::FiltersNotEchoed,
                format!("The response has no {filter} filter to echo the search's."),
            ));
        };
        let selected: BTreeSet<&str> = options
            .iter()
            .filter(|option| option.get("isSelected") == Some(&Value::Bool(true)))
            .filter_map(|option| option.get("code").and_then(Value::as_str))
            .collect();
        if selected != requested {
            return Err(Failure::new(
                FailureReason::FiltersNotEchoed,
                format!(
                    "The response's {filter} filter selected {}, not the search's {}.",
                    join(&selected),
                    join(&requested)
                ),
            ));
        }
    }
    Ok(())
}

/// The itineraries on each ship, in the order the ships first appear.
fn per_ship(itineraries: &[Itinerary]) -> Vec<ShipCount> {
    let mut ships: Vec<ShipCount> = Vec::new();
    for itinerary in itineraries {
        if let Some(ship) = ships
            .iter_mut()
            .find(|ship| ship.ship == itinerary.ship && ship.ship_code == itinerary.ship_code)
        {
            ship.count += 1;
        } else {
            ships.push(ShipCount {
                ship: itinerary.ship.clone(),
                ship_code: itinerary.ship_code.clone(),
                count: 1,
            });
        }
    }
    ships
}

/// Makes the sailings calls a read allows, records each in the report's `subrequests`, and returns
/// the results: one per sailing of the first itineraries whose sailings were read, and one with no
/// departure date for every other itinerary.
fn read_sailings(
    search: &Search,
    itineraries: &[Itinerary],
    fetch: &impl Fetch,
    report: &mut ProbeReport,
) -> Vec<ResultSummary> {
    report.notes.push(format!(
        "Norwegian's search lists itineraries without departure dates, so the dates come from one sailings call for each of the first {SAILINGS_CALLS} itineraries (D23)."
    ));
    let mut results = Vec::new();
    for itinerary in itineraries.iter().take(SAILINGS_CALLS) {
        let Ok(request) = search.sailings_request(&itinerary.code) else {
            report.notes.push(format!(
                    "The sailings request for {} could not be built, so it is listed without a departure date.",
                    itinerary.code
                ));
            results.push(itinerary.summary(None));
            continue;
        };
        let url = request.uri().to_string();
        let (http, outcome) = match fetch.fetch(request) {
            Err(FetchError(text)) => (
                HttpFacts::NO_RESPONSE,
                Err(Failure::new(FailureReason::Unreachable, no_response(&text))),
            ),
            Ok(response) => (
                http_facts(&response),
                read_sailing_dates(&response, &url, &itinerary.code),
            ),
        };
        let verdict = match &outcome {
            Ok(_) => Verdict::Read,
            Err(failure) => Verdict::Failed(failure.reason),
        };
        report.subrequests.push(Subrequest { url, verdict, http });
        match outcome {
            Ok(dates) => {
                results.extend(dates.into_iter().map(|date| itinerary.summary(Some(date))));
            }
            Err(failure) => {
                report.notes.push(format!(
                    "The sailings call for {} failed as {}, so it is listed without a departure date. {}",
                    itinerary.code, failure.reason, failure.detail
                ));
                results.push(itinerary.summary(None));
            }
        }
    }
    let rest = itineraries.len().saturating_sub(SAILINGS_CALLS);
    if rest > 0 {
        report.notes.push(format!(
            "The last {rest} of the {} are listed without a departure date: only the first {SAILINGS_CALLS} itineraries' sailings are requested (D23).",
            plural(itineraries.len() as u64, "itinerary", "itineraries"),
        ));
    }
    results.extend(
        itineraries
            .iter()
            .skip(SAILINGS_CALLS)
            .map(|itinerary| itinerary.summary(None)),
    );
    results
}

/// The departure dates, `YYYY-MM-DD`, of one itinerary's distinct sailings, in the order the
/// response first gives each, or why the sailings response is not that itinerary's sailings.
fn read_sailing_dates(
    response: &HttpResponse,
    request_url: &str,
    itinerary_code: &str,
) -> Result<Vec<String>, Failure> {
    let body = recognise(response, request_url)?;
    let code = body
        .get("itineraryCode")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            Failure::new(
                FailureReason::UnexpectedShape,
                "The sailings response has no itineraryCode.",
            )
        })?;
    let rows = body
        .get("pricingStateRooms")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Failure::new(
                FailureReason::UnexpectedShape,
                "The sailings response has no pricingStateRooms list.",
            )
        })?;
    let mut sailings: Vec<(String, String)> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let sail_id = match row.get("sailId") {
            Some(Value::String(id)) if !id.is_empty() => id.clone(),
            Some(Value::Number(id)) => id.to_string(),
            _ => {
                return Err(Failure::new(
                    FailureReason::UnexpectedShape,
                    format!("Row {} of the sailings response has no sailId.", index + 1),
                ));
            }
        };
        let date = row
            .get("sailStartDate")
            .and_then(Value::as_str)
            .and_then(date_part)
            .ok_or_else(|| {
                Failure::new(
                    FailureReason::UnexpectedShape,
                    format!(
                        "Row {} of the sailings response has no sailStartDate that starts with a date.",
                        index + 1
                    ),
                )
            })?;
        if !sailings.iter().any(|(id, _)| *id == sail_id) {
            sailings.push((sail_id, date));
        }
    }
    match header(response, "x-nclh-country") {
        Some(country) if country.eq_ignore_ascii_case(COUNTRY) => {}
        Some(country) => {
            return Err(Failure::new(
                FailureReason::OtherMarket,
                format!(
                    "The sailings response is for the market {country}, not the US market the search is for."
                ),
            ));
        }
        None => {
            return Err(Failure::new(
                FailureReason::OtherMarket,
                "The sailings response did not say which market it answered for: it had no x-nclh-country header.",
            ));
        }
    }
    if code != itinerary_code {
        return Err(Failure::new(
            FailureReason::FiltersNotEchoed,
            format!("The sailings response is for {code}, not {itinerary_code}."),
        ));
    }
    if sailings.is_empty() {
        return Err(Failure::new(
            FailureReason::EmptyUnconfirmed,
            "The sailings response lists no sailing.",
        ));
    }
    Ok(sailings.into_iter().map(|(_, date)| date).collect())
}

/// The `YYYY-MM-DD` a date or date-time such as `2028-01-15T00:00` starts with.
fn date_part(value: &str) -> Option<String> {
    let date = value.get(..10)?;
    let well_formed = date.char_indices().all(|(index, c)| {
        if index == 4 || index == 7 {
            c == '-'
        } else {
            c.is_ascii_digit()
        }
    });
    well_formed.then(|| date.to_owned())
}

/// The response's HTTP facts.
fn http_facts(response: &HttpResponse) -> HttpFacts {
    HttpFacts {
        status: Some(response.status().as_u16()),
        server: header(response, "server").map(str::to_owned),
        content_type: header(response, "content-type").map(str::to_owned),
        cache_status: cache_status(response),
        age: header(response, "age").map(str::to_owned),
    }
}

/// The `desc` of Akamai's `server-timing: cdn-cache` entry, such as `HIT`, when present.
pub(crate) fn cache_status(response: &HttpResponse) -> Option<String> {
    response
        .headers()
        .get_all("server-timing")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .find_map(|entry| {
            let mut parts = entry.split(';').map(str::trim);
            if !parts.next()?.eq_ignore_ascii_case("cdn-cache") {
                return None;
            }
            parts.find_map(|part| {
                let (name, value) = part.split_once('=')?;
                name.trim()
                    .eq_ignore_ascii_case("desc")
                    .then(|| value.trim().trim_matches('"').to_owned())
            })
        })
}

/// A header's value, trimmed, when it is present and readable as text.
pub(crate) fn header<'a>(response: &'a HttpResponse, name: &str) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
}

/// The non-empty string at `pointer` in `value`.
fn text(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The values joined with commas, or "none".
fn join(values: &BTreeSet<&str>) -> String {
    if values.is_empty() {
        "none".to_owned()
    } else {
        values.iter().copied().collect::<Vec<_>>().join(", ")
    }
}

/// `count` and the noun for it, singular or plural.
pub(crate) fn plural(count: u64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The one sentence a `detail` gives when no response came back, with the transport's own text
/// after a colon: "No response came back: the request failed: …". The text's first letter is
/// lowered unless it starts an acronym such as "DNS", so the whole reads as one sentence.
pub(crate) fn no_response(text: &str) -> String {
    let text = text.trim();
    let mut chars = text.chars();
    let text = match (chars.next(), chars.next()) {
        (None, _) => return "No response came back.".to_owned(),
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => {
            format!("{}{}", first.to_lowercase(), &text[first.len_utf8()..])
        }
        _ => text.to_owned(),
    };
    sentence(&format!("No response came back: {text}"))
}

/// `text` ending with a full stop.
fn sentence(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?']) {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::UNIX_EPOCH;

    use report::{FailureReason, Verdict};
    use serde_json::{Value, json};

    use super::{date_part, http_facts, is_maintenance, no_response};
    use crate::{Fetch, FetchError, HttpRequest, HttpResponse, read};

    const SEARCH_URL: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

    /// Serves each request the next of its replies, in order, and counts them.
    struct Replies(RefCell<Vec<HttpResponse>>);

    impl Fetch for Replies {
        fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
            let mut replies = self.0.borrow_mut();
            if replies.is_empty() {
                return Err(FetchError("No reply is left.".to_owned()));
            }
            Ok(replies.remove(0))
        }
    }

    fn response(status: u16, headers: &[(&str, &str)], body: &[u8]) -> HttpResponse {
        let mut builder = http::Response::builder().status(status);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(body.to_vec()).unwrap()
    }

    fn us_json(value: &Value) -> HttpResponse {
        response(
            200,
            &[
                ("content-type", "application/json"),
                ("x-nclh-country", "US"),
            ],
            value.to_string().as_bytes(),
        )
    }

    fn selected(codes: &[&str]) -> Value {
        Value::Array(
            codes
                .iter()
                .map(|code| json!({"code": code, "isSelected": true}))
                .collect(),
        )
    }

    fn search(total: u64, codes: &[&str]) -> Value {
        json!({
            "total": total,
            "itineraries": codes.iter().map(|code| json!({
                "code": code, "title": "A Title",
                "ship": {"code": "GEM", "title": "Norwegian Gem"}, "currencyCode": "USD"
            })).collect::<Vec<_>>(),
            "filters": {
                "destinations": {"options": selected(&["CARIBBEAN"])},
                "dates": {"options": selected(&["Jan-2028"])},
                "durations": {"options": selected(&["9-14", "15"])},
                "sort": {"options": selected(&["duration_desc"])},
            },
        })
    }

    fn read_replies(replies: Vec<HttpResponse>) -> report::ProbeReport {
        read(SEARCH_URL, &Replies(RefCell::new(replies)), UNIX_EPOCH).unwrap()
    }

    #[test]
    fn a_maintenance_page_is_recognised() {
        assert!(is_maintenance(
            "<html><head><title>site maintenance</title></head></html>"
        ));
        assert!(is_maintenance("<p>we are down for maintenance.</p>"));
        assert!(!is_maintenance(
            "<html><head><title>server error</title></head></html>"
        ));
        let report = read_replies(vec![response(
            503,
            &[("content-type", "text/html")],
            b"<html><head><title>Scheduled Maintenance</title></head></html>",
        )]);
        assert_eq!(
            report.verdict,
            Verdict::Failed(FailureReason::MaintenancePage)
        );
    }

    #[test]
    fn a_redirect_names_its_target_without_its_query() {
        let report = read_replies(vec![response(
            301,
            &[
                ("server", "AkamaiGHost"),
                (
                    "location",
                    "https://www.ncl.com/uk/en/api/v2/vacations/search?destinations=CARIBBEAN",
                ),
            ],
            b"",
        )]);
        assert_eq!(report.verdict, Verdict::Failed(FailureReason::HttpStatus));
        assert_eq!(
            report.detail,
            "The site answered 301, not 200. Its Location header points to https://www.ncl.com/uk/en/api/v2/vacations/search, its query left out."
        );
    }

    #[test]
    fn the_cache_status_is_the_desc_of_cdn_cache() {
        let facts = http_facts(&response(
            200,
            &[
                ("server-timing", "ak_p; desc=\"x\""),
                ("server-timing", "cdn-cache; desc=HIT, edge; dur=8"),
                ("age", "12"),
            ],
            b"{}",
        ));
        assert_eq!(facts.cache_status.as_deref(), Some("HIT"));
        assert_eq!(facts.age.as_deref(), Some("12"));
        let facts = http_facts(&response(200, &[("server-timing", "edge; dur=8")], b"{}"));
        assert_eq!(facts.cache_status, None);
    }

    #[test]
    fn no_response_reads_as_one_sentence() {
        assert_eq!(
            no_response("The request failed: error sending request"),
            "No response came back: the request failed: error sending request."
        );
        assert_eq!(
            no_response("DNS lookup failed."),
            "No response came back: DNS lookup failed."
        );
        assert_eq!(no_response(" "), "No response came back.");
        let report = read_replies(Vec::new());
        assert_eq!(report.verdict, Verdict::Failed(FailureReason::Unreachable));
        assert_eq!(report.detail, "No response came back: no reply is left.");
    }

    #[test]
    fn a_departure_date_is_the_date_part() {
        assert_eq!(date_part("2028-01-15T00:00").as_deref(), Some("2028-01-15"));
        assert_eq!(date_part("2028-01-15").as_deref(), Some("2028-01-15"));
        assert_eq!(date_part("15/01/2028"), None);
        assert_eq!(date_part("2028-1-5"), None);
    }

    #[test]
    fn more_itineraries_than_the_total_is_an_unexpected_shape() {
        let report = read_replies(vec![us_json(&search(1, &["A", "B"]))]);
        assert_eq!(
            report.verdict,
            Verdict::Failed(FailureReason::UnexpectedShape)
        );
    }

    #[test]
    fn a_sailings_response_for_another_itinerary_is_not_echoed() {
        let report = read_replies(vec![
            us_json(&search(1, &["A"])),
            us_json(
                &json!({"itineraryCode": "B", "pricingStateRooms": [{"sailId": "1", "sailStartDate": "2028-01-02T00:00"}]}),
            ),
        ]);
        assert!(report.verdict.is_read());
        assert_eq!(
            report.subrequests[0].verdict,
            Verdict::Failed(FailureReason::FiltersNotEchoed)
        );
        let results = report.results.unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].departure_date, None);
    }

    #[test]
    fn a_sailings_response_with_no_sailing_is_an_unconfirmed_empty() {
        let report = read_replies(vec![
            us_json(&search(1, &["A"])),
            us_json(&json!({"itineraryCode": "A", "pricingStateRooms": []})),
        ]);
        assert!(report.verdict.is_read());
        assert_eq!(
            report.subrequests[0].verdict,
            Verdict::Failed(FailureReason::EmptyUnconfirmed)
        );
    }

    #[test]
    fn a_numeric_sail_id_counts_once_and_the_country_is_compared_without_case() {
        let report = read_replies(vec![
            us_json(&search(1, &["A"])),
            us_json(&json!({"itineraryCode": "A", "pricingStateRooms": [
                {"sailId": 7, "sailStartDate": "2028-01-02T00:00"},
                {"sailId": 7, "sailStartDate": "2028-01-02T00:00"},
                {"sailId": 8, "sailStartDate": "2028-01-09T00:00"}
            ]})),
        ]);
        assert!(report.verdict.is_read(), "{}", report.detail);
        assert_eq!(report.market.unwrap().country.as_deref(), Some("US"));
        let dates: Vec<_> = report
            .results
            .unwrap()
            .into_iter()
            .map(|result| result.departure_date)
            .collect();
        assert_eq!(
            dates,
            [Some("2028-01-02".to_owned()), Some("2028-01-09".to_owned())]
        );
        assert_eq!(
            report.detail,
            "Read the search's 1 itinerary on the US market in USD, with its filters echoed, and 1 of its 1 sailings calls."
        );
    }
}
