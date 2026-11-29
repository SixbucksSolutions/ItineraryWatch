//! Every response the Norwegian reader does not positively recognise as the search's results is a
//! failed report with its reason and no sailings request (D9), and a sailings request that fails
//! leaves the search read.

use norwegian::{read, search_request};
use report::{FailureReason, ProbeReport};
use serde_json::{Value, json};

use crate::common::{
    FIRST, FakeFetch, Reply, SEARCH_URL, SECOND, THIRD, fetched_at, fixture, recorded_search,
    select_options,
};

/// Reads the search against a fake with this search reply, and checks that the read stopped at the
/// search request.
fn failed_with(search: Reply) -> ProbeReport {
    let fake = FakeFetch::recorded().search(search);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        fake.requests().len(),
        1,
        "A failed search makes no sailings request"
    );
    assert_eq!(report.subrequests.len(), 0);
    assert!(
        !report.verdict.is_read(),
        "The read was {:?}",
        report.verdict
    );
    assert!(report.detail.chars().next().is_some_and(char::is_uppercase));
    assert!(report.browser.is_none());
    report
}

fn assert_reason(report: &ProbeReport, reason: FailureReason) {
    assert_eq!(report.reason(), Some(reason), "{}", report.detail);
    let json = serde_json::to_value(report).expect("Serialises");
    assert_eq!(json["outcome"], "failed");
    assert_eq!(json["reason"], reason.as_str());
}

fn html(status: u16, file: &str) -> Reply {
    Reply::raw(status, "text/html; charset=utf-8", fixture(file))
}

fn with_search(change: impl FnOnce(&mut Value)) -> Reply {
    let mut search = recorded_search();
    change(&mut search);
    Reply::search_json(&search)
}

#[test]
fn a_search_url_the_reader_cannot_read_makes_no_request() {
    let fake = FakeFetch::recorded();
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&durations=15";
    assert!(read(url, &fake, fetched_at()).is_err());
    assert!(read("https://example.com/", &fake, fetched_at()).is_err());
    assert!(fake.requests().is_empty());
}

#[test]
fn a_connection_that_fails_is_unreachable_with_no_http_facts() {
    let report = failed_with(Reply::error());
    assert_reason(&report, FailureReason::Unreachable);
    assert_eq!(report.http, report::HttpFacts::NO_RESPONSE);
    assert_eq!(report.http.status, None);
    assert!(report.count.is_none());
}

#[test]
fn an_akamai_access_denied_page_with_a_403_is_refused() {
    let report = failed_with(html(403, "constructed-akamai-403.html"));
    assert_reason(&report, FailureReason::Refused);
    assert_eq!(report.http.status, Some(403));
}

#[test]
fn a_401_and_a_429_are_refused() {
    for status in [401, 429] {
        let report = failed_with(html(status, "constructed-500.html"));
        assert_reason(&report, FailureReason::Refused);
        assert_eq!(report.http.status, Some(status));
    }
}

#[test]
fn an_akamai_access_denied_page_served_with_a_200_is_refused() {
    let report = failed_with(html(200, "constructed-akamai-403.html"));
    assert_reason(&report, FailureReason::Refused);
}

#[test]
fn a_server_error_is_an_http_status_failure() {
    let report = failed_with(html(500, "constructed-500.html"));
    assert_reason(&report, FailureReason::HttpStatus);
    assert_eq!(report.http.status, Some(500));
    assert_eq!(
        report.http.content_type.as_deref(),
        Some("text/html; charset=utf-8")
    );
}

#[test]
fn a_404_is_an_http_status_failure() {
    let report = failed_with(html(404, "constructed-500.html"));
    assert_reason(&report, FailureReason::HttpStatus);
}

#[test]
fn a_200_that_is_a_page_shell_is_not_json() {
    let report = failed_with(html(200, "constructed-200-html.html"));
    assert_reason(&report, FailureReason::NotJson);
    assert_eq!(report.http.status, Some(200));
}

