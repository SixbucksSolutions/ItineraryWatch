//! The checks the adapter runs on each page of Celebrity's answer, each failing with its reason
//! (D9). They were shared with v0.2's one-request reader, which E0.4-T01-S02 removed.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The adapter MUST run these checks, through this code, in this order**, on each page:
//!   [`no_response`], [`json_body`], [`results`] and [`read_cruise`], then [`not_the_search`] and
//!   [`another_market`].
//! - Every answer other than one positively recognised as the search's results MUST be a failure
//!   with its reason (D9). [`json_body`]'s checks run in this order, and the first that fails
//!   decides: a refusal by status; Akamai's maintenance page by its `server`; a body that is not
//!   JSON (an "Access Denied" page, a maintenance page by its title, another status, or neither);
//!   another status with a JSON body; GraphQL `errors`. The adapter then checks the shape, an
//!   empty result, a ship that is not Celebrity's, a sailing outside the search's `nights:` or
//!   `startDate:` filter, the market, and last a total greater than the cruises read.

use report::{FailureReason, Market, Redirect, redirect_sentence};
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

/// The longest GraphQL error message a `detail` quotes, in characters.
const MAX_ERROR_CHARS: usize = 160;

/// One cruise, as the response gives it.
pub(crate) struct Cruise {
    /// The ship's code, such as `EC`.
    pub(crate) ship_code: String,
    /// The itinerary's code, such as `EC12D059`.
    pub(crate) itinerary_code: String,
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
        nights,
        sailings,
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
    use super::title_contains;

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
