//! Reads Celebrity's answer to a search request into a report (D9), and holds the checks the
//! adapter shares with it.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The adapter MUST run the same checks, through the same code, in the same order**, on each
//!   page: [`no_response`], [`json_body`], [`results`] and [`read_cruise`], then
//!   [`not_the_search`] and [`another_market`]. A change to a check here changes both.
//! - Every answer other than one positively recognised as the search's results MUST be a failed
//!   report with its reason (D9). The checks run in this order, and the first that fails decides:
//!   no response; a refusal by status; Akamai's maintenance page by its `server`; a body that is
//!   not JSON (an "Access Denied" page, a maintenance page by its title, another status, or
//!   neither); another status with a JSON body; GraphQL `errors`; the shape; an empty result; a
//!   ship that is not Celebrity's; a sailing outside the search's `nights:` or `startDate:`
//!   filter; the market; and last a total greater than the cruises read.
//! - Where the response's cruises were read, a failed report still gives its count, ships and
//!   sailings, so that a person can see what was answered; its verdict is what a checker reads.

use http::HeaderMap;
use report::{
    CountUnit, FailureReason, HttpFacts, Market, Redirect, ResultCount, ResultSummary, ShipCount,
    Verdict, redirect_sentence,
};
use serde_json::Value;

use crate::market::{self, Check};
use crate::search::{Search, is_date, nights_match, shorten};
use crate::{FetchError, HttpResponse};

/// Celebrity's ship codes, from the table v0.1's probe kept, which the search page's own filter
/// options gave (`crates/http-check/src/celebrity.rs`). A cruise on any other code is not
/// Celebrity's: the endpoint is shared with Royal Caribbean (D24).
const CELEBRITY_SHIPS: &[&str] = &[
    "AT", "AX", "BY", "CS", "EC", "EG", "EQ", "FL", "IN", "ML", "RF", "SI", "SL", "SM", "XC", "XT",
    "RB", "RC", "RR", "RS", "RW",
];

/// The ship names this repository documents, from the search page's filter options
/// (`docs/research/celebrity-search.md`). Any other ship is named by its code.
const SHIP_NAMES: &[(&str, &str)] = &[("EC", "Celebrity Eclipse"), ("AT", "Celebrity Ascent")];

/// The longest GraphQL error message a `detail` quotes, in characters.
const MAX_ERROR_CHARS: usize = 160;

/// What a response was read into: every field of the report that depends on it.
pub(crate) struct Reading {
    pub(crate) verdict: Verdict,
    pub(crate) http: HttpFacts,
    pub(crate) detail: String,
    pub(crate) count: Option<ResultCount>,
    pub(crate) per_ship: Option<Vec<ShipCount>>,
    pub(crate) results: Option<Vec<ResultSummary>>,
    pub(crate) market: Option<Market>,
    pub(crate) notes: Vec<String>,
}

impl Reading {
    /// A failure with nothing read.
    fn failed(http: HttpFacts, reason: FailureReason, detail: String) -> Self {
        Self {
            verdict: Verdict::Failed(reason),
            http,
            detail,
            count: None,
            per_ship: None,
            results: None,
            market: None,
            notes: Vec::new(),
        }
    }
}

/// One cruise, as the response gives it.
pub(crate) struct Cruise {
    /// The ship's code, such as `EC`.
    pub(crate) ship_code: String,
    /// The itinerary's code, such as `EC12D059`.
    pub(crate) itinerary_code: String,
    /// The itinerary's name, when the response gives one as a string.
    pub(crate) title: Option<String>,
    /// The itinerary's `sailingNights`.
    pub(crate) nights: u64,
    /// The cruise's sailings, one or more, in the response's order.
    pub(crate) sailings: Vec<Sailing>,
}

/// One sailing of a cruise.
pub(crate) struct Sailing {
    /// The sailing's `startDate`, its first 10 characters, written `YYYY-MM-DD`.
    pub(crate) start_date: String,
    /// The currency codes its pricing states, in their order, with repeats.
    pub(crate) currencies: Vec<String>,
}

/// The detail of a read that got no response.
pub(crate) fn no_response(error: &FetchError) -> String {
    format!("No response came back: {error}")
}

