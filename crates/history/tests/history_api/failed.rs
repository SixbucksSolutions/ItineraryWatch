//! A failed check stores its check record and nothing else (D9, D10), and the last successful
//! check stays the one the next is compared with.

use history::{ChangeKind, Check, CheckResult, MemoryStore, Outcome, Store, record_check};
use sailing::{Failure, FailureReason};

use crate::common::{
    change, changes, checks, day, digest, failed, later_in_oranjestad, read, record, search,
    store_after, ten_am, unreachable_failure, versions, w, x, y, z,
};

#[test]
fn a_failed_check_stores_its_record_and_nothing_else() {
    let id = search("failed");
    let mut store = store_after(&id, &[read(1, vec![x(), y()])]);
    let before = digest(&store, &id);
    let writes_before = store.writes();

    let reported = record(&mut store, &id, &failed(2));

    assert_eq!(reported, Vec::new());
    assert_eq!(
        store.writes(),
        writes_before + 1,
        "Only the check is written"
    );
    // Everything but the check list is as it was.
    let after = digest(&store, &id);
    assert_eq!(after.listings(), before.listings());
    assert_eq!(after.versions(), before.versions());
    assert_eq!(after.changes(), before.changes());
    let stored = versions(&store, &x());
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].last_read,
        ten_am(1),
        "A failed check reads nothing"
    );
    assert_eq!(changes(&store, &id), Vec::new());
    assert_eq!(checks(&store, &id).len(), 2);
}

#[test]
fn a_failed_check_records_its_reason_detail_time_and_requests() {
    let id = search("failed");
    let mut store = MemoryStore::new();
    let check = Check {
        day: day(4),
        read_at: ten_am(4),
        requests: 3,
        elapsed_ms: None,
        outcome: Outcome::Failed(Failure {
            reason: FailureReason::Incomplete,
            detail: "The search held more than 120 cruises.".to_owned(),
        }),
    };

    record(&mut store, &id, &check);

    let stored = checks(&store, &id);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].day, day(4));
    assert_eq!(stored[0].read_at, ten_am(4));
    assert_eq!(stored[0].requests, 3);
    assert_eq!(
        stored[0].result,
        CheckResult::Failed(Failure {
            reason: FailureReason::Incomplete,
            detail: "The search held more than 120 cruises.".to_owned(),
        })
    );
    assert_eq!(
        stored[0].result.failure_reason(),
        Some(FailureReason::Incomplete)
    );
}

#[test]
fn a_failed_first_check_stores_only_the_check() {
    let id = search("failed");
    let mut store = MemoryStore::new();

    record(&mut store, &id, &failed(1));

    assert_eq!(store.writes(), 1);
    let state = store.search_state(&id).expect("The state reads");
    assert!(state.listings.is_empty());
    assert!(!state.baselined());
    assert!(
        store
            .latest_versions(&[x().key()])
            .expect("The versions read")
            .is_empty()
    );
    assert_eq!(unreachable_failure().reason, FailureReason::Unreachable);
}

#[test]
fn the_next_check_compares_with_the_last_successful_one() {
    let id = search("failed");
    let mut store = store_after(&id, &[read(1, vec![x(), y(), z()]), failed(2)]);

    let reported = record(
        &mut store,
        &id,
        &read(3, vec![later_in_oranjestad(x()), z(), w()]),
    );

    let mut expected = vec![
        change(3, &x(), ChangeKind::Changed, Some(1), Some(2)),
        change(3, &y(), ChangeKind::Removed, Some(1), None),
        change(3, &w(), ChangeKind::New, None, Some(1)),
    ];
    expected.sort_by(|a, b| a.key.cmp(&b.key));
    let mut got = reported;
    got.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(got, expected);
    // Nothing was reported for the failed day.
    assert!(changes(&store, &id).iter().all(|c| c.day == day(3)));
}

#[test]
fn several_failed_days_in_a_row_leave_the_last_success_as_it_was() {
    let id = search("failed");
    let mut store = store_after(&id, &[read(1, vec![x()]), failed(2), failed(3), failed(4)]);

    assert_eq!(
        store
            .search_state(&id)
            .expect("The state reads")
            .last_success,
        Some(day(1))
    );
    let reported = record(&mut store, &id, &read(5, vec![x()]));
    assert_eq!(reported, Vec::new());
    assert_eq!(checks(&store, &id).len(), 5);
}

#[test]
fn a_failed_check_after_a_failed_check_of_the_same_day_is_refused_and_writes_nothing() {
    let id = search("failed");
    let mut store = store_after(&id, &[failed(1)]);
    let writes = store.writes();

    let outcome = record_check(&mut store, &id, &read(1, vec![x()]));

    assert!(outcome.is_err());
    assert_eq!(store.writes(), writes);
}
