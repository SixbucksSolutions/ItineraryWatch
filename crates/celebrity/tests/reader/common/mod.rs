//! The fake `Fetch`, the fixtures and the helpers every test file shares.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use celebrity::{Fetch, FetchError, HttpRequest, HttpResponse};
use report::{FailureReason, ProbeReport, Verdict};
use serde_json::{Value, json};

/// Terry's example search, as given in the README.
pub(crate) const TERRY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The value of `search=` in [`TERRY_URL`].
pub(crate) const TERRY_FILTERS: &str =
    "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// The URL every search request goes to.
pub(crate) const GRAPH_URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// The fixed instant the tests pass as `fetched_at`.
pub(crate) const FETCHED_AT_SECONDS: u64 = 1_859_477_261;

/// [`FETCHED_AT_SECONDS`] in UTC, computed apart from the reader: day 21,521 after the epoch is 2028-12-03
/// and the remaining 62,861 seconds are 17:27:41.
pub(crate) const FETCHED_AT_TEXT: &str = "2028-12-03T17:27:41Z";

/// The instant the tests pass as `fetched_at`.
pub(crate) fn fetched_at() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(FETCHED_AT_SECONDS)
}

/// A fixture's bytes, from `fixtures/celebrity/`.
pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// The recorded response of Celebrity's search API, as it was recorded: no pricing in it.
pub(crate) fn recorded() -> Value {
    serde_json::from_slice(&fixture("recorded-graph-response.json"))
        .expect("The recorded response is JSON")
}

/// The recorded response with each sailing priced in the given currency, as the reader's query
/// asks the line to answer (D33). Built here, never saved to `fixtures/`.
pub(crate) fn priced_in(currency: &str) -> Value {
    let mut value = recorded();
    for cruise in cruises_mut(&mut value) {
        for sailing in sailings_mut(cruise) {
            sailing["stateroomClassPricing"] = pricing(currency);
        }
    }
    value
}

/// The recorded response with every sailing priced in US dollars: the base of every variant a test
/// builds, so that each changes one thing and the market is not the reason it fails.
pub(crate) fn priced_in_usd() -> Value {
    priced_in("USD")
}

/// One sailing's `stateroomClassPricing` in a currency.
pub(crate) fn pricing(currency: &str) -> Value {
    json!([{
        "price": { "currency": { "code": currency } },
        "stateroomClass": { "id": "INTERIOR" }
    }])
}

/// The response's cruises.
pub(crate) fn cruises_mut(value: &mut Value) -> &mut Vec<Value> {
    value
        .pointer_mut("/data/cruiseSearch/results/cruises")
        .and_then(Value::as_array_mut)
        .expect("The response has its cruises")
}

/// One cruise's sailings.
pub(crate) fn sailings_mut(cruise: &mut Value) -> &mut Vec<Value> {
    cruise["sailings"]
        .as_array_mut()
        .expect("The cruise has its sailings")
}

/// The response's `total`.
pub(crate) fn set_total(value: &mut Value, total: u64) {
    value["data"]["cruiseSearch"]["results"]["total"] = json!(total);
}

/// A response with a status, headers and a body.
pub(crate) fn response(
    status: u16,
    headers: &[(&str, &str)],
    body: impl Into<Vec<u8>>,
) -> HttpResponse {
    let mut builder = http::Response::builder().status(status);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    builder.body(body.into()).expect("A valid response")
}

/// A `200` with the headers the recorded response had, and a JSON body.
pub(crate) fn json_200(body: &Value) -> HttpResponse {
    response(
        200,
        &[
            ("content-type", "application/json; charset=utf-8"),
            ("server", "istio-envoy"),
        ],
        serde_json::to_vec(body).expect("The value serialises"),
    )
}

/// A fake transport: it gives the one reply it was built with to every request, and keeps each
/// request it was given.
pub(crate) struct FakeFetch {
    reply: Result<HttpResponse, FetchError>,
    seen: RefCell<Vec<HttpRequest>>,
}

impl FakeFetch {
    /// A transport that answers with `response`.
    pub(crate) fn replying(response: HttpResponse) -> Self {
        Self {
            reply: Ok(response),
            seen: RefCell::new(Vec::new()),
        }
    }

    /// A transport whose request gets no response.
    pub(crate) fn failing(message: &str) -> Self {
        Self {
            reply: Err(FetchError(message.to_owned())),
            seen: RefCell::new(Vec::new()),
        }
    }

    /// A transport that serves a JSON body with a `200`, as the recorded response was served.
    pub(crate) fn serving(body: &Value) -> Self {
        Self::replying(json_200(body))
    }

    /// Every request it was given, in order.
    pub(crate) fn requests(&self) -> Vec<HttpRequest> {
        self.seen.borrow().clone()
    }
}

impl Fetch for FakeFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.seen.borrow_mut().push(request);
        self.reply.clone()
    }
}

/// Reads Terry's example search through `fetch`.
pub(crate) fn read_terrys_search(fetch: &FakeFetch) -> ProbeReport {
    celebrity::read(TERRY_URL, fetch, fetched_at()).expect("Terry's example search is readable")
}

/// Reads Terry's example search over a JSON body served with a `200`, and checks that exactly one
/// request was made.
pub(crate) fn read_body(body: &Value) -> ProbeReport {
    let fetch = FakeFetch::serving(body);
    let report = read_terrys_search(&fetch);
    assert_eq!(fetch.requests().len(), 1, "Exactly one request");
    report
}

/// Checks that a read failed for `reason` after exactly one request, with a detail sentence that
/// starts with a capital, and that it reported what it was given.
pub(crate) fn assert_failed(report: &ProbeReport, fetch: &FakeFetch, reason: FailureReason) {
    assert_eq!(report.verdict, Verdict::Failed(reason));
    assert_eq!(fetch.requests().len(), 1, "Exactly one request");
    assert_eq!(report.search_url, TERRY_URL);
    assert_eq!(report.request_url, GRAPH_URL);
    assert!(report.browser.is_none());
    assert!(
        report
            .detail
            .chars()
            .next()
            .is_some_and(|first| first.is_uppercase() || first.is_ascii_digit()),
        "The detail starts with a capital or a count: {:?}",
        report.detail,
    );
}

/// Reads over `fetch` and checks that the read failed for `reason`.
pub(crate) fn assert_read_fails(fetch: &FakeFetch, reason: FailureReason) -> ProbeReport {
    let report = read_terrys_search(fetch);
    assert_failed(&report, fetch, reason);
    report
}
