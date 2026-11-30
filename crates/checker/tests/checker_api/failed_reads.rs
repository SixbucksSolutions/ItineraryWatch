//! A failed read is a check, not an error: it is stored with its D9 reason and nothing else, and
//! it does not move the search's baseline.

use history::{CheckResult, MemoryStore, Store};
use sailing::FailureReason;

use crate::common::{
    FakeFetch, TERRY, check_ok, day, digest, eclipse, id_of, rehearsal_keys, ten_am,
};

const STEP_1: &str = "rehearsal/step-1-baseline.json";
const STEP_2: &str = "rehearsal/step-2-changed-added-removed.json";

#[test]
fn a_fetch_that_errors_is_stored_as_an_unreachable_check() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::failing("Connection reset");

    let checked = check_ok(&mut store, TERRY, &fetch, 1);

    assert_eq!(checked.search, id);
    assert_eq!(checked.changes, Vec::new());
    assert_eq!(checked.record.day, day(1));
    assert_eq!(checked.record.read_at, ten_am(1));
    assert_eq!(fetch.calls(), 1);
    assert_eq!(checked.record.requests, 1);
    match &checked.record.result {
        CheckResult::Failed(failure) => {
            assert_eq!(failure.reason, FailureReason::Unreachable);
            assert!(!failure.detail.is_empty(), "The failure says what was seen");
        }
        other @ CheckResult::Read { .. } => panic!("Expected a failed check, got {other:?}"),
    }
    assert_eq!(
        store.checks(&id).expect("The checks read"),
        vec![checked.record]
    );
    assert_eq!(store.writes(), 1, "Only the check was written");
}

#[test]
fn akamais_refusal_is_stored_as_a_refused_check() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    let fetch = FakeFetch::akamai_denied();

    let checked = check_ok(&mut store, TERRY, &fetch, 1);

    assert_eq!(checked.changes, Vec::new());
    assert_eq!(fetch.calls(), 1);
    assert_eq!(checked.record.requests, 1);
    assert_eq!(
        checked.record.result.failure_reason(),
        Some(FailureReason::Refused)
    );
    assert_eq!(
        store.checks(&id).expect("The checks read"),
        vec![checked.record]
    );
    assert_eq!(store.writes(), 1, "Only the check was written");
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(state.last_success, None);
    assert!(state.listings.is_empty());
}

#[test]
fn a_failed_check_before_any_success_leaves_the_next_success_the_baseline() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    check_ok(
        &mut store,
        TERRY,
        &FakeFetch::failing("Connection reset"),
        1,
    );
    check_ok(&mut store, TERRY, &FakeFetch::akamai_denied(), 2);

    let baseline = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 3);

    assert_eq!(
        baseline.changes,
        Vec::new(),
        "The first success reports nothing"
    );
    assert_eq!(baseline.record.result, CheckResult::Read { sailings: 6 });
    assert_eq!(store.changes(&id).expect("The changes read"), Vec::new());
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(state.last_success, Some(day(3)));
    assert_eq!(state.listings.len(), 6);
    assert_eq!(store.checks(&id).expect("The checks read").len(), 3);

    // And the baseline is the one the next check is compared with.
    let next = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_2), 4);
    assert_eq!(next.changes.len(), 3);
}

#[test]
fn a_failed_check_after_a_success_stores_only_the_check() {
    let id = id_of(TERRY);
    let mut store = MemoryStore::new();
    check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_2), 1);
    let before = digest(&store, &id, &rehearsal_keys());

    let checked = check_ok(
        &mut store,
        TERRY,
        &FakeFetch::failing("Connection reset"),
        2,
    );

    assert_eq!(checked.changes, Vec::new());
    let after = digest(&store, &id, &rehearsal_keys());
    assert_eq!(after.writes, before.writes + 1);
    assert_eq!(after.changes, before.changes);
    assert_eq!(after.state, before.state);
    assert_eq!(after.versions, before.versions);
    assert_eq!(after.checks.len(), 2);

    // The success after the failure is compared with the one before it.
    let again = check_ok(&mut store, TERRY, &FakeFetch::serving_fixture(STEP_1), 3);
    assert_eq!(again.changes.len(), 3);
    assert_eq!(
        store
            .versions(&eclipse(17))
            .expect("The versions read")
            .len(),
        2
    );
}