/// Reads the answer to the search request, or the failure to get one.
pub(crate) fn read(
    search: &Search,
    request_url: &str,
    answer: Result<HttpResponse, FetchError>,
) -> Reading {
    let mut reading = match answer {
        Err(error) => Reading::failed(
            HttpFacts::NO_RESPONSE,
            FailureReason::Unreachable,
            no_response(&error),
        ),
        Ok(response) => read_response(search, request_url, &response),
    };
    reading.notes.extend(search_notes(search));
    if reading.http.cache_status.as_deref() == Some("HIT") {
        reading.notes.push(
            "Celebrity's edge served this answer from its cache, so it can be up to 15 minutes old."
                .to_owned(),
        );
    }
    reading
}

/// What the report cannot say about any read of this search, whatever the answer.
fn search_notes(search: &Search) -> Vec<String> {
    let mut notes: Vec<String> = search
        .unchecked
        .iter()
        .map(|key| {
            format!("The search's `{key}:` filter is not checked: the response does not echo it.")
        })
        .collect();
    if !search.ignored.is_empty() {
        let names: Vec<String> = search
            .ignored
            .iter()
            .map(|name| format!("`{name}`"))
            .collect();
        notes.push(format!(
            "The search URL's other parameters are ignored, since Celebrity's filters are all in `search=`: {}.",
            names.join(", ")
        ));
    }
    if search.sort.is_some() {
        notes.push(
            "The search's `sort` is not sent: this repository does not show how `cruiseSearch` takes a sort, and the order does not change the set read."
                .to_owned(),
        );
    }
    notes.push(format!(
        "The request sends a `{}: {}` GraphQL variable, as Terry's working request did (D24), but the query does not declare it, and nothing shows that Celebrity reads it; so each sailing's currency is checked.",
        market::VARIABLE.0,
        market::VARIABLE.1
    ));
    notes.push("The country is not checked: the response is not known to state one.".to_owned());
    notes
}

/// Reads a response.
fn read_response(search: &Search, request_url: &str, response: &HttpResponse) -> Reading {
    let http = http_facts(response.status().as_u16(), response.headers());
    match json_body(request_url, response) {
        Ok(body) => read_body(search, http, &body),
        Err((reason, detail)) => Reading::failed(http, reason, detail),
    }
}

/// A response's JSON body, once it is a 200 with a JSON body and no GraphQL `errors`; otherwise
/// the failure's reason and detail. The checks run in this order: a refusal by status, Akamai's
/// maintenance page by its `server`, a body that is not JSON, another status, GraphQL `errors`.
pub(crate) fn json_body(
    request_url: &str,
    response: &HttpResponse,
) -> Result<Value, (FailureReason, String)> {
    let status = response.status().as_u16();
    if matches!(status, 401 | 403 | 429) {
        let page = if title_contains(response.body(), "access denied") {
            " with Akamai's \"Access Denied\" page"
        } else {
            ""
        };
        return Err((
            FailureReason::Refused,
            format!("Celebrity refused the request with HTTP {status}{page}."),
        ));
    }
    if status == 200
        && response
            .headers()
            .get("server")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|server| server.eq_ignore_ascii_case("AkamaiNetStorage"))
    {
        return Err(maintenance(status));
    }
    let Ok(body) = serde_json::from_slice::<Value>(response.body()) else {
        return Err(not_json(status, request_url, response));
    };
    if status != 200 {
        return Err((
            FailureReason::HttpStatus,
            format!("Celebrity answered HTTP {status}, not 200, with a JSON body."),
        ));
    }
    if let Some(errors) = body.get("errors").and_then(Value::as_array)
        && !errors.is_empty()
    {
        let first = errors
            .first()
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
            .map_or_else(
                || "it has no message".to_owned(),
                |message| format!("\"{}\"", shorten(message, MAX_ERROR_CHARS)),
            );
        let count = errors.len();
        let errors_word = if count == 1 { "error" } else { "errors" };
        return Err((
            FailureReason::UnexpectedShape,
            format!("Celebrity answered with {count} GraphQL {errors_word}; the first: {first}."),
        ));
    }
    Ok(body)
}