#[test]
fn an_echo_of_another_destination_is_not_the_search() {
    let report = failed_with(Reply::recorded_search_with(
        "constructed-search-echo-mismatch.json",
    ));
    assert_reason(&report, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_echo_of_another_month_is_not_the_search() {
    let report = failed_with(with_search(|search| {
        select_options(search, "dates", &["Feb-2028"]);
    }));
    assert_reason(&report, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_echo_of_another_sort_is_not_the_search() {
    let report = failed_with(with_search(|search| {
        select_options(search, "sort", &["price_asc"]);
    }));
    assert_reason(&report, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_echo_of_only_one_of_the_two_durations_is_not_the_search() {
    let report = failed_with(with_search(|search| {
        select_options(search, "durations", &["15"]);
    }));
    assert_reason(&report, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_echo_of_a_duration_that_was_not_asked_for_is_not_the_search() {
    let report = failed_with(with_search(|search| {
        select_options(search, "durations", &["15", "9-14", "5-8"]);
    }));
    assert_reason(&report, FailureReason::FiltersNotEchoed);
}

#[test]
fn a_search_for_one_duration_served_the_echo_of_two_is_not_the_search() {
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14&sort=duration_desc";
    let fake = FakeFetch::recorded();
    let report = read(url, &fake, fetched_at()).expect("A search it can read");
    assert_reason(&report, FailureReason::FiltersNotEchoed);
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn a_search_response_without_its_filters_is_not_read() {
    let report = failed_with(with_search(|search| {
        search.as_object_mut().expect("An object").remove("filters");
    }));
    assert!(matches!(
        report.reason(),
        Some(FailureReason::FiltersNotEchoed | FailureReason::UnexpectedShape)
    ));
}

#[test]
fn a_total_larger_than_the_itineraries_held_is_incomplete() {
    let report = failed_with(Reply::recorded_search_with(
        "constructed-search-incomplete.json",
    ));
    assert_reason(&report, FailureReason::Incomplete);
}

#[test]
fn a_search_without_a_total_has_an_unexpected_shape() {
    let report = failed_with(Reply::recorded_search_with(
        "constructed-search-no-total.json",
    ));
    assert_reason(&report, FailureReason::UnexpectedShape);
}

#[test]
fn a_search_without_itineraries_has_an_unexpected_shape() {
    let report = failed_with(with_search(|search| {
        search
            .as_object_mut()
            .expect("An object")
            .remove("itineraries");
    }));
    assert_reason(&report, FailureReason::UnexpectedShape);
}

#[test]
fn a_json_body_that_is_not_a_search_has_an_unexpected_shape() {
    let report = failed_with(Reply::search_json(
        &json!({"message": "Not what was asked for"}),
    ));
    assert_reason(&report, FailureReason::UnexpectedShape);
    let report = failed_with(Reply::search_json(&json!([1, 2, 3])));
    assert_reason(&report, FailureReason::UnexpectedShape);
}

#[test]
fn a_failed_report_still_serialises_with_its_reason_and_a_null_browser() {
    let report = failed_with(html(500, "constructed-500.html"));
    let json = serde_json::to_value(&report).expect("Serialises");
    assert_eq!(json["outcome"], "failed");
    assert_eq!(json["reason"], "http_status");
    assert!(json["browser"].is_null());
    assert_eq!(json["http"]["status"], 500);
    assert_eq!(json["searchUrl"], SEARCH_URL);
}

// A sailings request that fails leaves the search read (D23).

fn read_with(fake: &FakeFetch) -> ProbeReport {
    let report = read(SEARCH_URL, fake, fetched_at()).expect("A search it can read");
    assert!(
        report.verdict.is_read(),
        "The search was {:?}",
        report.verdict
    );
    assert_eq!(report.count.expect("A count").value, 13);
    assert_eq!(
        fake.requests().len(),
        4,
        "A failed sailings request is not retried"
    );
    assert_eq!(report.subrequests.len(), 3);
    report
}

fn departure_of(report: &ProbeReport, code: &str) -> Vec<Option<String>> {
    report
        .results
        .as_ref()
        .expect("The report has results")
        .iter()
        .filter(|result| result.itinerary_code.as_deref() == Some(code))
        .map(|result| result.departure_date.clone())
        .collect()
}

#[test]
fn a_sailings_request_that_cannot_connect_fails_only_its_subrequest() {
    let fake = FakeFetch::recorded().sailings(FIRST, Reply::error());
    let report = read_with(&fake);
    assert_eq!(
        report.subrequests[0].verdict.reason(),
        Some(FailureReason::Unreachable)
    );
    assert_eq!(report.subrequests[0].http.status, None);
    assert!(report.subrequests[1].verdict.is_read());
    assert!(report.subrequests[2].verdict.is_read());
    assert_eq!(departure_of(&report, FIRST), [None]);
    assert_eq!(
        departure_of(&report, SECOND),
        [Some("2028-01-27".to_owned())]
    );
    assert_eq!(
        departure_of(&report, THIRD),
        [Some("2028-01-04".to_owned()), Some("2028-01-16".to_owned())]
    );
}

#[test]
fn a_sailings_request_that_gets_a_500_fails_only_its_subrequest() {
    let fake = FakeFetch::recorded().sailings(
        SECOND,
        Reply::raw(500, "text/html", fixture("constructed-500.html")),
    );
    let report = read_with(&fake);
    assert!(report.subrequests[0].verdict.is_read());
    assert_eq!(
        report.subrequests[1].verdict.reason(),
        Some(FailureReason::HttpStatus)
    );
    assert_eq!(report.subrequests[1].http.status, Some(500));
    assert!(report.subrequests[2].verdict.is_read());
    assert_eq!(departure_of(&report, SECOND), [None]);
    assert_eq!(
        departure_of(&report, FIRST),
        [Some("2028-01-15".to_owned())]
    );
}

#[test]
fn a_sailings_request_that_is_refused_fails_only_its_subrequest() {
    let fake = FakeFetch::recorded().sailings(
        THIRD,
        Reply::raw(403, "text/html", fixture("constructed-akamai-403.html")),
    );
    let report = read_with(&fake);
    assert_eq!(
        report.subrequests[2].verdict.reason(),
        Some(FailureReason::Refused)
    );
    assert_eq!(departure_of(&report, THIRD), [None]);
}

#[test]
fn a_sailings_body_that_is_not_json_fails_only_its_subrequest() {
    let fake = FakeFetch::recorded().sailings(
        FIRST,
        Reply::raw(200, "text/html", fixture("constructed-200-html.html")),
    );
    let report = read_with(&fake);
    assert_eq!(
        report.subrequests[0].verdict.reason(),
        Some(FailureReason::NotJson)
    );
    assert_eq!(departure_of(&report, FIRST), [None]);
}

#[test]
fn a_sailings_body_without_its_rows_fails_only_its_subrequest() {
    let fake = FakeFetch::recorded().sailings(
        FIRST,
        Reply::sailings_json(&json!({"itineraryCode": FIRST})),
    );
    let report = read_with(&fake);
    assert_eq!(
        report.subrequests[0].verdict.reason(),
        Some(FailureReason::UnexpectedShape)
    );
    assert_eq!(departure_of(&report, FIRST), [None]);
}

#[test]
fn when_all_three_sailings_requests_fail_every_itinerary_is_listed_without_a_departure() {
    let fake = FakeFetch::recorded()
        .sailings(FIRST, Reply::error())
        .sailings(SECOND, Reply::error())
        .sailings(THIRD, Reply::error());
    let report = read_with(&fake);
    let results = report.results.expect("The report has results");
    assert_eq!(results.len(), 13);
    assert!(results.iter().all(|result| result.departure_date.is_none()));
}

#[test]
fn the_search_request_is_made_once_whatever_the_failure() {
    let fake = FakeFetch::recorded().search(Reply::error());
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_reason(&report, FailureReason::Unreachable);
    let made = fake.requests();
    assert_eq!(made.len(), 1);
    assert_eq!(
        made[0].uri().to_string(),
        search_request(SEARCH_URL)
            .expect("A search")
            .uri()
            .to_string()
    );
}

#[test]
fn a_search_url_with_an_unknown_parameter_makes_no_request() {
    let fake = FakeFetch::recorded();
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&ships=BLISS";
    let error = read(url, &fake, fetched_at()).expect_err("An unknown parameter");
    assert!(error.to_string().contains("`ships`"), "{error}");
    assert!(fake.requests().is_empty());
}
