//! A day already checked is refused and writes nothing, and the search's id and the day are
//! checked before anything is stored.

use history::{MemoryStore, RecordError, SearchId, SearchIdError, Store, record_check};

use crate::common::{
    checks, day, digest, failed, later_in_oranjestad, read, record, search, store_after, x, y,
};

#[test]
fn a_day_already_checked_is_refused_and_writes_nothing() {
    let id = search("twice");
    let mut store = store_after(&id, &[read(1, vec![x()]), read(2, vec![x()])]);
    let before = digest(&store, &id);
    let writes = store.writes();

    // Another read of the same day, with other sailings: it MUST NOT change anything.
    let refused = record_check(
        &mut store,
        &id,
        &read(2, vec![later_in_oranjestad(x()), y()]),
    );

    assert!(
        matches!(refused, Err(RecordError::AlreadyChecked { day: refused_day }) if refused_day == day(2)),
        "Got {refused:?}"
    );
    assert_eq!(store.writes(), writes);
    assert_eq!(digest(&store, &id), before);
}

#[test]
fn a_failed_check_cannot_replace_a_check_of_the_same_day() {
    let id = search("twice");
    let mut store = store_after(&id, &[read(1, vec![x()])]);
    let before = digest(&store, &id);

    let refused = record_check(&mut store, &id, &failed(1));

    assert!(matches!(refused, Err(RecordError::AlreadyChecked { .. })));
    assert_eq!(digest(&store, &id), before);
    assert_eq!(checks(&store, &id).len(), 1);
}

#[test]
fn a_day_checked_for_one_search_is_open_to_another() {
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));

    assert!(record_check(&mut store, &b, &read(1, vec![x()])).is_ok());
    assert_eq!(checks(&store, &a).len(), 1);
    assert_eq!(checks(&store, &b).len(), 1);
}

#[test]
fn a_day_not_after_the_last_successful_check_is_refused_and_writes_nothing() {
    let id = search("order");
    let mut store = store_after(&id, &[read(5, vec![x()])]);
    let before = digest(&store, &id);
    let writes = store.writes();

    let refused = record_check(&mut store, &id, &read(3, vec![y()]));

    assert!(
        matches!(refused, Err(RecordError::NotAfterLastSuccess { day: d, last_success })
            if d == day(3) && last_success == day(5)),
        "Got {refused:?}"
    );
    assert_eq!(store.writes(), writes);
    assert_eq!(digest(&store, &id), before);
}

#[test]
fn put_check_if_absent_keeps_the_first_check() {
    let id = search("twice");
    let mut store = store_after(&id, &[read(1, vec![x(), y()])]);
    let first = checks(&store, &id).remove(0);
    let mut other = first.clone();
    other.requests = 9;

    let stored = store
        .put_check_if_absent(&id, &other)
        .expect("The store accepts the call");

    assert!(!stored);
    assert_eq!(checks(&store, &id), vec![first]);
}

#[test]
fn a_search_id_is_never_empty_and_holds_no_hash() {
    assert_eq!(SearchId::new(""), Err(SearchIdError::Empty));
    assert_eq!(SearchId::new("a#b"), Err(SearchIdError::HoldsHash));
    assert_eq!(
        SearchId::new("abc123").expect("A real id").as_str(),
        "abc123"
    );
}