/// A body that is not JSON: a block page, a maintenance page, another status, or none of those.
fn not_json(status: u16, request_url: &str, response: &HttpResponse) -> (FailureReason, String) {
    let body = response.body();
    if title_contains(body, "access denied") {
        return (
            FailureReason::Refused,
            format!("Celebrity answered HTTP {status} with Akamai's \"Access Denied\" page."),
        );
    }
    if title_contains(body, "under maintenance") {
        return maintenance(status);
    }
    if status != 200 {
        let location = response
            .headers()
            .get(http::header::LOCATION)
            .and_then(|value| value.to_str().ok());
        let redirect = redirect_sentence(
            Some(status),
            Some(Redirect {
                location,
                request_url,
            }),
        );
        return (
            FailureReason::HttpStatus,
            format!("Celebrity answered HTTP {status}, not 200.{redirect}"),
        );
    }
    (
        FailureReason::NotJson,
        "Celebrity answered HTTP 200 with a body that is not JSON.".to_owned(),
    )
}

/// Celebrity's "Under Maintenance" page, which is a 200 from Akamai's storage.
fn maintenance(status: u16) -> (FailureReason, String) {
    (
        FailureReason::MaintenancePage,
        format!(
            "Celebrity answered HTTP {status} with its \"Under Maintenance\" page, not the search's results."
        ),
    )
}

/// Reads a 200's JSON body, which has no GraphQL `errors`.
fn read_body(search: &Search, http: HttpFacts, body: &Value) -> Reading {
    let (total, cruises) = match cruises(body) {
        Ok(read) => read,
        Err(detail) => return Reading::failed(http, FailureReason::UnexpectedShape, detail),
    };
    if cruises.len() as u64 > total {
        return Reading::failed(
            http,
            FailureReason::UnexpectedShape,
            format!(
                "The response holds {} cruises, more than its total of {total}.",
                cruises.len()
            ),
        );
    }
    let mut reading = Reading {
        verdict: Verdict::Read,
        http,
        detail: String::new(),
        count: Some(ResultCount {
            value: total,
            unit: CountUnit::Itineraries,
        }),
        per_ship: Some(per_ship(&cruises)),
        results: Some(summaries(&cruises)),
        market: None,
        notes: Vec::new(),
    };
    let (verdict, detail) = judge(search, total, &cruises, &mut reading.market);
    reading.verdict = verdict;
    reading.detail = detail;
    reading
}

/// Decides whether the cruises read are the search's results, in the US market, all of them.
fn judge(
    search: &Search,
    total: u64,
    cruises: &[Cruise],
    market_read: &mut Option<Market>,
) -> (Verdict, String) {
    if cruises.is_empty() {
        return (
            Verdict::Failed(FailureReason::EmptyUnconfirmed),
            format!(
                "The response holds no cruises and a total of {total}, and nothing in it says the site itself found none (D9)."
            ),
        );
    }
    if let Some(detail) = not_the_search(search, cruises) {
        return (Verdict::Failed(FailureReason::FiltersNotEchoed), detail);
    }
    let sailings = cruises
        .iter()
        .map(|cruise| cruise.sailings.len())
        .sum::<usize>();
    if let Some(detail) = another_market(cruises, sailings, market_read) {
        return (Verdict::Failed(FailureReason::OtherMarket), detail);
    }
    let read = cruises.len();
    if total > read as u64 {
        return (
            Verdict::Failed(FailureReason::Incomplete),
            format!("Celebrity's total is {total} cruises, and the response held {read}."),
        );
    }
    (
        Verdict::Read,
        format!(
            "Read all {read} cruises, with {sailings} sailings, each on a Celebrity ship, inside the search's filters and priced in {}.",
            market::CURRENCY
        ),
    )
}

