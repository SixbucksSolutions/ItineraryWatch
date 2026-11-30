//! The fake `Fetch`, the fixtures, the variant and page builders and the assertions every test
//! file of the adapter's suite shares.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;

use celebrity::{CelebrityAdapter, Fetch, FetchError, HttpRequest, HttpResponse};
use sailing::{
    Adapter, Date, Day, Failure, FailureReason, Port, ReadError, Sailing, Stop, TimeOfDay,
};
use serde_json::{Value, json};

/// Terry's example search, as given in the README.
pub(crate) const TERRY_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The value of `search=` in [`TERRY_URL`].
pub(crate) const TERRY_FILTERS: &str =
    "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";

/// The URL every search request goes to.
pub(crate) const GRAPH_URL: &str = "https://www.celebritycruises.com/cruises/graph";

/// Where each cruise of the recorded response is, from its start.
const CRUISES: &str = "/data/cruiseSearch/results/cruises";

/// A fixture's bytes, from `fixtures/celebrity/`.
pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// A fixture's text, from `fixtures/celebrity/`.
pub(crate) fn fixture_text(name: &str) -> String {
    String::from_utf8(fixture(name)).expect("The fixture is UTF-8")
}

/// The recorded response with each sailing's days, as it was recorded (E0.3-T01-S01): the base of
/// every variant a test builds, which changes one thing. Never saved to `fixtures/`.
pub(crate) fn recorded_days() -> Value {
    serde_json::from_slice(&fixture("recorded-graph-days-response.json"))
        .expect("The recorded response is JSON")
}

/// The older recorded response, which has no days and no ship names.
pub(crate) fn recorded_without_days() -> Value {
    serde_json::from_slice(&fixture("recorded-graph-response.json"))
        .expect("The recorded response is JSON")
}

/// The response's cruises.
pub(crate) fn cruises_mut(value: &mut Value) -> &mut Vec<Value> {
    value
        .pointer_mut(CRUISES)
        .and_then(Value::as_array_mut)
        .expect("The response has its cruises")
}

/// The response's `total`.
pub(crate) fn set_total(value: &mut Value, total: u64) {
    value["data"]["cruiseSearch"]["results"]["total"] = json!(total);
}

/// The first sailing of the response's `cruise`th cruise.
pub(crate) fn sailing_mut(value: &mut Value, cruise: usize) -> &mut Value {
    &mut cruises_mut(value)[cruise]["sailings"][0]
}

/// The days of the first sailing of the response's `cruise`th cruise: the sailing's own, never the
/// master sailing's.
pub(crate) fn days_mut(value: &mut Value, cruise: usize) -> &mut Vec<Value> {
    sailing_mut(value, cruise)["itinerary"]["days"]
        .as_array_mut()
        .expect("The sailing has its days")
}

/// Gives the `cruise`th cruise `nights` nights, and its first sailing the `nights + 1` days that
/// go with them: the sailing's own days cut short, or each missing day added as a day at sea, a
/// copy of the sailing's day 2 with its number.
pub(crate) fn set_nights_and_days(value: &mut Value, cruise: usize, nights: u64) {
    cruises_mut(value)[cruise]["masterSailing"]["itinerary"]["sailingNights"] = json!(nights);
    let days = days_mut(value, cruise);
    let wanted = usize::try_from(nights).expect("A small number") + 1;
    days.truncate(wanted);
    while days.len() < wanted {
        let mut sea = days[1].clone();
        sea["number"] = json!(days.len() + 1);
        days.push(sea);
    }
}

/// One day of the Eclipse cruise (the first), counted from 0: day 1 is `0`.
pub(crate) fn eclipse_day_mut(value: &mut Value, index: usize) -> &mut Value {
    &mut days_mut(value, 0)[index]
}

/// Removes the value `pointer` points to, which MUST exist.
pub(crate) fn remove_at(value: &mut Value, pointer: &str) {
    let (parent, key) = pointer.rsplit_once('/').expect("A pointer with a parent");
    let parent = value
        .pointer_mut(parent)
        .unwrap_or_else(|| panic!("{parent} exists"));
    match parent {
        Value::Object(map) => {
            map.remove(key).unwrap_or_else(|| panic!("{key} exists"));
        }
        Value::Array(list) => {
            list.remove(key.parse::<usize>().expect("An index"));
        }
        other => panic!("{other} has no children"),
    }
}

/// Sets the value `pointer` points to, which MUST exist.
pub(crate) fn set_at(value: &mut Value, pointer: &str, new: Value) {
    *value
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("{pointer} exists")) = new;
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
    json_200_text(&serde_json::to_string(body).expect("The value serialises"))
}

