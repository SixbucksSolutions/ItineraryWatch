//! What `read` reports from the recorded response, served as Celebrity served it, once its
//! sailings are priced in US dollars (D33).

use celebrity::read;
use report::{CountUnit, Outcome, ProbeMethod, ResultCount, ResultSummary, ShipCount, Verdict};
use serde_json::Value;

use crate::common::{
    FETCHED_AT_TEXT, FakeFetch, GRAPH_URL, TERRY_URL, fetched_at, priced_in_usd, read_body,
    read_terrys_search, response,
};

fn report_of_the_recorded_search() -> report::ProbeReport {
    read_body(&priced_in_usd())
}

fn ship_count<'a>(ships: &'a [ShipCount], code: &str) -> &'a ShipCount {
    ships
        .iter()
        .find(|ship| ship.ship_code.as_deref() == Some(code))
        .unwrap_or_else(|| panic!("No count for ship {code}"))
}

#[test]
fn the_recorded_search_is_read_with_one_request() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    let report = read_terrys_search(&fetch);
    assert_eq!(fetch.requests().len(), 1);
    assert_eq!(report.verdict, Verdict::Read);
    assert_eq!(report.outcome(), Outcome::Read);
    assert_eq!(report.reason(), None);
}

#[test]
fn the_one_request_is_the_search_request() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    read_terrys_search(&fetch);
    let sent = fetch.requests().remove(0);
    let expected = celebrity::search_request(TERRY_URL).expect("Terry's search is readable");
    assert_eq!(sent.method(), expected.method());
    assert_eq!(sent.uri(), expected.uri());
    assert_eq!(sent.headers(), expected.headers());
    assert_eq!(sent.body(), expected.body());
}

#[test]
fn the_report_names_the_line_the_method_and_the_urls() {
    let report = report_of_the_recorded_search();
    assert_eq!(report.line, report::CruiseLine::Celebrity);
    assert_eq!(report.method, ProbeMethod::PlainFetch);
    assert_eq!(report.search_url, TERRY_URL);
    assert_eq!(report.request_url, GRAPH_URL);
}

#[test]
fn the_report_counts_six_itineraries() {
    let report = report_of_the_recorded_search();
    assert_eq!(
        report.count,
        Some(ResultCount {
            value: 6,
            unit: CountUnit::Itineraries
        }),
    );
}

#[test]
fn the_report_counts_three_itineraries_on_each_ship() {
    let report = report_of_the_recorded_search();
    let ships = report.per_ship.expect("The response gives counts per ship");
    assert_eq!(ships.len(), 2);
    let eclipse = ship_count(&ships, "EC");
    assert_eq!(
        (eclipse.ship.as_str(), eclipse.count),
        ("Celebrity Eclipse", 3)
    );
    let ascent = ship_count(&ships, "AT");
    assert_eq!(
        (ascent.ship.as_str(), ascent.count),
        ("Celebrity Ascent", 3)
    );
}

#[test]
fn the_report_lists_six_results() {
    let report = report_of_the_recorded_search();
    assert_eq!(report.results.expect("The response gives results").len(), 6);
}

#[test]
fn the_eclipse_sailing_of_17_january_2028_is_among_the_results() {
    let report = report_of_the_recorded_search();
    let results = report.results.expect("The response gives results");
    let expected = ResultSummary {
        ship: "Celebrity Eclipse".to_owned(),
        departure_date: Some("2028-01-17".to_owned()),
        itinerary_code: Some("EC12D059".to_owned()),
        title: Some("Ultimate Southern Caribbean".to_owned()),
    };
    assert!(results.contains(&expected), "{results:?}");
}

#[test]
fn every_result_has_the_recorded_ship_date_code_and_title() {
    let report = report_of_the_recorded_search();
    let mut results: Vec<(String, String, String, String)> = report
        .results
        .expect("The response gives results")
        .into_iter()
        .map(|result| {
            (
                result.ship,
                result.departure_date.expect("A departure date"),
                result.itinerary_code.expect("An itinerary code"),
                result.title.expect("A title"),
            )
        })
        .collect();
    results.sort();
    let mut expected: Vec<(&str, &str, &str, &str)> = vec![
        (
            "Celebrity Eclipse",
            "2028-01-29",
            "EC09D138",
            "Best of Southern Caribbean",
        ),
        (
            "Celebrity Eclipse",
            "2028-01-05",
            "EC12D058",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Eclipse",
            "2028-01-17",
            "EC12D059",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-14",
            "AT10D099",
            "Ultimate Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-24",
            "AT11D098",
            "Best of Southern Caribbean",
        ),
        (
            "Celebrity Ascent",
            "2028-01-03",
            "AT11C026",
            "Panama Canal & Southern Caribbean",
        ),
    ];
    expected.sort_unstable();
    let expected: Vec<(String, String, String, String)> = expected
        .into_iter()
        .map(|(ship, date, code, title)| {
            (
                ship.to_owned(),
                date.to_owned(),
                code.to_owned(),
                title.to_owned(),
            )
        })
        .collect();
    assert_eq!(results, expected);
}