/// A sentence on the first cruise that is not the search's own: on a ship that is not
/// Celebrity's, or with a sailing outside the search's `nights:` or `startDate:` filter.
pub(crate) fn not_the_search(search: &Search, cruises: &[Cruise]) -> Option<String> {
    if let Some(cruise) = cruises
        .iter()
        .find(|cruise| !CELEBRITY_SHIPS.contains(&cruise.ship_code.as_str()))
    {
        return Some(format!(
            "Cruise {} is on ship code {}, which is not Celebrity's, so the results may be another brand's.",
            shorten(&cruise.itinerary_code, 40),
            shorten(&cruise.ship_code, 10)
        ));
    }
    if let Some(alternatives) = &search.nights
        && let Some(cruise) = cruises
            .iter()
            .find(|cruise| !nights_match(alternatives, cruise.nights))
    {
        return Some(format!(
            "Cruise {} is {} nights, outside the search's `nights:` filter.",
            shorten(&cruise.itinerary_code, 40),
            cruise.nights
        ));
    }
    let (first, last) = search.start_dates.as_ref()?;
    cruises
        .iter()
        .flat_map(|cruise| cruise.sailings.iter().map(move |sailing| (cruise, sailing)))
        .find(|(_, sailing)| {
            sailing.start_date.as_str() < first.as_str()
                || sailing.start_date.as_str() > last.as_str()
        })
        .map(|(cruise, sailing)| {
            format!(
                "Cruise {} has a sailing starting {}, outside the search's `startDate:` filter.",
                shorten(&cruise.itinerary_code, 40),
                sailing.start_date
            )
        })
}

/// A sentence on why the sailings read are not all in the US market, or `None` when they are;
/// `market_read` is set to the market they state, when they state one.
pub(crate) fn another_market(
    cruises: &[Cruise],
    sailings: usize,
    market_read: &mut Option<Market>,
) -> Option<String> {
    let checked = market::check(
        cruises
            .iter()
            .flat_map(|cruise| cruise.sailings.iter())
            .map(|sailing| sailing.currencies.as_slice()),
    );
    match checked {
        Check::Usd => {
            *market_read = Some(Market {
                country: None,
                currency: Some(market::CURRENCY.to_owned()),
            });
            None
        }
        Check::NotStated(missing) => Some(format!(
            "{missing} of the {sailings} sailings read state no currency, so their market is not known."
        )),
        Check::Other(codes) => {
            if let [code] = codes.as_slice() {
                *market_read = Some(Market {
                    country: None,
                    currency: Some(code.clone()),
                });
            }
            let named: Vec<String> = codes.iter().map(|code| shorten(code, 10)).collect();
            Some(format!(
                "The sailings read are priced in {}, not only {}.",
                named.join(", "),
                market::CURRENCY
            ))
        }
    }
}

