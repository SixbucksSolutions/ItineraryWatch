//! A refused check makes no request and stores nothing: a day already checked, a day not after
//! the last successful check, and a URL that is not a search the adapter reads.

use checker::CheckError;
use history::MemoryStore;

use crate::common::{
    FakeFetch, Rehearsal, TERRY, check, check_ok, day, digest, id_of, rehearsal_keys,
};

/// Every URL the Celebrity adapter refuses as not a search, from its own tests, and a bad sort.
const NOT_SEARCHES: [&str; 22] = [
    "http://www.celebritycruises.com/cruises?search=nights:7",
    "https://www.royalcaribbean.com/cruises?search=nights:7",
    "https://celebritycruises.com/cruises?search=nights:7",
    "https://www.celebritycruises.com:8443/cruises?search=nights:7",
    "https://user@www.celebritycruises.com/cruises?search=nights:7",
    "https://www.celebritycruises.com/gb/cruises?search=nights:7",
    "https://www.celebritycruises.com/cruises",
    "https://www.celebritycruises.com/cruises?search=",
    "https://www.celebritycruises.com/cruises?utm_source=x&gclid=y",
    "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
    "https://www.celebritycruises.com/cruises?search=nights:7&currency=GBP",
    "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR&currency=GBP",
    "https://www.celebritycruises.com/cruises?search=nights:7&search=nights:8",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=bogus",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=by:NIGHTS|order:",
    "https://www.celebritycruises.com/cruises?search=nights:7&sort=order:DESC",
    "https://www.celebritycruises.com/cruises?search=nights",
    "https://www.celebritycruises.com/cruises?search=nights:lte7",
    "https://www.celebritycruises.com/cruises?search=nights:9~7",
    "https://www.celebritycruises.com/cruises?search=startDate:2028-01",
    "https://www.celebritycruises.com/cruises?search=nights:7|nights:8",
    "not a url",
];

#[test]
fn a_second_check_of_the_same_day_is_refused_before_any_request() {
    let (mut rehearsal, _) = Rehearsal::through(2);
    let before = rehearsal.digest();
    let fetch = FakeFetch::never();

    let result = check(&mut rehearsal.store, TERRY, &fetch, 2);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { day: checked }) if *checked == day(2)),
        "Expected AlreadyChecked for day 2, got {result:?}"
    );
    assert_eq!(fetch.calls(), 0, "No request was made");
    assert_eq!(rehearsal.digest(), before, "Nothing more was stored");
}

#[test]
fn a_day_of_a_failed_check_is_checked_too() {
    let (mut rehearsal, _) = Rehearsal::through(3);
    let before = rehearsal.digest();
    let fetch = FakeFetch::never();

    let result = check(&mut rehearsal.store, TERRY, &fetch, 3);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { day: checked }) if *checked == day(3)),
        "Expected AlreadyChecked for day 3, got {result:?}"
    );
    assert_eq!(rehearsal.digest(), before);
}

#[test]
fn a_day_before_the_last_successful_check_is_refused_before_any_request() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    check_ok(
        &mut store,
        TERRY,
        &FakeFetch::serving_fixture("rehearsal/step-1-baseline.json"),
        5,
    );
    let before = digest(&store, &id, &rehearsal_keys());

    for earlier in [4, 3, 1] {
        let fetch = FakeFetch::never();
        let result = check(&mut store, TERRY, &fetch, earlier);
        assert!(
            matches!(
                &result,
                Err(CheckError::NotAfterLastSuccess { day: refused, last_success })
                    if *refused == day(earlier) && *last_success == day(5)
            ),
            "Expected NotAfterLastSuccess for day {earlier}, got {result:?}"
        );
        assert_eq!(fetch.calls(), 0, "No request for day {earlier}");
        assert_eq!(
            digest(&store, &id, &rehearsal_keys()),
            before,
            "Day {earlier}"
        );
    }
}

#[test]
fn the_day_of_the_last_successful_check_is_refused_as_checked() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    check_ok(
        &mut store,
        TERRY,
        &FakeFetch::serving_fixture("rehearsal/step-1-baseline.json"),
        5,
    );
    let before = digest(&store, &id, &rehearsal_keys());
    let fetch = FakeFetch::never();

    let result = check(&mut store, TERRY, &fetch, 5);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { day: checked }) if *checked == day(5)),
        "A day with a check is checked, got {result:?}"
    );
    assert_eq!(digest(&store, &id, &rehearsal_keys()), before);
}

#[test]
fn a_failed_check_after_the_last_success_does_not_move_the_last_success() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    check_ok(
        &mut store,
        TERRY,
        &FakeFetch::serving_fixture("rehearsal/step-1-baseline.json"),
        5,
    );
    check_ok(
        &mut store,
        TERRY,
        &FakeFetch::failing("Connection reset"),
        7,
    );
    let before = digest(&store, &id, &rehearsal_keys());
    let fetch = FakeFetch::never();

    let result = check(&mut store, TERRY, &fetch, 4);

    assert!(
        matches!(
            &result,
            Err(CheckError::NotAfterLastSuccess { last_success, .. }) if *last_success == day(5)
        ),
        "The last success is day 5, not the failed day 7: {result:?}"
    );
    assert_eq!(digest(&store, &id, &rehearsal_keys()), before);
}

#[test]
fn a_url_that_is_not_a_search_is_refused_with_nothing_fetched_or_stored() {
    for url in NOT_SEARCHES {
        let mut store = MemoryStore::new();
        let fetch = FakeFetch::never();

        let result = check(&mut store, url, &fetch, 1);

        match result {
            Err(CheckError::NotASearch(sentence)) => assert!(
                sentence.chars().next().is_some_and(char::is_uppercase),
                "The sentence for {url} starts with a capital: {sentence:?}"
            ),
            other => panic!("Expected NotASearch for {url}, got {other:?}"),
        }
        assert_eq!(fetch.calls(), 0, "{url} made no request");
        assert_eq!(store.writes(), 0, "{url} stored nothing");
    }
}

#[test]
fn a_url_that_is_not_a_search_leaves_a_store_with_history_as_it_was() {
    let (mut rehearsal, _) = Rehearsal::through(2);
    let before = rehearsal.digest();
    let fetch = FakeFetch::never();

    let result = check(
        &mut rehearsal.store,
        "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
        &fetch,
        3,
    );

    assert!(
        matches!(result, Err(CheckError::NotASearch(_))),
        "{result:?}"
    );
    assert_eq!(rehearsal.digest(), before);
}
