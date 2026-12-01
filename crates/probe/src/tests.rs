//! The probe's tests, over fakes only: no test makes a request to a cruise line.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use norwegian::{Clock, MonotonicClock, NorwegianAdapter};
use report::{CruiseLine, FailureReason};
use sailing::Adapter;
use serde_json::{Value, json};

use crate::{
    CELEBRITY_SEARCH_URL, CelebrityRead, LineError, LineOutcome, NORWEGIAN_SEARCH_URL,
    NorwegianRead, read_both, read_celebrity, read_norwegian,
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

/// A recorded Norwegian fixture, from `fixtures/norwegian/`, parsed.
fn norwegian_fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/norwegian")
        .join(name);
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("{name} is not JSON: {error}"))
}

/// The recorded search of 2026-11-30 cut to Norwegian Joy's itinerary, with `total` 1.
fn joy_search() -> Value {
    let mut search = norwegian_fixture("recorded-2026-11-30-search.json");
    let joy = search["itineraries"]
        .as_array()
        .expect("The search lists itineraries")
        .iter()
        .find(|itinerary| itinerary["code"] == JOY_CODE)
        .expect("The recorded search lists Joy")
        .clone();
    search["total"] = json!(1);
    search["itineraries"] = json!([joy]);
    search
}

/// Norwegian Joy's itinerary code in the recorded search.
const JOY_CODE: &str = "JOY9MIANASCBRORJWILFMHMIA";

/// What a fake Norwegian transport does.
#[derive(Clone)]
enum Site {
    /// Every request fails before any response.
    Down,
    /// Serves Joy's recorded search, sailings and events, with the search's market header set to
    /// this country.
    Serving(&'static str),
}

/// A transport for the Norwegian line that counts and keeps each request, and serves the
/// recorded responses of one itinerary, each with its own cache values.
#[derive(Clone)]
struct Ncl {
    site: Site,
    calls: Arc<AtomicUsize>,
    seen: Arc<Mutex<Vec<sailing::HttpRequest>>>,
}

impl Ncl {
    fn new(site: Site) -> Self {
        Self {
            site,
            calls: Arc::default(),
            seen: Arc::default(),
        }
    }

    /// A transport on which every request fails before any response.
    fn down() -> Self {
        Self::new(Site::Down)
    }

    /// A transport that serves Joy's recorded responses for the US market.
    fn serving() -> Self {
        Self::new(Site::Serving("us"))
    }

    /// The number of requests made.
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// The requests made, in order.
    fn seen(&self) -> Vec<sailing::HttpRequest> {
        self.seen.lock().expect("The lock is not poisoned").clone()
    }
}

impl sailing::Fetch for Ncl {
    fn fetch(
        &self,
        request: sailing::HttpRequest,
    ) -> Result<sailing::HttpResponse, sailing::FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let url = request.uri().to_string();
        self.seen
            .lock()
            .expect("The lock is not poisoned")
            .push(request);
        let Site::Serving(country) = &self.site else {
            return Err(sailing::FetchError(Fake::no_response()));
        };
        let (body, cache, upstream) = if url.contains("/api/v2/vacations/search") {
            (joy_search(), "HIT", None)
        } else if url.contains("/api/vacations/sailings/") {
            (
                norwegian_fixture("recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.json"),
                "REVALIDATE",
                Some("156"),
            )
        } else if url.contains("/api/vacations/events/") {
            (
                norwegian_fixture(
                    "recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json",
                ),
                "MISS",
                Some("92"),
            )
        } else {
            panic!("The read asked for {url}, which no test served.");
        };
        let mut response = sailing::HttpResponse::new(body.to_string().into_bytes());
        let headers = response.headers_mut();
        let header = |text: &str| text.parse().expect("A valid header value");
        headers.insert("content-type", header("application/json"));
        headers.insert("x-nclh-country", header(country));
        headers.insert("server-timing", header(&format!("cdn-cache; desc={cache}")));
        if let Some(upstream) = upstream {
            headers.insert("x-envoy-upstream-service-time", header(upstream));
        }
        Ok(response)
    }
}

