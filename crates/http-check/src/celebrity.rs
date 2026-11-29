//! Celebrity: one POST of the `cruiseSearch` GraphQL query (D24) for Terry's example search
//! (README.md): 9 to 11 or 12 and more nights, January 2028, the Caribbean.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - The request MUST carry `Brand: C`, or the shared endpoint answers with Royal Caribbean's
//!   results, and the browser-like `User-Agent`, or Akamai refuses it (D24). Its headers and query
//!   are v0.1's, from its `celebrity.ts` (removed with v0.1's Worker in E0.2-T02-S03).
//! - The query asks for no market or currency, so a response states none; the summary says so.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::client::{self, BROWSER_USER_AGENT, Backend, Exchange};
use crate::output::shorten;

/// Celebrity's GraphQL endpoint.
const URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// The `search=` filter string of Terry's example search URL, which `cruiseSearch` takes as
/// `filters`.
const FILTERS: &str = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// v0.1's query, unchanged.
const QUERY: &str = "query ProbeSearch($filters: String, $pagination: CruiseSearchPagination) { cruiseSearch(filters: $filters, pagination: $pagination) { results { cruises { masterSailing { itinerary { name code sailingNights ship { code } } } sailings { startDate } } total } } }";

/// How many cruises the one request asks for, as v0.1's did.
const PAGE_SIZE: u32 = 24;

/// Celebrity's ship codes, from v0.1's table, which the search page's own filter options gave.
const CELEBRITY_SHIPS: &[&str] = &[
    "AT", "AX", "BY", "CS", "EC", "EG", "EQ", "FL", "IN", "ML", "RF", "SI", "SL", "SM", "XC", "XT",
    "RB", "RC", "RR", "RS", "RW",
];

/// How many cruises the summary lists.
const LISTED: usize = 6;

/// Makes the one request.
pub(crate) fn fetch(backend: Backend) -> Result<Exchange, String> {
    let body = json!({
        "query": QUERY,
        "variables": { "filters": FILTERS, "pagination": { "count": PAGE_SIZE, "skip": 0 } },
    });
    let request = client::client(backend)?
        .post(URL)
        .header("User-Agent", BROWSER_USER_AGENT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .header("Brand", "C")
        .header("Cache-Control", "no-cache")
        .body(body.to_string());
    client::send(
        backend,
        request,
        format!("POST {URL}"),
        &[
            "User-Agent",
            "Accept",
            "Content-Type",
            "Brand",
            "Cache-Control",
        ],
    )
}

/// Prints what the response holds.
pub(crate) fn summarise(exchange: &Exchange) {
    match serde_json::from_slice::<Value>(&exchange.body) {
        Ok(response) => {
            for line in summary(&response) {
                println!("{line}");
            }
        }
        Err(_) => println!(
            "The body is not JSON; it starts: {}",
            shorten(&String::from_utf8_lossy(&exchange.body), 200)
        ),
    }
}

fn summary(response: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(errors) = response.get("errors").and_then(Value::as_array) {
        let first = errors
            .first()
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str);
        lines.push(format!(
            "GraphQL errors: {}, the first: {}",
            errors.len(),
            shorten(first.unwrap_or("(no message)"), 200)
        ));
    }
    let Some(results) = response.pointer("/data/cruiseSearch/results") else {
        lines.push("No data.cruiseSearch.results in the response".to_owned());
        return lines;
    };
    let total = results
        .get("total")
        .map_or_else(|| "Not given".to_owned(), Value::to_string);
    let cruises = results
        .get("cruises")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    lines.push(format!("Total: {total}"));
    lines.push(format!("Cruises returned: {}", cruises.len()));
    let mut ships: BTreeMap<String, usize> = BTreeMap::new();
    for cruise in &cruises {
        *ships
            .entry(field(cruise, "/masterSailing/itinerary/ship/code"))
            .or_default() += 1;
    }
    let ship_counts: Vec<String> = ships
        .iter()
        .map(|(code, count)| format!("{code} {count}"))
        .collect();
    lines.push(format!("Ships: {}", ship_counts.join(", ")));
    let all_celebrity = ships
        .keys()
        .all(|code| CELEBRITY_SHIPS.contains(&code.as_str()));
    lines.push(format!(
        "Every ship code is Celebrity's: {}",
        if all_celebrity { "Yes" } else { "No" }
    ));
    lines.push(
        "Market: The response states none; the query asks for no market or currency".to_owned(),
    );
    for cruise in cruises.iter().take(LISTED) {
        lines.push(format!(
            "Cruise: ship {}, code {}, {} nights, starts {}, {}",
            field(cruise, "/masterSailing/itinerary/ship/code"),
            field(cruise, "/masterSailing/itinerary/code"),
            field(cruise, "/masterSailing/itinerary/sailingNights"),
            field(cruise, "/sailings/0/startDate"),
            field(cruise, "/masterSailing/itinerary/name"),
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
    use serde_json::json;

    use super::summary;

    #[test]
    fn a_response_is_counted_and_listed() {
        let response = json!({"data": {"cruiseSearch": {"results": {"total": 2, "cruises": [
            {"masterSailing": {"itinerary": {"name": "Best of Southern Caribbean", "code": "EC09D138",
                "sailingNights": 9, "ship": {"code": "EC"}}}, "sailings": [{"startDate": "2028-01-29"}]},
            {"masterSailing": {"itinerary": {"name": "Ultimate Southern Caribbean", "code": "AT10D099",
                "sailingNights": 10, "ship": {"code": "AT"}}}, "sailings": [{"startDate": "2028-01-14"}]}
        ]}}}});
        let lines = summary(&response);
        assert!(lines.contains(&"Total: 2".to_owned()));
        assert!(lines.contains(&"Cruises returned: 2".to_owned()));
        assert!(lines.contains(&"Ships: AT 1, EC 1".to_owned()));
        assert!(lines.contains(&"Every ship code is Celebrity's: Yes".to_owned()));
        assert!(lines.contains(
            &"Cruise: ship EC, code EC09D138, 9 nights, starts 2028-01-29, Best of Southern Caribbean"
                .to_owned()
        ));
    }

    #[test]
    fn graphql_errors_and_another_brand_are_reported() {
        let errors = summary(&json!({"errors": [{"message": "Bad filters"}]}));
        assert_eq!(errors[0], "GraphQL errors: 1, the first: Bad filters");
        let royal = summary(
            &json!({"data": {"cruiseSearch": {"results": {"total": 1, "cruises": [
                {"masterSailing": {"itinerary": {"ship": {"code": "IC"}}}}
            ]}}}}),
        );
        assert!(royal.contains(&"Every ship code is Celebrity's: No".to_owned()));
    }
}
