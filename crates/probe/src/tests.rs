//! The probe's tests, over fakes only: no test makes a request to a cruise line.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use report::{CruiseLine, FailureReason, Verdict};
use serde_json::{Value, json};

use crate::{
    CELEBRITY_SEARCH_URL, CelebrityOutcome, CelebrityRead, LineError, NORWEGIAN_SEARCH_URL,
    read_both, read_celebrity, read_norwegian,
};

/// 2026-11-29T15:54:07Z.
fn read_at() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_967_647)
}

/// The recorded Celebrity response with each sailing's days (E0.3-T01-S01), from
/// `fixtures/celebrity/`: one page of the fixed search, 6 cruises of one sailing each.
fn recorded_days() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity/recorded-graph-days-response.json");
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// A transport for both lines that counts and keeps each request, and answers each Celebrity
/// request with a 200 and its body, or, with no body, fails every request before any response.
#[derive(Clone, Default)]
struct Fake {
    body: Option<Vec<u8>>,
    calls: Arc<AtomicUsize>,
    seen: Arc<Mutex<Vec<sailing::HttpRequest>>>,
}

impl Fake {
    /// A transport on which every request fails before any response.
    fn unreachable() -> Self {
        Self::default()
    }

    /// A transport that answers every Celebrity request with a 200 and `body`.
    fn serving(body: Vec<u8>) -> Self {
        Self {
            body: Some(body),
            ..Self::default()
        }
    }

    /// The number of requests made.
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// The Celebrity requests made, in order.
    fn seen(&self) -> Vec<sailing::HttpRequest> {
        self.seen.lock().expect("The lock is not poisoned").clone()
    }

    fn no_response() -> String {
        "The fake network is down.".to_owned()
    }
}

impl sailing::Fetch for Fake {
    fn fetch(
        &self,
        request: sailing::HttpRequest,
    ) -> Result<sailing::HttpResponse, sailing::FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.seen
            .lock()
            .expect("The lock is not poisoned")
            .push(request);
        match &self.body {
            Some(body) => Ok(sailing::HttpResponse::new(body.clone())),
            None => Err(sailing::FetchError(Self::no_response())),
        }
    }
}

impl norwegian::Fetch for Fake {
    fn fetch(
        &self,
        _request: norwegian::HttpRequest,
    ) -> Result<norwegian::HttpResponse, norwegian::FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(norwegian::FetchError(Self::no_response()))
    }
}

/// The Celebrity read of the fixed search over `fetch`, which MUST return.
fn read_fixed_celebrity(fetch: &Fake) -> CelebrityRead {
    read_celebrity(CELEBRITY_SEARCH_URL, Ok(fetch.clone()), read_at())
        .expect("The fixed Celebrity search is one the adapter reads")
}

/// The Celebrity read of the fixed search over `fetch`, as `read_both` takes it.
fn read_fixed_celebrity_owned(fetch: Fake) -> crate::CelebrityResult {
    read_celebrity(CELEBRITY_SEARCH_URL, Ok(fetch), read_at())
}

#[test]
fn the_celebrity_search_is_asked_once_of_the_adapter_in_the_us_market() {
    let fetch = Fake::unreachable();
    let read = read_fixed_celebrity(&fetch);

    assert_eq!(read.search_url, CELEBRITY_SEARCH_URL);
    assert_eq!(read.read_at, "2026-11-29T15:54:07Z");
    assert_eq!(read.requests, 1);
    assert_eq!(fetch.calls(), 1);
    match &read.outcome {
        CelebrityOutcome::Failed { reason, detail } => {
            assert_eq!(*reason, FailureReason::Unreachable);
            assert!(detail.starts_with(char::is_uppercase), "{detail}");
        }
        other @ CelebrityOutcome::Read { .. } => panic!("Expected a failed read, got {other:?}"),
    }

    let seen = fetch.seen();
    let request = seen.first().expect("One request");
    assert_eq!(
        request.uri().to_string(),
        "https://www.celebritycruises.com/cruises/graph"
    );
    let header = |name: &str| request.headers().get(name).and_then(|v| v.to_str().ok());
    assert_eq!(header("brand"), Some("C"));
    assert_eq!(header("country"), Some("USA"));
    assert_eq!(header("currency"), Some("USD"));
    assert!(CELEBRITY_SEARCH_URL.contains("&country=USA&currency=USD"));
    let body: Value = serde_json::from_slice(request.body()).expect("The body is JSON");
    assert_eq!(
        body.pointer("/variables/pagination"),
        Some(&json!({ "count": 24, "skip": 0 }))
    );
}

