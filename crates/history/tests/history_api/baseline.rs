//! A search's first successful check is its baseline: versions and listings are stored, and no
//! sailing is reported as new.

use history::{CheckResult, Store};

use crate::common::{
    change, changes, checks, day, failed, listing, read, record, search, span, ten_am, versions, w,
    x, y,
};
use history::ChangeKind;

#[test]
fn the_first_check_stores_versions_and_listings_and_reports_no_change() {
    let id = search("baseline");
    let mut store = history::MemoryStore::new();

    let reported = record(&mut store, &id, &read(1, vec![x(), y()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &id), Vec::new());
    for sailing in [x(), y()] {
        let stored = versions(&store, &sailing);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].number, 1);
        assert_eq!(stored[0].sailing, sailing);
        assert_eq!(stored[0].first_read, ten_am(1));
        assert_eq!(stored[0].last_read, ten_am(1));

        let listed = listing(&store, &id, &sailing);
        assert!(listed.listed);
        assert_eq!(listed.version_seen, 1);
        assert_eq!(listed.spans, vec![span(1, 1)]);
    }
    let stored_checks = checks(&store, &id);
    assert_eq!(stored_checks.len(), 1);
    assert_eq!(stored_checks[0].day, day(1));
    assert_eq!(stored_checks[0].read_at, ten_am(1));
    assert_eq!(stored_checks[0].requests, 1);
    assert_eq!(stored_checks[0].result, CheckResult::Read { sailings: 2 });
}

#[test]
fn a_search_is_baselined_only_after_a_successful_check() {
    let id = search("baseline");
    let mut store = history::MemoryStore::new();
    assert!(
        !store
            .search_state(&id)
            .expect("The state reads")
            .baselined()
    );

    record(&mut store, &id, &failed(1));
    assert!(
        !store
            .search_state(&id)
            .expect("The state reads")
            .baselined()
    );

    record(&mut store, &id, &read(2, vec![x()]));
    let state = store.search_state(&id).expect("The state reads");
    assert!(state.baselined());
    assert_eq!(state.last_success, Some(day(2)));
}

#[test]
fn a_failed_first_check_leaves_the_next_success_the_baseline() {
    let id = search("baseline");
    let mut store = history::MemoryStore::new();
    record(&mut store, &id, &failed(1));

    let reported = record(&mut store, &id, &read(2, vec![x(), y()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &id), Vec::new());
    assert_eq!(listing(&store, &id, &x()).spans, vec![span(2, 2)]);
}

#[test]
fn an_empty_read_is_a_baseline_too() {
    let id = search("baseline");
    let mut store = history::MemoryStore::new();

    let reported = record(&mut store, &id, &read(1, Vec::new()));
    assert_eq!(reported, Vec::new());
    assert_eq!(
        checks(&store, &id)[0].result,
        CheckResult::Read { sailings: 0 }
    );

    // The search is baselined, so a sailing that appears later is new, not part of a baseline.
    let reported = record(&mut store, &id, &read(2, vec![w()]));
    assert_eq!(
        reported,
        vec![change(2, &w(), ChangeKind::New, None, Some(1))]
    );
}