/// The total and the cruises, or a sentence on what is missing.
fn cruises(body: &Value) -> Result<(u64, Vec<Cruise>), String> {
    let (total, cruises) = results(body)?;
    let cruises = cruises
        .iter()
        .enumerate()
        .map(|(index, cruise)| {
            read_cruise(cruise)
                .map_err(|what| format!("Cruise {} of the response {what}", index + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((total, cruises))
}

/// The `total` and the list of `cruises` of `data.cruiseSearch.results`, each cruise unread, or a
/// sentence on what is missing.
pub(crate) fn results(body: &Value) -> Result<(u64, &[Value]), String> {
    let results = body
        .pointer("/data/cruiseSearch/results")
        .filter(|results| results.is_object())
        .ok_or("The response has no `data.cruiseSearch.results`.")?;
    let total = results
        .get("total")
        .and_then(Value::as_u64)
        .ok_or("The response's `total` is not a whole number.")?;
    let cruises = results
        .get("cruises")
        .and_then(Value::as_array)
        .ok_or("The response's `cruises` is not a list.")?;
    Ok((total, cruises.as_slice()))
}

/// One cruise, or what about it is not as asked for, as the end of a sentence.
pub(crate) fn read_cruise(cruise: &Value) -> Result<Cruise, String> {
    let itinerary = cruise
        .pointer("/masterSailing/itinerary")
        .ok_or("has no `masterSailing.itinerary`.")?;
    let text = |pointer: &str| itinerary.pointer(pointer).and_then(Value::as_str);
    let ship_code = text("/ship/code").ok_or("has no ship code.")?.to_owned();
    let itinerary_code = text("/code").ok_or("has no itinerary code.")?.to_owned();
    let title = text("/name").map(str::to_owned);
    let nights = itinerary
        .get("sailingNights")
        .and_then(Value::as_u64)
        .ok_or("has no whole number of `sailingNights`.")?;
    let sailings = cruise
        .get("sailings")
        .and_then(Value::as_array)
        .ok_or("has no list of `sailings`.")?;
    if sailings.is_empty() {
        return Err("lists no sailing.".to_owned());
    }
    let sailings = sailings
        .iter()
        .map(|sailing| {
            let start_date = sailing
                .get("startDate")
                .and_then(Value::as_str)
                .and_then(|start| start.get(..10))
                .filter(|start| is_date(start))
                .ok_or("has a sailing with no `startDate` written YYYY-MM-DD.")?
                .to_owned();
            let currencies = market::sailing_currencies(sailing).map_err(|problem| {
                format!("has a sailing whose pricing is not as asked for: {problem}")
            })?;
            Ok(Sailing {
                start_date,
                currencies,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Cruise {
        ship_code,
        itinerary_code,
        title,
        nights,
        sailings,
    })
}

/// A ship's name, or its code when this repository documents no name for it.
fn ship_name(code: &str) -> String {
    SHIP_NAMES
        .iter()
        .find(|(known, _)| *known == code)
        .map_or_else(|| code.to_owned(), |(_, name)| (*name).to_owned())
}

/// The cruises on each ship, in the order the response first gives each ship.
fn per_ship(cruises: &[Cruise]) -> Vec<ShipCount> {
    let mut ships: Vec<ShipCount> = Vec::new();
    for cruise in cruises {
        if let Some(ship) = ships
            .iter_mut()
            .find(|ship| ship.ship_code.as_deref() == Some(cruise.ship_code.as_str()))
        {
            ship.count += 1;
        } else {
            ships.push(ShipCount {
                ship: ship_name(&cruise.ship_code),
                ship_code: Some(cruise.ship_code.clone()),
                count: 1,
            });
        }
    }
    ships
}

/// One summary per sailing, in the response's order.
fn summaries(cruises: &[Cruise]) -> Vec<ResultSummary> {
    cruises
        .iter()
        .flat_map(|cruise| {
            cruise.sailings.iter().map(|sailing| ResultSummary {
                ship: ship_name(&cruise.ship_code),
                departure_date: Some(sailing.start_date.clone()),
                itinerary_code: Some(cruise.itinerary_code.clone()),
                title: cruise.title.clone(),
            })
        })
        .collect()
}

/// The HTTP facts of a response.
fn http_facts(status: u16, headers: &HeaderMap) -> HttpFacts {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    HttpFacts {
        status: Some(status),
        server: header("server"),
        content_type: header("content-type"),
        cache_status: cache_status(headers),
        age: header("age"),
    }
}

/// The `desc` of the `cdn-cache` entry of the `server-timing` headers, such as `MISS`.
fn cache_status(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all("server-timing")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .find_map(|entry| {
            let mut parts = entry.split(';').map(str::trim);
            if parts.next() != Some("cdn-cache") {
                return None;
            }
            parts.find_map(|parameter| {
                let (name, value) = parameter.split_once('=')?;
                (name.trim() == "desc").then(|| value.trim().trim_matches('"').to_owned())
            })
        })
}

/// Whether the body's HTML `<title>` contains `words`, ignoring case.
fn title_contains(body: &[u8], words: &str) -> bool {
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    let Some(open) = text.find("<title") else {
        return false;
    };
    let after = &text[open..];
    let Some(start) = after.find('>') else {
        return false;
    };
    let inner = &after[start + 1..];
    let end = inner.find("</title").unwrap_or(inner.len());
    inner[..end].contains(words)
}

#[cfg(test)]
mod tests {
    use http::{HeaderMap, HeaderValue};

    use super::{cache_status, title_contains};

    #[test]
    fn the_cdn_cache_entry_is_read() {
        let mut headers = HeaderMap::new();
        headers.append(
            "server-timing",
            HeaderValue::from_static("ak_p; desc=\"x\""),
        );
        headers.append(
            "server-timing",
            HeaderValue::from_static("cdn-cache; desc=MISS, edge; dur=87"),
        );
        assert_eq!(cache_status(&headers), Some("MISS".to_owned()));
        assert_eq!(cache_status(&HeaderMap::new()), None);
    }

    #[test]
    fn titles_are_matched_ignoring_case() {
        assert!(title_contains(
            b"<HTML><TITLE>Access Denied</TITLE>",
            "access denied"
        ));
        assert!(title_contains(
            b"<title>Celebrity Cruises - Under Maintenance</title>",
            "under maintenance"
        ));
        assert!(!title_contains(b"<h1>Access Denied</h1>", "access denied"));
    }
}