/// A `200` with the headers the recorded response had, and a body as given.
pub(crate) fn json_200_text(body: &str) -> HttpResponse {
    response(
        200,
        &[
            ("content-type", "application/json; charset=utf-8"),
            ("server", "istio-envoy"),
        ],
        body,
    )
}

/// What a fetch gives: a response, or no response.
pub(crate) type Reply = Result<HttpResponse, FetchError>;

/// A fake transport: it gives each request the next reply it was built with, the last one again
/// when the requests outnumber the replies, and keeps each request it was given. The tests count
/// the requests, so a read that asks for a page too many shows.
pub(crate) struct FakeFetch {
    replies: Vec<Reply>,
    seen: RefCell<Vec<HttpRequest>>,
}

impl FakeFetch {
    /// A transport that answers every request with `response`.
    pub(crate) fn replying(response: HttpResponse) -> Self {
        Self::scripted(vec![Ok(response)])
    }

    /// A transport that serves a JSON body with a `200` to every request.
    pub(crate) fn serving(body: &Value) -> Self {
        Self::replying(json_200(body))
    }

    /// A transport whose every request gets no response.
    pub(crate) fn failing(message: &str) -> Self {
        Self::scripted(vec![Err(FetchError(message.to_owned()))])
    }

    /// A transport that serves each JSON body, one a request, with a `200`.
    pub(crate) fn serving_pages(bodies: &[Value]) -> Self {
        Self::scripted(bodies.iter().map(|body| Ok(json_200(body))).collect())
    }

    /// A transport that gives these replies, one a request.
    pub(crate) fn scripted(replies: Vec<Reply>) -> Self {
        assert!(!replies.is_empty(), "A transport needs a reply");
        Self {
            replies,
            seen: RefCell::new(Vec::new()),
        }
    }

    /// Every request it was given, in order.
    pub(crate) fn requests(&self) -> Vec<HttpRequest> {
        self.seen.borrow().clone()
    }

    /// The number of requests it was given.
    pub(crate) fn count(&self) -> usize {
        self.seen.borrow().len()
    }

    /// The `skip` of each request it was given, in order.
    pub(crate) fn skips(&self) -> Vec<u64> {
        self.requests()
            .iter()
            .map(|request| {
                body_of(request)["variables"]["pagination"]["skip"]
                    .as_u64()
                    .expect("The request has its skip")
            })
            .collect()
    }
}

impl Fetch for FakeFetch {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let number = self.seen.borrow().len();
        self.seen.borrow_mut().push(request);
        self.replies[number.min(self.replies.len() - 1)].clone()
    }
}

/// A request's body as JSON.
pub(crate) fn body_of(request: &HttpRequest) -> Value {
    serde_json::from_slice(request.body()).expect("The request body is JSON")
}

/// One request header's value.
pub(crate) fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

/// Reads a search through the adapter, over `fetch`.
pub(crate) fn read(url: &str, fetch: &FakeFetch) -> Result<Vec<Sailing>, ReadError> {
    CelebrityAdapter.read(url, fetch)
}

/// Reads Terry's example search over `fetch`.
pub(crate) fn read_terrys_search(fetch: &FakeFetch) -> Result<Vec<Sailing>, ReadError> {
    read(TERRY_URL, fetch)
}

/// Reads Terry's example search over a JSON body served to every request, and checks that exactly
/// one request was made.
pub(crate) fn read_body(body: &Value) -> Vec<Sailing> {
    let fetch = FakeFetch::serving(body);
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 1, "Exactly one request");
    sailings
}

/// Checks that `result` is a failed read for `reason`, with a detail that is a sentence starting
/// with a capital (or a count, as AGENTS.md allows), and gives the failure.
pub(crate) fn expect_failure(
    result: Result<Vec<Sailing>, ReadError>,
    reason: FailureReason,
) -> Failure {
    match result {
        Err(ReadError::Failed(failure)) => {
            assert_eq!(failure.reason, reason, "{}", failure.detail);
            assert!(
                failure
                    .detail
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_uppercase() || first.is_ascii_digit()),
                "The detail starts with a capital, or with a count: {:?}",
                failure.detail,
            );
            failure
        }
        other => panic!("Expected a failed read for {reason:?}, got {other:?}"),
    }
}