#[test]
fn a_plain_fetch_report_has_no_browser_facts() {
    assert!(report_of_the_recorded_search().browser.is_none());
}

#[test]
fn a_plain_search_makes_no_subrequest() {
    assert_eq!(report_of_the_recorded_search().subrequests.len(), 0);
}

#[test]
fn the_fetched_at_time_is_the_given_time_in_utc() {
    assert_eq!(report_of_the_recorded_search().fetched_at, FETCHED_AT_TEXT);
}

#[test]
fn the_report_has_the_responses_http_facts() {
    let http = report_of_the_recorded_search().http;
    assert_eq!(http.status, Some(200));
    assert_eq!(http.server.as_deref(), Some("istio-envoy"));
    assert_eq!(
        http.content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
}

#[test]
fn the_cache_status_and_age_are_read_from_the_headers() {
    let body = serde_json::to_vec(&priced_in_usd()).expect("The value serialises");
    let fetch = FakeFetch::replying(response(
        200,
        &[
            ("content-type", "application/json; charset=utf-8"),
            ("server", "istio-envoy"),
            ("server-timing", "cdn-cache; desc=HIT, edge; dur=8"),
            ("age", "123"),
        ],
        body,
    ));
    let http = read_terrys_search(&fetch).http;
    assert_eq!(http.cache_status.as_deref(), Some("HIT"));
    assert_eq!(http.age.as_deref(), Some("123"));
}

#[test]
fn headers_that_are_absent_are_null() {
    let http = report_of_the_recorded_search().http;
    assert_eq!(http.cache_status, None);
    assert_eq!(http.age, None);
}

#[test]
fn the_report_has_a_detail_sentence_that_starts_with_a_capital() {
    let report = report_of_the_recorded_search();
    assert!(
        report.detail.chars().next().is_some_and(char::is_uppercase),
        "{}",
        report.detail
    );
}

#[test]
fn the_report_serialises_as_a_read_with_a_null_reason() {
    let report = report_of_the_recorded_search();
    let text = serde_json::to_string(&report).expect("The report serialises");
    assert!(text.contains("\"outcome\":\"read\""), "{text}");
    assert!(text.contains("\"reason\":null"), "{text}");
    assert!(
        text.contains(&format!("\"fetchedAt\":\"{FETCHED_AT_TEXT}\"")),
        "{text}"
    );
    assert!(text.contains("\"browser\":null"), "{text}");
}

#[test]
fn the_report_round_trips_through_its_wire_format() {
    let report = report_of_the_recorded_search();
    let text = serde_json::to_string(&report).expect("The report serialises");
    let back: report::ProbeReport = serde_json::from_str(&text).expect("The report deserialises");
    assert_eq!(back, report);
}

#[test]
fn fields_the_reader_does_not_read_are_ignored() {
    let mut value = priced_in_usd();
    value["extensions"] = Value::Array(vec![]);
    value["data"]["cruiseSearch"]["__typename"] = Value::String("CruiseSearch".to_owned());
    assert_eq!(read_body(&value).verdict, Verdict::Read);
}

#[test]
fn the_given_time_is_used_for_fetched_at_not_the_clock() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    let report = read(TERRY_URL, &fetch, fetched_at()).expect("Terry's search is readable");
    assert_eq!(report.fetched_at, "2028-12-03T17:27:41Z");
}

#[test]
fn a_read_with_tracking_parameters_notes_their_names_and_not_their_values() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    let url = format!("{TERRY_URL}&utm_source=newsletter&gclid=Cj0KCQ");
    let report = read(&url, &fetch, fetched_at()).expect("Tracking parameters do not stop a read");
    assert_eq!(report.verdict, Verdict::Read);
    assert_eq!(report.search_url, url);
    let sent = fetch.requests().remove(0);
    let plain = celebrity::search_request(TERRY_URL).expect("Terry's search is readable");
    assert_eq!(sent.body(), plain.body());
    let notes = report.notes.join("\n");
    assert!(notes.contains("`utm_source`"), "{notes}");
    assert!(notes.contains("`gclid`"), "{notes}");
    assert!(!notes.contains("newsletter"), "{notes}");
    assert!(!notes.contains("Cj0KCQ"), "{notes}");
}
