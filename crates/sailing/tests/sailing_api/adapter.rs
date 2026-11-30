//! The adapter interface's shape, over a fake `Fetch` that records its requests and returns
//! canned responses. The adapter here is the test's own and knows no cruise line.

use std::cell::RefCell;
use std::collections::VecDeque;

use serde_json::{Value, json};

use sailing::{
    Adapter, CruiseLine, Failure, FailureReason, Fetch, FetchError, HttpRequest, HttpResponse,
    ReadError, Sailing,
};

use crate::common::eclipse;

/// A response, or the reason there was none, as the fake serves it.
type Canned = Result<HttpResponse, FetchError>;

/// Every search URL this test adapter reads starts with this.
const SEARCH_PREFIX: &str = "https://search.example.test/";

/// A search URL the test adapter reads.
const SEARCH_URL: &str = "https://search.example.test/cruises?month=2028-01";

/// A `Fetch` that records the requests it gets and serves canned responses in order.
struct FakeFetch {
    requests: RefCell<Vec<HttpRequest>>,
    responses: RefCell<VecDeque<Canned>>,
}

impl FakeFetch {
    fn new(responses: Vec<Canned>) -> Self {
        Self {
            requests: RefCell::new(Vec::new()),
            responses: RefCell::new(responses.into()),
        }
    }

    fn requested_uris(&self) -> Vec<String> {
        self.requests
            .borrow()
            .iter()
            .map(|request| request.uri().to_string())
            .collect()
    }
}

impl Fetch for FakeFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.requests.borrow_mut().push(request);
        self.responses
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Err(FetchError("No canned response is left".to_owned())))
    }
}

/// A response the search answers with: its claimed total, and the sailings it holds.
fn results(total: u64, sailings: &[Sailing]) -> HttpResponse {
    let body = json!({ "total": total, "sailings": sailings });
    http::Response::new(serde_json::to_vec(&body).expect("The body serialises"))
}

/// A failed read with `reason`.
fn failed(reason: FailureReason, detail: &str) -> ReadError {
    ReadError::Failed(Failure {
        reason,
        detail: detail.to_owned(),
    })
}

/// An adapter that makes one request and reads sailings from a JSON body.
struct TestAdapter;

impl Adapter for TestAdapter {
    fn cruise_line(&self) -> CruiseLine {
        CruiseLine::Celebrity
    }

    fn read(&self, search_url: &str, fetch: &dyn Fetch) -> Result<Vec<Sailing>, ReadError> {
        if !search_url.starts_with(SEARCH_PREFIX) {
            return Err(ReadError::NotASearch(search_url.to_owned()));
        }
        let request = http::Request::get(search_url)
            .body(Vec::new())
            .map_err(|error| ReadError::NotASearch(error.to_string()))?;
        let response = fetch
            .fetch(request)
            .map_err(|error| failed(FailureReason::Unreachable, &error.0))?;
        if response.status() != http::StatusCode::OK {
            return Err(failed(
                FailureReason::HttpStatus,
                &format!("The search answered {}.", response.status()),
            ));
        }
        let body: Value = serde_json::from_slice(response.body())
            .map_err(|_| failed(FailureReason::NotJson, "The body is not JSON."))?;
        let sailings: Vec<Sailing> = serde_json::from_value(body["sailings"].clone())
            .map_err(|_| failed(FailureReason::UnexpectedShape, "No sailings in the body."))?;
        if body["total"].as_u64() != u64::try_from(sailings.len()).ok() {
            return Err(failed(
                FailureReason::Incomplete,
                "The search holds more sailings than it sent.",
            ));
        }
        Ok(sailings)
    }

    fn canonical_search(&self, search_url: &str) -> Result<String, ReadError> {
        if !search_url.starts_with(SEARCH_PREFIX) {
            return Err(ReadError::NotASearch(search_url.to_owned()));
        }
        Ok(format!("test:{search_url}"))
    }
}

/// Proves `Fetch` is object-safe and a fake serves a request through `&dyn Fetch`.
#[test]
fn fetch_is_usable_as_a_trait_object() {
    let fake = FakeFetch::new(vec![Ok(results(0, &[]))]);
    let fetch: &dyn Fetch = &fake;
    let request = http::Request::get(SEARCH_URL)
        .body(Vec::new())
        .expect("The request builds");
    let response = fetch.fetch(request).expect("The canned response is served");
    assert_eq!(response.status(), http::StatusCode::OK);
    assert_eq!(fake.requested_uris(), vec![SEARCH_URL.to_owned()]);
}

/// Proves a fetch error carries its text for a person, and compares by it.
#[test]
fn a_fetch_error_carries_its_text() {
    let fake = FakeFetch::new(Vec::new());
    let request = http::Request::get(SEARCH_URL)
        .body(Vec::new())
        .expect("The request builds");
    let error = Fetch::fetch(&fake, request).expect_err("No response is left");
    assert_eq!(error, FetchError("No canned response is left".to_owned()));
}

