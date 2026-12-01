//! Reading the search's response, and recognising any of the API's responses: the checks the
//! adapter runs on each response it gets.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A search response is the search's own results only when, in this order, it is a 200 whose
//!   body is JSON; it has a `total` and an `itineraries` list whose every itinerary has a code and
//!   a ship; it says `x-nclh-country: us` and prices every itinerary in `USD` (D33); and every
//!   filter the search asked for is echoed with exactly the values asked selected. The adapter
//!   (E0.5-T02-S01) runs each of them and says the order of the rest of its checks.
//! - **A change here MUST keep the adapter as its documentation says**: this module is the only
//!   code that recognises a response, since v0.2's reader was removed (E0.5-T03-S02).

use std::collections::BTreeSet;

use report::{Redirect, redirect_sentence};
use sailing::FailureReason;
use serde_json::Value;

use crate::HttpResponse;
use crate::search::{FILTERS, Search};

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

/// One itinerary as the search lists it, as far as the market check needs.
#[derive(Debug)]
pub(crate) struct Itinerary {
    /// The itinerary's code, such as `GEM9MIANPICBRORJWILFMHMIA`.
    pub(crate) code: String,
    /// The currency it is priced in.
    currency: Option<String>,
}

/// The search's results, as the response lists them.
#[derive(Debug)]
pub(crate) struct Listing {
    /// How many itineraries the site says the search has.
    pub(crate) total: u64,
    /// The itineraries the response held, in its order.
    pub(crate) itineraries: Vec<Itinerary>,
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
    // A ship is named by its title, or by its code when the response gives no title.
    text(value, "/ship/title").or_else(|| text(value, "/ship/code"))?;
    Some(Itinerary {
        code,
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
    use serde_json::json;

    use super::{cache_status, is_maintenance, no_response, parse_listing, recognise};
    use crate::HttpResponse;
    use sailing::FailureReason;

    fn response(status: u16, headers: &[(&str, &str)], body: &[u8]) -> HttpResponse {
        let mut builder = http::Response::builder().status(status);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        builder.body(body.to_vec()).unwrap()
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
        let failure = recognise(
            &response(
                503,
                &[("content-type", "text/html")],
                b"<html><head><title>Scheduled Maintenance</title></head></html>",
            ),
            "https://www.ncl.com/api/v2/vacations/search",
        )
        .unwrap_err();
        assert_eq!(failure.reason, FailureReason::MaintenancePage);
    }

    #[test]
    fn a_redirect_names_its_target_without_its_query() {
        let failure = recognise(
            &response(
                301,
                &[
                    ("server", "AkamaiGHost"),
                    (
                        "location",
                        "https://www.ncl.com/uk/en/api/v2/vacations/search?destinations=CARIBBEAN",
                    ),
                ],
                b"",
            ),
            "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN",
        )
        .unwrap_err();
        assert_eq!(failure.reason, FailureReason::HttpStatus);
        assert_eq!(
            failure.detail,
            "The site answered 301, not 200. Its Location header points to https://www.ncl.com/uk/en/api/v2/vacations/search, its query left out."
        );
    }

    #[test]
    fn the_cache_status_is_the_desc_of_cdn_cache() {
        let served = response(
            200,
            &[
                ("server-timing", "ak_p; desc=\"x\""),
                ("server-timing", "cdn-cache; desc=HIT, edge; dur=8"),
            ],
            b"{}",
        );
        assert_eq!(cache_status(&served).as_deref(), Some("HIT"));
        let other = response(200, &[("server-timing", "edge; dur=8")], b"{}");
        assert_eq!(cache_status(&other), None);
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
    }

    #[test]
    fn an_itinerary_needs_a_code_and_a_ship() {
        let body = json!({"total": 1, "itineraries": [
            {"code": "A", "ship": {"code": "GEM"}, "currencyCode": "USD"}
        ]});
        assert_eq!(parse_listing(&body).unwrap().itineraries[0].code, "A");
        let body = json!({"total": 1, "itineraries": [{"code": "A", "currencyCode": "USD"}]});
        let failure = parse_listing(&body).unwrap_err();
        assert_eq!(failure.reason, FailureReason::UnexpectedShape);
    }
}
