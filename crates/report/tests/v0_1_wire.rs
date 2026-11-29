//! Proves that the report reads and writes v0.1's wire format exactly.

use report::{
    CountUnit, CruiseLine, FailureReason, HttpFacts, Outcome, ProbeMethod, ProbeReport, Verdict,
};
use serde_json::{Value, json};

/// A plain-fetch read shaped as v0.1's `ProbeReport` writes it, with every field present.
const PLAIN_READ: &str = include_str!("v0_1_plain_read.json");

/// A Browser Rendering failure shaped as v0.1's `ProbeReport` writes it.
const BROWSER_FAILED: &str = include_str!("v0_1_browser_failed.json");

fn round_trip(text: &str) -> ProbeReport {
    let original: Value = serde_json::from_str(text).expect("The fixture is JSON");
    let report: ProbeReport = serde_json::from_str(text).expect("A v0.1 report deserialises");
    let written = serde_json::to_value(&report).expect("A report serialises");
    assert_eq!(
        written, original,
        "The report MUST write back exactly what it read"
    );
    report
}

#[test]
fn a_v0_1_plain_read_round_trips() {
    let report = round_trip(PLAIN_READ);
    assert_eq!(report.line, CruiseLine::Norwegian);
    assert_eq!(report.method, ProbeMethod::PlainFetch);
    assert_eq!(report.verdict, Verdict::Read);
    assert_eq!(report.outcome(), Outcome::Read);
    assert_eq!(report.reason(), None);
    assert_eq!(report.http.cache_status, None);
    assert_eq!(
        report.count.map(|count| count.unit),
        Some(CountUnit::Itineraries)
    );
    assert_eq!(report.subrequests.len(), 2);
    assert_eq!(
        report.subrequests[1].verdict,
        Verdict::Failed(FailureReason::HttpStatus)
    );
    assert_eq!(report.browser, None);
}

#[test]
fn a_v0_1_browser_failure_round_trips() {
    let report = round_trip(BROWSER_FAILED);
    assert_eq!(report.method, ProbeMethod::BrowserRendering);
    assert_eq!(report.reason(), Some(FailureReason::BrowserError));
    assert_eq!(report.http, HttpFacts::NO_RESPONSE);
    assert_eq!(report.per_ship, None);
    assert_eq!(report.results, None);
    assert_eq!(
        report.browser.map(|browser| browser.watched_responses),
        Some(0)
    );
}

#[test]
fn nulls_are_written_not_left_out() {
    let report: ProbeReport = serde_json::from_str(BROWSER_FAILED).expect("It deserialises");
    let written = serde_json::to_value(&report).expect("It serialises");
    for field in ["count", "perShip", "results", "market"] {
        assert_eq!(written.get(field), Some(&Value::Null), "{field}");
    }
    assert_eq!(written["http"]["status"], Value::Null);
    assert_eq!(written["http"]["cacheStatus"], Value::Null);
}

#[test]
fn a_plain_read_writes_reason_and_browser_as_null() {
    let report: ProbeReport = serde_json::from_str(PLAIN_READ).expect("It deserialises");
    let written = serde_json::to_value(&report).expect("It serialises");
    assert_eq!(written["outcome"], json!("read"));
    assert_eq!(written.get("reason"), Some(&Value::Null));
    assert_eq!(written.get("browser"), Some(&Value::Null));
}

#[test]
fn every_failure_reason_has_v0_1_s_name() {
    let names = [
        (FailureReason::Unreachable, "unreachable"),
        (FailureReason::Refused, "refused"),
        (FailureReason::Challenge, "challenge"),
        (FailureReason::MaintenancePage, "maintenance_page"),
        (FailureReason::HttpStatus, "http_status"),
        (FailureReason::NotJson, "not_json"),
        (FailureReason::UnexpectedShape, "unexpected_shape"),
        (FailureReason::FiltersNotEchoed, "filters_not_echoed"),
        (FailureReason::Incomplete, "incomplete"),
        (FailureReason::OtherMarket, "other_market"),
        (FailureReason::EmptyUnconfirmed, "empty_unconfirmed"),
        (FailureReason::NotImplemented, "not_implemented"),
        (FailureReason::BrowserError, "browser_error"),
    ];
    for (reason, name) in names {
        assert_eq!(
            serde_json::to_value(reason).expect("It serialises"),
            json!(name)
        );
        let read: FailureReason = serde_json::from_value(json!(name)).expect("It deserialises");
        assert_eq!(read, reason);
        assert_eq!(reason.as_str(), name);
        assert_eq!(reason.to_string(), name);
    }
}

#[test]
fn the_other_enums_have_v0_1_s_names() {
    let pairs = [
        (serde_json::to_value(CruiseLine::Celebrity), "celebrity"),
        (serde_json::to_value(CruiseLine::Norwegian), "norwegian"),
        (serde_json::to_value(ProbeMethod::PlainFetch), "plain_fetch"),
        (
            serde_json::to_value(ProbeMethod::BrowserRendering),
            "browser_rendering",
        ),
        (serde_json::to_value(Outcome::Read), "read"),
        (serde_json::to_value(Outcome::Failed), "failed"),
        (serde_json::to_value(CountUnit::Itineraries), "itineraries"),
        (serde_json::to_value(CountUnit::Sailings), "sailings"),
        (serde_json::to_value(CountUnit::Unknown), "unknown"),
    ];
    for (value, name) in pairs {
        assert_eq!(value.expect("It serialises"), json!(name));
    }
}

#[test]
fn no_response_writes_every_fact_as_null() {
    assert_eq!(
        serde_json::to_value(HttpFacts::NO_RESPONSE).expect("It serialises"),
        json!({
            "status": null,
            "server": null,
            "contentType": null,
            "cacheStatus": null,
            "age": null,
        }),
    );
}

fn with(text: &str, field: &str, value: Value) -> String {
    let mut report: Value = serde_json::from_str(text).expect("The fixture is JSON");
    report[field] = value;
    report.to_string()
}

#[test]
fn a_read_with_a_reason_does_not_deserialise() {
    let text = with(PLAIN_READ, "reason", json!("not_json"));
    let error = serde_json::from_str::<ProbeReport>(&text).expect_err("It MUST be refused");
    assert!(
        error
            .to_string()
            .contains("A read has no reason, but this one has `not_json`"),
        "{error}"
    );
}

#[test]
fn a_failure_without_a_reason_does_not_deserialise() {
    let text = with(BROWSER_FAILED, "reason", Value::Null);
    let error = serde_json::from_str::<ProbeReport>(&text).expect_err("It MUST be refused");
    assert!(
        error.to_string().contains("A failed read has a reason"),
        "{error}"
    );
}

#[test]
fn a_subrequest_that_disagrees_with_itself_does_not_deserialise() {
    let mut report: Value = serde_json::from_str(PLAIN_READ).expect("The fixture is JSON");
    report["subrequests"][0]["reason"] = json!("refused");
    assert!(serde_json::from_value::<ProbeReport>(report).is_err());
}

#[test]
fn an_unknown_reason_does_not_deserialise() {
    let text = with(BROWSER_FAILED, "reason", json!("teapot"));
    assert!(serde_json::from_str::<ProbeReport>(&text).is_err());
}
