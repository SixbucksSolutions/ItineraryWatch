//! Norwegian: one GET of the search API (D24) for the same trip as Terry's Celebrity example.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The request MUST carry v0.1's headers, from its `norwegian.ts` (removed with v0.1's Worker in
//!   E0.2-T02-S03): the browser-like `User-Agent`, the app's own `Accept`, `Cache-Control:
//!   no-cache` and `Cookie: ak_country=USA`, which states the market (D33), and no other cookie.
//! - The market MUST be checked: a response is the US market in US dollars only when its
//!   `x-nclh-country` is `us` and every itinerary's `currencyCode` is `USD` (D9, D33).
//! - The sailings API is not called: this check makes one request.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::client::{self, BROWSER_USER_AGENT, Backend, Exchange};
use crate::output::shorten;

/// The search API's URL for Terry's trip, with v0.1's API parameters.
const URL: &str = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=12&offset=0";

/// The filters whose selection the response echoes.
const ECHOED_FILTERS: &[&str] = &["destinations", "dates", "durations", "sort"];

/// How many itineraries the summary lists.
const LISTED: usize = 6;

/// Makes the one request.
pub(crate) fn fetch(backend: Backend) -> Result<Exchange, String> {
    let request = client::client(backend)?
        .get(URL)
        .header("User-Agent", BROWSER_USER_AGENT)
        .header("Accept", "application/json, text/plain, */*")
        .header("Cookie", "ak_country=USA")
        .header("Cache-Control", "no-cache");
    client::send(
        backend,
        request,
        format!("GET {URL}"),
        &[
            "User-Agent",
            "Accept",
            "Cookie (ak_country)",
            "Cache-Control",
        ],
    )
}

/// Prints what the response holds, and whether it is the US market in US dollars.
pub(crate) fn summarise(exchange: &Exchange) {
    let country = exchange
        .headers
        .get("x-nclh-country")
        .and_then(|value| value.to_str().ok());
    match serde_json::from_slice::<Value>(&exchange.body) {
        Ok(response) => {
            for line in summary(&response, country) {
                println!("{line}");
            }
        }
        Err(_) => println!(
            "The body is not JSON; it starts: {}",
            shorten(&String::from_utf8_lossy(&exchange.body), 200)
        ),
    }
}

fn summary(response: &Value, country: Option<&str>) -> Vec<String> {
    let mut lines = Vec::new();
    let total = response
        .get("total")
        .map_or_else(|| "Not given".to_owned(), Value::to_string);
    let itineraries = response
        .get("itineraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    lines.push(format!("Total: {total}"));
    lines.push(format!("Itineraries returned: {}", itineraries.len()));
    lines.push(format!(
        "Limit and offset: {}, {}",
        field(response, "/limit"),
        field(response, "/offset")
    ));
    let currencies: BTreeSet<String> = itineraries
        .iter()
        .map(|itinerary| field(itinerary, "/currencyCode"))
        .collect();
    let currencies: Vec<String> = currencies.into_iter().collect();
    lines.push(format!(
        "x-nclh-country: {}",
        country.unwrap_or("Not given")
    ));
    lines.push(format!("Currency codes: {}", currencies.join(", ")));
    let us_market =
        country == Some("us") && !itineraries.is_empty() && currencies == ["USD".to_owned()];
    lines.push(format!(
        "Market: {}",
        if us_market {
            "US in USD, as the search is for"
        } else {
            "Not US in USD: a failed read"
        }
    ));
    for name in ECHOED_FILTERS {
        let selected: Vec<String> = response
            .pointer(&format!("/filters/{name}/options"))
            .and_then(Value::as_array)
            .map_or_default(|options| {
                options
                    .iter()
                    .filter(|option| option.get("isSelected") == Some(&Value::Bool(true)))
                    .map(|option| field(option, "/code"))
                    .collect()
            });
        lines.push(format!("Filter {name} selected: {}", selected.join(", ")));
    }
    for itinerary in itineraries.iter().take(LISTED) {
        lines.push(format!(
            "Itinerary: ship {}, code {}, {} days, {}",
            field(itinerary, "/ship/title"),
            field(itinerary, "/code"),
            field(itinerary, "/duration/days"),
            field(itinerary, "/title"),
        ));
    }
    lines
}

fn field(value: &Value, pointer: &str) -> String {
    match value.pointer(pointer) {
        None | Some(Value::Null) => "?".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::summary;

    fn response(currency: &str) -> Value {
        json!({"total": 13, "limit": 12, "offset": 0, "itineraries": [
            {"code": "PEARL12PHLPHISLUBGIANUSJUPOPPHL", "title": "12-Day Caribbean",
             "ship": {"title": "Norwegian Pearl"}, "duration": {"days": 12}, "currencyCode": currency}
        ], "filters": {"dates": {"options": [
            {"code": "Dec-2027", "isSelected": false}, {"code": "Jan-2028", "isSelected": true}
        ]}}})
    }

    #[test]
    fn a_us_response_is_counted_listed_and_in_market() {
        let lines = summary(&response("USD"), Some("us"));
        assert!(lines.contains(&"Total: 13".to_owned()));
        assert!(lines.contains(&"Itineraries returned: 1".to_owned()));
        assert!(lines.contains(&"Market: US in USD, as the search is for".to_owned()));
        assert!(lines.contains(&"Filter dates selected: Jan-2028".to_owned()));
        assert!(lines.contains(
            &"Itinerary: ship Norwegian Pearl, code PEARL12PHLPHISLUBGIANUSJUPOPPHL, 12 days, 12-Day Caribbean"
                .to_owned()
        ));
    }

    #[test]
    fn another_market_is_a_failed_read() {
        let failed = "Market: Not US in USD: a failed read".to_owned();
        assert!(summary(&response("GBP"), Some("gb")).contains(&failed));
        assert!(summary(&response("USD"), Some("gb")).contains(&failed));
        assert!(summary(&response("USD"), None).contains(&failed));
        assert!(summary(&json!({"total": 0, "itineraries": []}), Some("us")).contains(&failed));
    }
}
