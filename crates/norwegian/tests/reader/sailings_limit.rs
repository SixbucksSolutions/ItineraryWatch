//! The Norwegian reader makes at most 3 sailings requests, whatever the search holds (D23).

use norwegian::read;
use serde_json::Value;

use crate::common::{FakeFetch, Reply, SEARCH_URL, fetched_at, recorded_search};

/// A search holding the first `held` itineraries of the recorded one, then copies of the last, with
/// other codes, up to `total`.
fn search_of(total: usize) -> Reply {
    let mut search = recorded_search();
    let original: Vec<Value> = search["itineraries"]
        .as_array()
        .expect("Itineraries")
        .clone();
    let mut itineraries: Vec<Value> = Vec::new();
    for index in 0..total {
        let mut itinerary = original[index % original.len()].clone();
        if index >= original.len() {
            itinerary["code"] = Value::String(format!("EXTRA{index}"));
        }
        itineraries.push(itinerary);
    }
    search["itineraries"] = Value::Array(itineraries);
    search["total"] = Value::from(total);
    Reply::search_json(&search)
}

#[test]
fn a_search_of_24_itineraries_still_makes_only_3_sailings_requests() {
    let fake = FakeFetch::recorded().search(search_of(24));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(fake.sailings_requests().len(), 3);
    assert_eq!(fake.requests().len(), 4);
    assert_eq!(report.subrequests.len(), 3);
    assert_eq!(report.count.expect("A count").value, 24);
}

#[test]
fn a_search_of_exactly_3_itineraries_makes_3_sailings_requests() {
    let fake = FakeFetch::recorded().search(search_of(3));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(fake.sailings_requests().len(), 3);
}

#[test]
fn a_search_of_2_itineraries_makes_2_sailings_requests() {
    let fake = FakeFetch::recorded().search(search_of(2));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(fake.sailings_requests().len(), 2);
    assert_eq!(report.subrequests.len(), 2);
    assert_eq!(report.results.expect("Results").len(), 2);
}

#[test]
fn a_search_of_1_itinerary_makes_1_sailings_request() {
    let fake = FakeFetch::recorded().search(search_of(1));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(fake.sailings_requests().len(), 1);
    assert_eq!(report.results.expect("Results").len(), 1);
}

#[test]
fn the_sailings_requests_are_never_repeated_for_one_itinerary() {
    let fake = FakeFetch::recorded().search(search_of(24));
    read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    let mut paths: Vec<String> = fake
        .sailings_requests()
        .iter()
        .map(|request| request.uri().path().to_owned())
        .collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 3);
}