/// Reads Terry's search over `fetch`, and checks that the read failed for `reason` after exactly
/// `requests` requests.
pub(crate) fn assert_fails_after(
    fetch: &FakeFetch,
    reason: FailureReason,
    requests: usize,
) -> Failure {
    let failure = expect_failure(read_terrys_search(fetch), reason);
    assert_eq!(fetch.count(), requests, "The requests made");
    failure
}

/// Reads Terry's search over `fetch`, and checks that the read failed for `reason` after exactly
/// one request.
pub(crate) fn assert_fails(fetch: &FakeFetch, reason: FailureReason) -> Failure {
    assert_fails_after(fetch, reason, 1)
}

/// Builds a variant of the recorded response with days, by changing it, and checks that reading it
/// fails for `reason` after one request.
pub(crate) fn assert_variant_fails(
    change: impl FnOnce(&mut Value),
    reason: FailureReason,
) -> Failure {
    let mut value = recorded_days();
    change(&mut value);
    assert_fails(&FakeFetch::serving(&value), reason)
}

/// A date, `YYYY-MM-DD`.
pub(crate) fn date(text: &str) -> Date {
    text.parse().expect("A real date")
}

/// A time of day, `HH:MM`.
pub(crate) fn time(text: &str) -> TimeOfDay {
    text.parse().expect("A real time")
}

/// A port stop with its times, each `HH:MM` or absent.
pub(crate) fn port(name: &str, arrival: Option<&str>, departure: Option<&str>) -> Stop {
    Stop::Port(Port {
        name: name.to_owned(),
        arrival: arrival.map(time),
        departure: departure.map(time),
    })
}

/// A day of one or more stops.
pub(crate) fn day(on: &str, stops: Vec<Stop>) -> Day {
    Day::new(date(on), stops).expect("A valid day")
}

/// A day at sea.
pub(crate) fn sea_day(on: &str) -> Day {
    Day::at_sea(date(on))
}

/// The ship name of the `index`th cruise [`cruise_n`] makes: one ship for each 31 cruises.
pub(crate) fn ship_n(index: usize) -> String {
    format!("Celebrity Test {}", index / 31)
}

/// The start date of the `index`th cruise [`cruise_n`] makes, inside the search's window: one day
/// of January 2028 for each cruise, from the 1st to the 31st, and then again.
pub(crate) fn start_n(index: usize) -> String {
    format!("2028-01-{:02}", 1 + index % 31)
}

/// The `index`th cruise of a made-up run: a copy of one of the recorded cruises, in turn, with its
/// own ids, ship name and start date, so that no two of them are the same sailing. Its days stay
/// valid, since each day's date comes from the start date.
pub(crate) fn cruise_n(index: usize) -> Value {
    let mut recorded = recorded_days();
    let mut cruise = cruises_mut(&mut recorded)[index % 6].take();
    cruise["id"] = json!(format!("TEST-{index}"));
    cruise["masterSailing"]["itinerary"]["ship"]["name"] = json!(ship_n(index));
    cruise["sailings"][0]["id"] = json!(format!("TEST-{index}_{}", start_n(index)));
    cruise["sailings"][0]["startDate"] = json!(start_n(index));
    cruise
}

/// One page of a made-up run: the recorded response, holding the cruises `held` of the run and
/// saying `total`.
pub(crate) fn page_of(total: u64, held: Range<usize>) -> Value {
    let mut value = recorded_days();
    *cruises_mut(&mut value) = held.map(cruise_n).collect();
    set_total(&mut value, total);
    value
}

/// The pages of a made-up run of `total` cruises, 24 to a page, the last holding what is left.
pub(crate) fn pages_of(total: usize) -> Vec<Value> {
    (0..total)
        .step_by(24)
        .map(|first| page_of(total as u64, first..(first + 24).min(total)))
        .collect()
}

/// Checks that `sailings` are the made-up cruises `held`, in order, by ship, departure and the
/// itinerary of the recorded cruise each copies.
pub(crate) fn assert_run(sailings: &[Sailing], held: Range<usize>) {
    let codes = [
        "EC12D059", "EC12D058", "AT11D098", "AT11C026", "AT10D099", "EC09D138",
    ];
    assert_eq!(sailings.len(), held.len(), "The records held");
    for (sailing, index) in sailings.iter().zip(held) {
        assert_eq!(sailing.ship, ship_n(index), "Cruise {index}'s ship");
        assert_eq!(
            sailing.departure,
            date(&start_n(index)),
            "Cruise {index}'s departure"
        );
        assert_eq!(
            sailing.itinerary.code,
            codes[index % 6],
            "Cruise {index}'s itinerary"
        );
    }
}
