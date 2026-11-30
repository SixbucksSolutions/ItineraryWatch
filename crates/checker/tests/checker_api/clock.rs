//! The clock: `read_at` is the injected clock's time as the read starts, and the routine reads no
//! other clock.

use std::cell::Cell;

use celebrity::CelebrityAdapter;
use checker::{Clock, SystemClock, check_search};
use history::{CheckResult, MemoryStore, Store, UtcSeconds};

use crate::common::{FakeFetch, TERRY, day, id_of};

const STEP_1: &str = "rehearsal/step-1-baseline.json";

/// A time long before the tests were written, which no real clock reads now.
const LONG_AGO: UtcSeconds = UtcSeconds(42);

#[test]
fn a_fixed_clock_gives_the_read_at_of_the_check_and_of_the_versions() {
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::serving_fixture(STEP_1);
    let clock = || LONG_AGO;

    let checked = check_search(&mut store, &CelebrityAdapter, TERRY, &fetch, day(1), &clock)
        .expect("The check is accepted");

    assert_eq!(checked.record.read_at, LONG_AGO);
    assert_eq!(checked.record.result, CheckResult::Read { sailings: 6 });
    let stored = store.checks(&id_of(TERRY)).expect("The checks read");
    assert_eq!(stored[0].read_at, LONG_AGO);
    for key in store
        .search_state(&id_of(TERRY))
        .expect("The state reads")
        .listings
        .keys()
    {
        for version in store.versions(key).expect("The versions read") {
            assert_eq!(version.first_read, LONG_AGO, "{key:?}");
            assert_eq!(version.last_read, LONG_AGO, "{key:?}");
        }
    }
}

#[test]
fn the_clock_is_read_once_and_before_the_first_request() {
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::serving_fixture(STEP_1);
    let reads = Cell::new(0_u32);
    let requests_when_read = Cell::new(None);
    let clock = || {
        reads.set(reads.get() + 1);
        requests_when_read.set(Some(fetch.calls()));
        UtcSeconds(1_000 + i64::from(reads.get()))
    };

    let checked = check_search(&mut store, &CelebrityAdapter, TERRY, &fetch, day(1), &clock)
        .expect("The check is accepted");

    assert_eq!(reads.get(), 1, "One reading of the clock for one check");
    assert_eq!(
        requests_when_read.get(),
        Some(0),
        "The clock is read as the read starts, before any request"
    );
    assert_eq!(checked.record.read_at, UtcSeconds(1_001));
    assert_eq!(fetch.calls(), 1);
}

#[test]
fn a_failed_read_is_stamped_with_the_clock_too() {
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::failing("Connection reset");
    let clock = || LONG_AGO;

    let checked = check_search(&mut store, &CelebrityAdapter, TERRY, &fetch, day(1), &clock)
        .expect("The check is accepted");

    assert!(checked.record.result.failure_reason().is_some());
    assert_eq!(checked.record.read_at, LONG_AGO);
}

#[test]
fn each_check_reads_the_clock_again() {
    let mut store = MemoryStore::new();
    let reads = Cell::new(0_i64);
    let clock = || {
        reads.set(reads.get() + 1);
        UtcSeconds(reads.get() * 1_000)
    };
    for number in 1..=3_u8 {
        let fetch = FakeFetch::serving_fixture(STEP_1);
        let checked = check_search(
            &mut store,
            &CelebrityAdapter,
            TERRY,
            &fetch,
            day(number),
            &clock,
        )
        .expect("The check is accepted");
        assert_eq!(
            checked.record.read_at,
            UtcSeconds(i64::from(number) * 1_000)
        );
    }
    assert_eq!(reads.get(), 3);
}

#[test]
fn the_system_clock_reads_a_time_after_these_tests_were_written() {
    // 2026-11-30 00:00 UTC.
    assert!(SystemClock.now() > UtcSeconds(1_795_996_800));
}

#[test]
fn a_closure_is_a_clock() {
    let clock = || UtcSeconds(7);
    assert_eq!(Clock::now(&clock), UtcSeconds(7));
}