/// Proves an adapter reads one search through one request and returns every sailing as `Ok`.
#[test]
fn ok_carries_the_sailings_of_one_request() {
    let sailings = vec![eclipse()];
    let fake = FakeFetch::new(vec![Ok(results(1, &sailings))]);
    let adapter = TestAdapter;
    assert_eq!(adapter.cruise_line(), CruiseLine::Celebrity);
    let read = adapter.read(SEARCH_URL, &fake);
    assert_eq!(read, Ok(sailings));
    assert_eq!(fake.requested_uris(), vec![SEARCH_URL.to_owned()]);
}

/// Proves `Ok` with no sailings is a possible answer, for a search the line says has no results.
#[test]
fn an_empty_ok_is_possible() {
    let fake = FakeFetch::new(vec![Ok(results(0, &[]))]);
    assert_eq!(TestAdapter.read(SEARCH_URL, &fake), Ok(Vec::new()));
}

/// Proves a failed read carries a `Failure` with a `FailureReason` and a sentence, not a partial list.
#[test]
fn a_failed_read_carries_a_reason_and_a_detail() {
    let fake = FakeFetch::new(vec![Ok(results(5, &[eclipse()]))]);
    let read = TestAdapter.read(SEARCH_URL, &fake);
    let Err(ReadError::Failed(failure)) = read else {
        panic!("A partial read MUST be a failure, and was {read:?}");
    };
    assert_eq!(failure.reason, FailureReason::Incomplete);
    assert_ne!(failure.detail, "");
}

/// Proves a fetch that returns no response becomes a failed read with its reason.
#[test]
fn a_fetch_error_becomes_a_failed_read() {
    let fake = FakeFetch::new(vec![Err(FetchError(
        "The connection was reset.".to_owned(),
    ))]);
    assert_eq!(
        TestAdapter.read(SEARCH_URL, &fake),
        Err(failed(
            FailureReason::Unreachable,
            "The connection was reset."
        ))
    );
}

/// Proves a non-200 answer becomes a failed read with its reason.
#[test]
fn an_error_status_becomes_a_failed_read() {
    let mut response = http::Response::new(Vec::new());
    *response.status_mut() = http::StatusCode::SERVICE_UNAVAILABLE;
    let fake = FakeFetch::new(vec![Ok(response)]);
    let read = TestAdapter.read(SEARCH_URL, &fake);
    let Err(ReadError::Failed(failure)) = read else {
        panic!("A 503 MUST be a failure, and was {read:?}");
    };
    assert_eq!(failure.reason, FailureReason::HttpStatus);
}

/// Proves a body that is not JSON becomes a failed read with its reason.
#[test]
fn an_unreadable_body_becomes_a_failed_read() {
    let fake = FakeFetch::new(vec![Ok(http::Response::new(b"<html>".to_vec()))]);
    let read = TestAdapter.read(SEARCH_URL, &fake);
    let Err(ReadError::Failed(failure)) = read else {
        panic!("An HTML body MUST be a failure, and was {read:?}");
    };
    assert_eq!(failure.reason, FailureReason::NotJson);
}

/// Proves a URL that is not a search is `NotASearch`, with no fetch made.
#[test]
fn a_url_that_is_not_a_search_is_refused_before_any_fetch() {
    let fake = FakeFetch::new(vec![Ok(results(0, &[]))]);
    let url = "https://elsewhere.example.test/not-a-search";
    let read = TestAdapter.read(url, &fake);
    assert_eq!(read, Err(ReadError::NotASearch(url.to_owned())));
    assert_eq!(fake.requested_uris(), Vec::<String>::new());
}

/// Proves `NotASearch` is not a failed read: the two are different errors.
#[test]
fn not_a_search_is_not_a_failure() {
    let not_a_search = ReadError::NotASearch("https://elsewhere.example.test/".to_owned());
    let failure = failed(FailureReason::Incomplete, "A sentence.");
    assert_ne!(not_a_search, failure);
}

/// Proves `Adapter` is object-safe: one adapter per line can be held as `Box<dyn Adapter>` (D11).
#[test]
fn adapter_is_usable_as_a_boxed_trait_object() {
    let adapters: Vec<Box<dyn Adapter>> = vec![Box::new(TestAdapter)];
    let fake = FakeFetch::new(vec![Ok(results(1, &[eclipse()]))]);
    let adapter = &adapters[0];
    assert_eq!(adapter.cruise_line(), CruiseLine::Celebrity);
    assert_eq!(adapter.read(SEARCH_URL, &fake), Ok(vec![eclipse()]));
}
