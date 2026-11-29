//! Every response other than the search's own results is a failed read with its reason (D9), after
//! exactly one request. A search URL that is refused makes no request at all.

use celebrity::read;
use report::{FailureReason, HttpFacts};
use serde_json::json;

use crate::common::{
    FakeFetch, TERRY_URL, assert_read_fails, fetched_at, fixture, priced_in_usd, response,
};

const JSON_TYPE: (&str, &str) = ("content-type", "application/json; charset=utf-8");
const HTML_TYPE: (&str, &str) = ("content-type", "text/html");

fn html_200(body: &str) -> FakeFetch {
    FakeFetch::replying(response(200, &[HTML_TYPE, ("server", "istio-envoy")], body))
}

fn json_200_text(body: &str) -> FakeFetch {
    FakeFetch::replying(response(200, &[JSON_TYPE, ("server", "istio-envoy")], body))
}

#[test]
fn a_fetch_error_is_unreachable() {
    let fetch = FakeFetch::failing("Connection reset");
    let report = assert_read_fails(&fetch, FailureReason::Unreachable);
    assert_eq!(report.http, HttpFacts::NO_RESPONSE);
    assert_eq!(report.http.status, None);
}

#[test]
fn an_unreachable_report_has_no_results() {
    let fetch = FakeFetch::failing("Connection reset");
    let report = assert_read_fails(&fetch, FailureReason::Unreachable);
    assert!(report.count.is_none());
    assert!(report.per_ship.is_none());
    assert!(report.results.is_none());
}

#[test]
fn a_403_from_akamai_is_refused() {
    let fetch = FakeFetch::replying(response(
        403,
        &[HTML_TYPE, ("server", "AkamaiGHost")],
        fixture("constructed-akamai-access-denied.html"),
    ));
    let report = assert_read_fails(&fetch, FailureReason::Refused);
    assert_eq!(report.http.status, Some(403));
    assert_eq!(report.http.server.as_deref(), Some("AkamaiGHost"));
}

#[test]
fn a_403_with_any_body_is_refused() {
    let fetch = FakeFetch::replying(response(403, &[("server", "AkamaiGHost")], ""));
    assert_read_fails(&fetch, FailureReason::Refused);
}

#[test]
fn a_401_is_refused() {
    let fetch = FakeFetch::replying(response(401, &[HTML_TYPE], "Unauthorized"));
    let report = assert_read_fails(&fetch, FailureReason::Refused);
    assert_eq!(report.http.status, Some(401));
}

#[test]
fn a_429_is_refused() {
    let fetch = FakeFetch::replying(response(429, &[HTML_TYPE], "Too many requests"));
    let report = assert_read_fails(&fetch, FailureReason::Refused);
    assert_eq!(report.http.status, Some(429));
}

#[test]
fn the_access_denied_page_served_with_a_200_is_refused() {
    let fetch = FakeFetch::replying(response(
        200,
        &[HTML_TYPE, ("server", "AkamaiGHost")],
        fixture("constructed-akamai-access-denied.html"),
    ));
    assert_read_fails(&fetch, FailureReason::Refused);
}

#[test]
fn the_maintenance_page_served_with_a_200_is_a_maintenance_page() {
    let fetch = FakeFetch::replying(response(
        200,
        &[HTML_TYPE, ("server", "AkamaiNetStorage")],
        fixture("constructed-under-maintenance.html"),
    ));
    let report = assert_read_fails(&fetch, FailureReason::MaintenancePage);
    assert_eq!(report.http.status, Some(200));
    assert_eq!(report.http.server.as_deref(), Some("AkamaiNetStorage"));
}

#[test]
fn the_maintenance_body_without_the_akamai_server_header_is_a_maintenance_page() {
    let fetch =
        html_200(&String::from_utf8(fixture("constructed-under-maintenance.html")).expect("UTF-8"));
    assert_read_fails(&fetch, FailureReason::MaintenancePage);
}

#[test]
fn a_500_page_is_an_http_status_failure() {
    let fetch = FakeFetch::replying(response(
        500,
        &[HTML_TYPE, ("server", "istio-envoy")],
        fixture("constructed-server-error.html"),
    ));
    let report = assert_read_fails(&fetch, FailureReason::HttpStatus);
    assert_eq!(report.http.status, Some(500));
}

#[test]
fn a_503_is_an_http_status_failure() {
    let fetch = FakeFetch::replying(response(503, &[HTML_TYPE], "Unavailable"));
    assert_read_fails(&fetch, FailureReason::HttpStatus);
}

#[test]
fn a_404_is_an_http_status_failure() {
    let fetch = FakeFetch::replying(response(404, &[HTML_TYPE], "Not found"));
    assert_read_fails(&fetch, FailureReason::HttpStatus);
}

#[test]
fn a_redirect_is_not_followed_and_is_an_http_status_failure() {
    let fetch = FakeFetch::replying(response(
        302,
        &[("location", "https://www.celebritycruises.com/elsewhere")],
        "",
    ));
    let report = assert_read_fails(&fetch, FailureReason::HttpStatus);
    assert_eq!(report.http.status, Some(302));
}

#[test]
fn a_200_html_page_is_not_json() {
    let fetch = html_200("<html><body><h1>Welcome</h1></body></html>");
    assert_read_fails(&fetch, FailureReason::NotJson);
}

#[test]
fn a_200_with_an_empty_body_is_not_json() {
    let fetch = FakeFetch::replying(response(200, &[JSON_TYPE], ""));
    assert_read_fails(&fetch, FailureReason::NotJson);
}

#[test]
fn a_cut_off_json_body_is_not_json() {
    let fetch = json_200_text("{\"data\":{\"cruiseSearch\":{\"results\":{\"cruises\":[");
    assert_read_fails(&fetch, FailureReason::NotJson);
}

#[test]
fn a_graphql_errors_array_is_an_unexpected_shape() {
    let fetch = json_200_text(r#"{"errors":[{"message":"Bad filters"}]}"#);
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn json_with_no_results_is_an_unexpected_shape() {
    let fetch = json_200_text(r#"{"data":{"cruiseSearch":{}}}"#);
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn json_with_a_null_search_is_an_unexpected_shape() {
    let fetch = json_200_text(r#"{"data":{"cruiseSearch":null}}"#);
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn an_empty_json_object_is_an_unexpected_shape() {
    let fetch = json_200_text("{}");
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn a_json_array_is_an_unexpected_shape() {
    let fetch = json_200_text("[]");
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn cruises_that_are_not_a_list_are_an_unexpected_shape() {
    let mut value = priced_in_usd();
    value["data"]["cruiseSearch"]["results"]["cruises"] = json!("six");
    let fetch = FakeFetch::serving(&value);
    assert_read_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn a_search_url_that_is_refused_makes_no_request() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    let url = "http://www.celebritycruises.com/cruises?search=nights:9~11";
    let result = read(url, &fetch, fetched_at());
    assert!(result.is_err());
    assert_eq!(
        fetch.requests().len(),
        0,
        "No request is made for a refused search URL"
    );
}

#[test]
fn a_search_url_for_another_market_makes_no_request() {
    let fetch = FakeFetch::serving(&priced_in_usd());
    let url = TERRY_URL.replace("currency=USD", "currency=GBP");
    let result = read(&url, &fetch, fetched_at());
    assert!(result.is_err());
    assert_eq!(fetch.requests().len(), 0);
}
