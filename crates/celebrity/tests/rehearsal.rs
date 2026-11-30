//! The rehearsal's four responses (E0.4-T01-S04), through the adapter over a fake `Fetch`: what
//! each step reads as, so that a change to a file, or to the adapter, that alters what the
//! rehearsal shows fails here. No test reaches the network.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use std::cell::Cell;
use std::path::PathBuf;

use celebrity::{CelebrityAdapter, Fetch, FetchError, HttpRequest, HttpResponse};
use sailing::{Adapter, FailureReason, ReadError, Sailing, SailingKey, Stop, TimeOfDay};

/// Terry's example search, as the rehearsal's search.
const SEARCH_URL: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// A fake transport that answers every request with one `200` JSON body, and counts them.
struct Serving {
    body: Vec<u8>,
    requests: Cell<usize>,
}

impl Fetch for Serving {
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.requests.set(self.requests.get() + 1);
        Ok(http::Response::builder()
            .status(200)
            .header("content-type", "application/json; charset=utf-8")
            .header("server", "istio-envoy")
            .body(self.body.clone())
            .expect("A valid response"))
    }
}

/// A fixture's bytes, from `fixtures/celebrity/`.
fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// What the adapter reads from a fixture of the rehearsal folder. Every step is one page, so the
/// adapter MUST make exactly one request for it.
fn read(file: &str) -> Result<Vec<Sailing>, ReadError> {
    let serving = Serving {
        body: fixture(&format!("rehearsal/{file}")),
        requests: Cell::new(0),
    };
    let result = CelebrityAdapter.read(SEARCH_URL, &serving);
    assert_eq!(serving.requests.get(), 1, "{file} is read in one request");
    result
}

fn read_ok(file: &str) -> Vec<Sailing> {
    read(file).unwrap_or_else(|error| panic!("{file} reads: {error:?}"))
}

/// A sailing's ship and departure, such as "Celebrity Eclipse 2028-01-17".
fn named(sailing: &Sailing) -> String {
    format!("{} {}", sailing.ship, sailing.departure)
}

fn departing(sailings: &[Sailing], ship: &str, date: &str) -> Option<Sailing> {
    sailings
        .iter()
        .find(|sailing| named(sailing) == format!("{ship} {date}"))
        .cloned()
}

/// The keys in `of` that are not in `against`, in `of`'s order.
fn keys_not_in(of: &[Sailing], against: &[Sailing]) -> Vec<String> {
    let held: Vec<SailingKey> = against.iter().map(Sailing::key).collect();
    of.iter()
        .filter(|sailing| !held.contains(&sailing.key()))
        .map(named)
        .collect()
}

#[test]
fn step_1_is_the_recorded_response_byte_for_byte_and_lists_six_sailings() {
    assert_eq!(
        fixture("rehearsal/step-1-baseline.json"),
        fixture("recorded-graph-days-response.json")
    );
    let names: Vec<String> = read_ok("step-1-baseline.json").iter().map(named).collect();
    // In the response's order, as the README lists them.
    assert_eq!(
        names,
        [
            "Celebrity Eclipse 2028-01-17",
            "Celebrity Eclipse 2028-01-05",
            "Celebrity Ascent 2028-01-24",
            "Celebrity Ascent 2028-01-03",
            "Celebrity Ascent 2028-01-14",
            "Celebrity Eclipse 2028-01-29",
        ]
    );
}

#[test]
fn step_2_changes_one_sailing_adds_one_and_removes_one() {
    let step_1 = read_ok("step-1-baseline.json");
    let step_2 = read_ok("step-2-changed-added-removed.json");
    assert_eq!(step_2.len(), 6);
    assert_eq!(
        keys_not_in(&step_2, &step_1),
        ["Celebrity Eclipse 2028-01-08"]
    );
    assert_eq!(
        keys_not_in(&step_1, &step_2),
        ["Celebrity Eclipse 2028-01-05"]
    );
    let changed: Vec<String> = step_2
        .iter()
        .filter_map(|after| {
            let before = step_1.iter().find(|before| before.key() == after.key())?;
            (before != after).then(|| named(after))
        })
        .collect();
    assert_eq!(changed, ["Celebrity Eclipse 2028-01-17"]);

    // The one difference is Oranjestad's departure, 11:00pm before and 10:00pm after.
    let before = departing(&step_1, "Celebrity Eclipse", "2028-01-17").expect("It is in step 1");
    let after = departing(&step_2, "Celebrity Eclipse", "2028-01-17").expect("It is in step 2");
    let differing: Vec<_> = before
        .days
        .iter()
        .zip(&after.days)
        .filter(|(before, after)| before != after)
        .collect();
    assert_eq!(differing.len(), 1);
    let (Stop::Port(was), Stop::Port(is)) =
        (&differing[0].0.stops()[0], &differing[0].1.stops()[0])
    else {
        panic!("The changed day is a port day");
    };
    assert_eq!(was.name, "Oranjestad, Aruba");
    assert_eq!(was.departure, TimeOfDay::new(23, 0));
    assert_eq!(is.departure, TimeOfDay::new(22, 0));
    assert_eq!(
        (was.arrival, was.name.as_str()),
        (is.arrival, is.name.as_str())
    );
}

#[test]
fn step_3_fails_as_another_market_and_lists_nothing() {
    match read("step-3-other-market.json") {
        Err(ReadError::Failed(failure)) => assert_eq!(failure.reason, FailureReason::OtherMarket),
        other => panic!("Expected an `other_market` failure, got {other:?}"),
    }
}

#[test]
fn step_4_is_step_2_byte_for_byte_and_reads_the_same() {
    assert_eq!(
        fixture("rehearsal/step-4-same-as-step-2.json"),
        fixture("rehearsal/step-2-changed-added-removed.json")
    );
    assert_eq!(
        read_ok("step-4-same-as-step-2.json"),
        read_ok("step-2-changed-added-removed.json")
    );
}
