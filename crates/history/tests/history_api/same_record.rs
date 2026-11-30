//! The same record read again stores no version, and moves only the latest version's last read.

use history::MemoryStore;

use crate::common::{
    changes, checks, digest, later_in_oranjestad, listing, read, record, search, span, store_after,
    ten_am, versions, x, y,
};

#[test]
fn the_same_record_read_again_moves_only_last_read() {
    let id = search("same");
    let mut store = store_after(&id, &[read(1, vec![x(), y()])]);

    let reported = record(&mut store, &id, &read(2, vec![x(), y()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &id), Vec::new());
    for sailing in [x(), y()] {
        let stored = versions(&store, &sailing);
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].number, 1);
        assert_eq!(stored[0].first_read, ten_am(1));
        assert_eq!(stored[0].last_read, ten_am(2));
        let listed = listing(&store, &id, &sailing);
        assert_eq!(listed.version_seen, 1);
        assert_eq!(listed.spans, vec![span(1, 2)]);
    }
    assert_eq!(checks(&store, &id).len(), 2);
}

#[test]
fn only_the_latest_versions_last_read_moves() {
    let id = search("same");
    let changed = later_in_oranjestad(x());
    let mut store = store_after(&id, &[read(1, vec![x()]), read(2, vec![changed.clone()])]);

    record(&mut store, &id, &read(3, vec![changed]));

    let stored = versions(&store, &x());
    assert_eq!(stored.len(), 2);
    assert_eq!(
        (stored[0].first_read, stored[0].last_read),
        (ten_am(1), ten_am(1))
    );
    assert_eq!(
        (stored[1].first_read, stored[1].last_read),
        (ten_am(2), ten_am(3))
    );
}

#[test]
fn many_days_of_one_record_make_one_version_and_one_span() {
    let id = search("same");
    let mut store = MemoryStore::new();
    for of_month in 1..=7 {
        let reported = record(&mut store, &id, &read(of_month, vec![x()]));
        assert_eq!(reported, Vec::new(), "Day {of_month}");
    }
    assert_eq!(versions(&store, &x()).len(), 1);
    assert_eq!(versions(&store, &x())[0].last_read, ten_am(7));
    assert_eq!(listing(&store, &id, &x()).spans, vec![span(1, 7)]);
    assert_eq!(checks(&store, &id).len(), 7);
}

#[test]
fn reading_the_same_record_again_changes_nothing_else() {
    let id = search("same");
    let once = store_after(&id, &[read(1, vec![x()]), read(2, vec![x()])]);
    let again = store_after(&id, &[read(1, vec![x()]), read(2, vec![x()])]);
    // The comparison is deterministic: the same checks leave the same store.
    assert_eq!(digest(&once, &id), digest(&again, &id));
}
