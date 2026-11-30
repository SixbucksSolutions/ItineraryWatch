//! A check's `requests` is the number of requests the read made, as stored: the adapter's pages,
//! one after another, including the one that failed.

use history::{CheckResult, MemoryStore, Store};
use sailing::FailureReason;

use crate::common::{Answer, FakeFetch, TERRY, check_ok, json_200, pages_of};

#[test]
fn a_search_of_two_pages_is_two_requests() {
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::serving_pages(pages_of(30));

    let checked = check_ok(&mut store, TERRY, &fetch, 1);

    assert_eq!(fetch.calls(), 2);
    assert_eq!(checked.record.requests, 2);
    assert_eq!(checked.record.result, CheckResult::Read { sailings: 30 });
    assert_eq!(
        store.checks(&checked.search).expect("The checks read"),
        vec![checked.record]
    );
}

#[test]
fn a_failure_on_the_second_page_counts_both_requests() {
    let mut store = MemoryStore::new();
    let first_page = pages_of(30).remove(0);
    let fetch = FakeFetch::scripted(vec![
        Answer::Respond(json_200(first_page)),
        Answer::Fail("Connection reset".to_owned()),
    ]);

    let checked = check_ok(&mut store, TERRY, &fetch, 1);

    assert_eq!(fetch.calls(), 2);
    assert_eq!(checked.record.requests, 2);
    assert_eq!(
        checked.record.result.failure_reason(),
        Some(FailureReason::Unreachable)
    );
    assert_eq!(checked.changes, Vec::new());
    assert_eq!(store.writes(), 1, "Only the check was written");
}