#[test]
fn a_recorded_page_is_read_with_its_sailings_in_one_request() {
    let fetch = Fake::serving(recorded_days());
    let read = read_fixed_celebrity(&fetch);

    assert_eq!(read.requests, 1);
    assert_eq!(fetch.calls(), 1);
    let sailings = read.outcome.sailings().expect("The search is read");
    assert_eq!(sailings.len(), 6);
    assert!(
        sailings
            .iter()
            .all(|s| s.cruise_line == CruiseLine::Celebrity)
    );
    let eclipse = sailings
        .iter()
        .find(|s| s.ship == "Celebrity Eclipse" && s.departure.to_string() == "2028-01-17")
        .expect("The Eclipse sailing of 2028-01-17 is read (D5)");
    assert_eq!(eclipse.itinerary.code, "EC12D059");
    assert_eq!(eclipse.days.len(), 13);

    let json = serde_json::to_value(&read).expect("The read is JSON");
    assert_eq!(json.pointer("/outcome"), Some(&Value::from("read")));
    assert_eq!(
        json.pointer("/sailings/0"),
        Some(&serde_json::to_value(&sailings[0]).expect("A sailing is JSON")),
        "Each sailing is in the sailing crate's own JSON"
    );
}

#[test]
fn a_client_that_cannot_be_built_is_an_error_and_fetches_nothing() {
    let error = read_celebrity::<Fake>(
        CELEBRITY_SEARCH_URL,
        Err(sailing::FetchError(
            "The HTTP client could not be built: no TLS.".to_owned(),
        )),
        read_at(),
    )
    .expect_err("No client, no read");
    assert_eq!(
        error,
        LineError {
            line: CruiseLine::Celebrity,
            search_url: CELEBRITY_SEARCH_URL.to_owned(),
            error: "The HTTP client could not be built: no TLS.".to_owned(),
        }
    );
}

#[test]
fn the_norwegian_search_is_a_us_market_search_its_reader_accepts() {
    let request = norwegian::search_request(NORWEGIAN_SEARCH_URL)
        .expect("The fixed Norwegian search is one the reader can read");
    assert!(
        request
            .uri()
            .to_string()
            .starts_with("https://www.ncl.com/api/v2/vacations/search?")
    );
    let cookie = request
        .headers()
        .get("cookie")
        .and_then(|value| value.to_str().ok());
    assert_eq!(cookie, Some("ak_country=USA"));
}

#[tokio::test]
async fn both_lines_are_read_once_and_each_has_its_place() {
    let celebrity = Fake::unreachable();
    let norwegian = Fake::unreachable();
    let (celebrity_fetch, norwegian_fetch) = (celebrity.clone(), norwegian.clone());
    let response = read_both(
        move || read_celebrity(CELEBRITY_SEARCH_URL, Ok(celebrity_fetch), read_at()),
        move || read_norwegian(NORWEGIAN_SEARCH_URL, Ok(norwegian_fetch), read_at()),
    )
    .await;

    assert_eq!(response.errors, []);
    let read = response.celebrity.expect("Celebrity's adapter returned");
    assert_eq!(read.outcome.reason(), Some(FailureReason::Unreachable));
    assert_eq!(read.requests, 1);
    assert_eq!(response.reports.len(), 1);
    let report = &response.reports[0];
    assert_eq!(report.line, CruiseLine::Norwegian);
    assert_eq!(report.search_url, NORWEGIAN_SEARCH_URL);
    assert_eq!(report.verdict, Verdict::Failed(FailureReason::Unreachable));
    assert_eq!(report.subrequests, []);
    // One request each: an unreachable first page ends Celebrity's read, and an unreachable
    // Norwegian search makes no sailings call.
    assert_eq!(celebrity.calls(), 1);
    assert_eq!(norwegian.calls(), 1);
}