/// A clock that says the whole deadline has gone by from its second reading on.
struct SpentClock(AtomicUsize);

impl Clock for SpentClock {
    fn now(&self) -> Duration {
        if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
            Duration::ZERO
        } else {
            norwegian::DEADLINE
        }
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
        LineOutcome::Failed { reason, detail } => {
            assert_eq!(*reason, FailureReason::Unreachable);
            assert!(detail.starts_with(char::is_uppercase), "{detail}");
        }
        other @ LineOutcome::Read { .. } => panic!("Expected a failed read, got {other:?}"),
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

/// The Norwegian read of the fixed search over `fetch`, which MUST return, on the real clock.
fn read_fixed_norwegian(fetch: &Ncl) -> NorwegianRead {
    read_norwegian(
        NORWEGIAN_SEARCH_URL,
        Ok(fetch.clone()),
        &MonotonicClock::new(),
        read_at(),
    )
    .expect("The fixed Norwegian search is one the adapter reads")
}

#[test]
fn the_norwegian_search_is_a_us_market_search_its_adapter_accepts() {
    assert_eq!(
        NorwegianAdapter
            .canonical_search(NORWEGIAN_SEARCH_URL)
            .as_deref(),
        Ok("norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14")
    );
    let fetch = Ncl::down();
    let read = read_fixed_norwegian(&fetch);
    assert_eq!(read.requests, 1);
    let seen = fetch.seen();
    let request = seen.first().expect("One request");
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

#[test]
fn a_recorded_norwegian_sailing_is_read_with_its_days_in_three_requests() {
    let fetch = Ncl::serving();
    let read = read_fixed_norwegian(&fetch);

    assert_eq!(read.search_url, NORWEGIAN_SEARCH_URL);
    assert_eq!(read.read_at, "2026-11-29T15:54:07Z");
    assert_eq!(read.requests, 3, "The search, Joy's sailings, Joy's events");
    assert_eq!(fetch.calls(), 3);
    let sailings = read.outcome.sailings().expect("The search is read");
    assert_eq!(sailings.len(), 1);
    let joy = &sailings[0];
    assert_eq!(joy.cruise_line, CruiseLine::Norwegian);
    assert_eq!(joy.ship, "Norwegian Joy");
    assert_eq!(joy.departure.to_string(), "2028-01-31");
    assert_eq!(joy.itinerary.code, JOY_CODE);
    assert_eq!(joy.days.len(), 10, "Each day of the sailing is read");
    assert_eq!(read.extra.dropped_outside_months, 0);

    let cache: Vec<_> = read
        .extra
        .responses
        .iter()
        .map(|cache| {
            (
                cache.cdn_cache.as_deref(),
                cache.upstream_service_time.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        cache,
        [
            (Some("HIT"), None),
            (Some("REVALIDATE"), Some("156")),
            (Some("MISS"), Some("92")),
        ],
        "Each response's cache values, in request order"
    );
    let urls: Vec<_> = fetch
        .seen()
        .iter()
        .map(|request| request.uri().to_string())
        .collect();
    let cached: Vec<_> = read.extra.responses.iter().map(|c| c.url.clone()).collect();
    assert_eq!(cached, urls, "Each cache entry is its request's URL");

    let json = serde_json::to_value(&read).expect("The read is JSON");
    assert_eq!(json.pointer("/outcome"), Some(&Value::from("read")));
    assert_eq!(
        json.pointer("/sailings/0"),
        Some(&serde_json::to_value(joy).expect("A sailing is JSON")),
        "Each sailing is in the sailing crate's own JSON"
    );
    assert_eq!(
        json.pointer("/responses/1"),
        Some(&json!({
            "url": urls[1],
            "cdnCache": "REVALIDATE",
            "upstreamServiceTime": "156",
        }))
    );
    assert_eq!(
        json.pointer("/responses/0/upstreamServiceTime"),
        Some(&Value::Null)
    );
    assert_eq!(json.pointer("/droppedOutsideMonths"), Some(&Value::from(0)));
}

#[test]
fn a_norwegian_read_that_fails_is_an_outcome_with_its_cache_values() {
    let fetch = Ncl::new(Site::Serving("gb"));
    let read = read_fixed_norwegian(&fetch);

    assert_eq!(read.requests, 1, "A failing read makes no further request");
    assert_eq!(fetch.calls(), 1);
    match &read.outcome {
        LineOutcome::Failed { reason, detail } => {
            assert_eq!(*reason, FailureReason::OtherMarket);
            assert!(detail.starts_with(char::is_uppercase), "{detail}");
        }
        other @ LineOutcome::Read { .. } => panic!("Expected a failed read, got {other:?}"),
    }
    assert_eq!(
        read.extra.responses.len(),
        1,
        "The one response that came back"
    );
    assert_eq!(read.extra.responses[0].cdn_cache.as_deref(), Some("HIT"));
    let json = serde_json::to_value(&read).expect("The read is JSON");
    assert_eq!(json.pointer("/outcome"), Some(&Value::from("failed")));
    assert_eq!(json.pointer("/reason"), Some(&Value::from("other_market")));
    assert_eq!(json.pointer("/sailings"), None);
}

#[test]
fn a_norwegian_search_that_gets_no_response_is_a_failed_outcome_with_no_cache_values() {
    let fetch = Ncl::down();
    let read = read_fixed_norwegian(&fetch);

    assert_eq!(read.requests, 1, "A request with no response is counted");
    assert_eq!(read.outcome.reason(), Some(FailureReason::Unreachable));
    assert_eq!(read.extra.responses, []);
}

#[test]
fn a_norwegian_read_whose_deadline_has_run_out_is_incomplete_and_makes_no_request() {
    let fetch = Ncl::serving();
    let read = read_norwegian(
        NORWEGIAN_SEARCH_URL,
        Ok(fetch.clone()),
        &SpentClock(AtomicUsize::new(0)),
        read_at(),
    )
    .expect("The adapter returned");

    assert_eq!(read.outcome.reason(), Some(FailureReason::Incomplete));
    assert_eq!(read.requests, 0);
    assert_eq!(fetch.calls(), 0);
}

#[test]
fn a_norwegian_client_that_cannot_be_built_is_an_error_and_fetches_nothing() {
    let error = read_norwegian::<Ncl>(
        NORWEGIAN_SEARCH_URL,
        Err(sailing::FetchError(
            "The client could not be built: no TLS.".to_owned(),
        )),
        &MonotonicClock::new(),
        read_at(),
    )
    .expect_err("No client, no read");
    assert_eq!(
        error,
        LineError {
            line: CruiseLine::Norwegian,
            search_url: NORWEGIAN_SEARCH_URL.to_owned(),
            error: "The client could not be built: no TLS.".to_owned(),
        }
    );
}

#[tokio::test]
async fn both_lines_are_read_once_and_each_has_its_place() {
    let celebrity = Fake::unreachable();
    let norwegian = Ncl::down();
    let (celebrity_fetch, norwegian_fetch) = (celebrity.clone(), norwegian.clone());
    let response = read_both(
        move || read_celebrity(CELEBRITY_SEARCH_URL, Ok(celebrity_fetch), read_at()),
        move || {
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                Ok(norwegian_fetch),
                &MonotonicClock::new(),
                read_at(),
            )
        },
    )
    .await;

    assert_eq!(response.errors, []);
    let read = response.celebrity.expect("Celebrity's adapter returned");
    assert_eq!(read.outcome.reason(), Some(FailureReason::Unreachable));
    assert_eq!(read.requests, 1);
    let read = response.norwegian.expect("Norwegian's adapter returned");
    assert_eq!(read.outcome.reason(), Some(FailureReason::Unreachable));
    assert_eq!(read.requests, 1);
    // One request each: an unreachable first page ends Celebrity's read, and an unreachable
    // Norwegian search makes no sailings call.
    assert_eq!(celebrity.calls(), 1);
    assert_eq!(norwegian.calls(), 1);
}

#[tokio::test]
async fn the_response_is_written_as_celebrity_norwegian_and_errors() {
    let response = read_both(
        || read_celebrity(CELEBRITY_SEARCH_URL, Ok(Fake::unreachable()), read_at()),
        || {
            read_norwegian::<Ncl>(
                NORWEGIAN_SEARCH_URL,
                Err(sailing::FetchError(
                    "The client could not be built: no TLS.".to_owned(),
                )),
                &MonotonicClock::new(),
                read_at(),
            )
        },
    )
    .await;
    let json = serde_json::to_value(&response).expect("The response is JSON");
    let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
    assert_eq!(keys, ["celebrity", "errors", "norwegian"]);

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
    assert_eq!(json.get("norwegian"), Some(&Value::Null));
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
        ["outcome", "readAt", "requests", "sailings", "searchUrl"],
        "Celebrity's read has no cache values"
    );

    let read = read_fixed_norwegian(&Ncl::serving());
    let json = serde_json::to_value(&read).expect("The read is JSON");
    let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
    assert_eq!(
        keys,
        [
            "droppedOutsideMonths",
            "outcome",
            "readAt",
            "requests",
            "responses",
            "sailings",
            "searchUrl"
        ]
    );
    let read = read_fixed_norwegian(&Ncl::down());
    let json = serde_json::to_value(&read).expect("The read is JSON");
    let keys: Vec<&String> = json.as_object().expect("An object").keys().collect();
    assert_eq!(
        keys,
        [
            "detail",
            "droppedOutsideMonths",
            "outcome",
            "readAt",
            "reason",
            "requests",
            "responses",
            "searchUrl"
        ],
        "A failed Norwegian read still has its cache values"
    );
}

#[test]
fn a_search_url_an_adapter_refuses_is_an_error_and_fetches_nothing() {
    let fetch = Fake::unreachable();
    let ncl = Ncl::down();
    let celebrity = read_celebrity(
        "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
        Ok(fetch.clone()),
        read_at(),
    );
    let norwegian = read_norwegian(
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=10-14",
        Ok(ncl.clone()),
        &MonotonicClock::new(),
        read_at(),
    );
    for (error, line) in [
        (
            celebrity.expect_err("The adapter refuses the URL"),
            CruiseLine::Celebrity,
        ),
        (
            norwegian.expect_err("The adapter refuses the URL"),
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
    assert_eq!(ncl.calls(), 0);
}

#[tokio::test]
async fn a_refused_celebrity_url_is_null_with_an_error_and_zero_requests() {
    let fetch = Fake::unreachable();
    let celebrity_fetch = fetch.clone();
    let refused = "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";
    let response = read_both(
        move || read_celebrity(refused, Ok(celebrity_fetch), read_at()),
        || {
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                Ok(Ncl::down()),
                &MonotonicClock::new(),
                read_at(),
            )
        },
    )
    .await;
    assert_eq!(response.celebrity, None);
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].line, CruiseLine::Celebrity);
    assert_eq!(response.errors[0].search_url, refused);
    assert!(response.norwegian.is_some());
    assert_eq!(fetch.calls(), 0);
    let json = serde_json::to_value(&response).expect("The response is JSON");
    assert_eq!(json.get("celebrity"), Some(&Value::Null));
}

#[tokio::test]
async fn a_celebrity_read_that_panics_is_an_error_and_norwegian_still_has_its_outcome() {
    let response = read_both(
        || panic!("A fake read that panics"),
        || {
            read_norwegian(
                NORWEGIAN_SEARCH_URL,
                Ok(Ncl::serving()),
                &MonotonicClock::new(),
                read_at(),
            )
        },
    )
    .await;
    assert_eq!(response.celebrity, None);
    let read = response.norwegian.expect("Norwegian's adapter returned");
    assert_eq!(read.outcome.sailings().map(<[_]>::len), Some(1));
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
    assert_eq!(response.norwegian, None);
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].line, CruiseLine::Norwegian);
    assert_eq!(response.errors[0].search_url, NORWEGIAN_SEARCH_URL);
    assert!(
        response.errors[0]
            .error
            .starts_with("The Norwegian read stopped before the adapter returned: "),
        "{}",
        response.errors[0].error
    );
}