#[tokio::test]
async fn the_response_is_written_as_celebrity_reports_and_errors() {
    let response = read_both(
        || read_celebrity(CELEBRITY_SEARCH_URL, Ok(Fake::unreachable()), read_at()),
        || {
            read_norwegian::<Fake>(
                NORWEGIAN_SEARCH_URL,
                Err(norwegian::FetchError(
                    "The client could not be built: no TLS.".to_owned(),
                )),
                read_at(),
            )
        },
    )
    .await;
    let json = serde_json::to_value(&response).expect("The response is JSON");
    let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
    assert_eq!(keys, ["celebrity", "errors", "reports"]);

    let celebrity = json.get("celebrity").expect("Celebrity's place");
    let keys: Vec<&String> = celebrity.as_object().expect("An object").keys().collect();
    assert_eq!(
        keys,
        [
            "detail",
            "outcome",
            "readAt",
            "reason",
            "requests",
            "searchUrl"
        ]
    );
    assert_eq!(celebrity.get("outcome"), Some(&Value::from("failed")));
    assert_eq!(celebrity.get("reason"), Some(&Value::from("unreachable")));
    assert_eq!(celebrity.get("requests"), Some(&Value::from(1)));
    assert_eq!(
        celebrity.get("readAt"),
        Some(&Value::from("2026-11-29T15:54:07Z"))
    );
    assert_eq!(
        celebrity.get("searchUrl"),
        Some(&Value::from(CELEBRITY_SEARCH_URL))
    );
    assert_eq!(json.get("reports"), Some(&json!([])));
    assert_eq!(
        json.pointer("/errors/0"),
        Some(&json!({
            "line": "norwegian",
            "searchUrl": NORWEGIAN_SEARCH_URL,
            "error": "The client could not be built: no TLS.",
        }))
    );

    let read = read_fixed_celebrity(&Fake::serving(recorded_days()));
    let json = serde_json::to_value(&read).expect("The read is JSON");
    let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
    assert_eq!(
        keys,
        ["outcome", "readAt", "requests", "sailings", "searchUrl"]
    );
}

#[test]
fn a_search_url_the_adapter_or_reader_refuses_is_an_error_and_fetches_nothing() {
    let fetch = Fake::unreachable();
    let celebrity = read_celebrity(
        "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
        Ok(fetch.clone()),
        read_at(),
    );
    let norwegian = read_norwegian(
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=10-14",
        Ok(fetch.clone()),
        read_at(),
    );
    for (error, line) in [
        (
            celebrity.expect_err("The adapter refuses the URL"),
            CruiseLine::Celebrity,
        ),
        (
            norwegian.expect_err("The reader refuses the URL"),
            CruiseLine::Norwegian,
        ),
    ] {
        assert_eq!(error.line, line);
        assert!(
            error.error.starts_with(char::is_uppercase),
            "{}",
            error.error
        );
    }
    assert_eq!(fetch.calls(), 0);
}

#[tokio::test]
async fn a_refused_celebrity_url_is_null_with_an_error_and_zero_requests() {
    let fetch = Fake::unreachable();
    let celebrity_fetch = fetch.clone();
    let refused = "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";
    let response = read_both(
        move || read_celebrity(refused, Ok(celebrity_fetch), read_at()),
        || read_norwegian(NORWEGIAN_SEARCH_URL, Ok(Fake::unreachable()), read_at()),
    )
    .await;
    assert_eq!(response.celebrity, None);
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].line, CruiseLine::Celebrity);
    assert_eq!(response.errors[0].search_url, refused);
    assert_eq!(response.reports.len(), 1);
    assert_eq!(fetch.calls(), 0);
    let json = serde_json::to_value(&response).expect("The response is JSON");
    assert_eq!(json.get("celebrity"), Some(&Value::Null));
}

#[tokio::test]
async fn a_read_that_panics_is_an_error_and_the_other_line_still_reports() {
    let response = read_both(
        || panic!("A fake read that panics"),
        || read_norwegian(NORWEGIAN_SEARCH_URL, Ok(Fake::unreachable()), read_at()),
    )
    .await;
    assert_eq!(response.celebrity, None);
    assert_eq!(response.reports.len(), 1);
    assert_eq!(response.reports[0].line, CruiseLine::Norwegian);
    assert_eq!(response.errors.len(), 1);
    let error = &response.errors[0];
    assert_eq!(error.line, CruiseLine::Celebrity);
    assert_eq!(error.search_url, CELEBRITY_SEARCH_URL);
    assert!(
        error
            .error
            .starts_with("The Celebrity read stopped before the adapter returned: "),
        "{}",
        error.error
    );
}

#[tokio::test]
async fn a_norwegian_read_that_panics_leaves_celebritys_outcome() {
    let response = read_both(
        || read_fixed_celebrity_owned(Fake::serving(recorded_days())),
        || panic!("A fake read that panics"),
    )
    .await;
    let read = response.celebrity.expect("Celebrity's adapter returned");
    assert_eq!(read.outcome.sailings().map(<[_]>::len), Some(6));
    assert_eq!(response.reports, []);
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].line, CruiseLine::Norwegian);
    assert!(
        response.errors[0]
            .error
            .starts_with("The Norwegian read stopped before it returned a report: "),
        "{}",
        response.errors[0].error
    );
}
