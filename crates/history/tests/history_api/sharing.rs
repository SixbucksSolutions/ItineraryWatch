//! Two searches sharing a sailing share its version history (D11), and each reports a change once,
//! against the version that search last saw (D66).

use history::{ChangeKind, MemoryStore};

use crate::common::{
    change, changes, later_in_oranjestad, listing, read, record, search, ten_am, versions, x,
};

#[test]
fn two_searches_read_one_change_of_a_shared_sailing_and_each_reports_it_once() {
    for first_reader_is_a in [true, false] {
        let (a, b) = (search("a"), search("b"));
        let mut store = MemoryStore::new();
        record(&mut store, &a, &read(1, vec![x()]));
        record(&mut store, &b, &read(1, vec![x()]));
        let changed = later_in_oranjestad(x());

        let (first, second) = if first_reader_is_a {
            (&a, &b)
        } else {
            (&b, &a)
        };
        let first_reported = record(&mut store, first, &read(2, vec![changed.clone()]));
        let second_reported = record(&mut store, second, &read(2, vec![changed.clone()]));

        let expected = vec![change(2, &x(), ChangeKind::Changed, Some(1), Some(2))];
        assert_eq!(
            first_reported, expected,
            "First reader a: {first_reader_is_a}"
        );
        assert_eq!(
            second_reported, expected,
            "First reader a: {first_reader_is_a}"
        );
        assert_eq!(changes(&store, &a), expected);
        assert_eq!(changes(&store, &b), expected);
        // One history of the sailing, whichever search read it first.
        let stored = versions(&store, &x());
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[1].sailing, changed);
        assert_eq!(stored[1].number, 2);
        assert_eq!(listing(&store, &a, &x()).version_seen, 2);
        assert_eq!(listing(&store, &b, &x()).version_seen, 2);
    }
}

#[test]
fn a_search_is_compared_with_the_version_it_last_saw_not_the_latest() {
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));
    record(&mut store, &b, &read(1, vec![x()]));
    let changed = later_in_oranjestad(x());
    // Search a alone reads the change on day 2.
    record(&mut store, &a, &read(2, vec![changed.clone()]));

    // Search b skips day 2, and reads the same, already stored, record on day 3.
    let reported = record(&mut store, &b, &read(3, vec![changed.clone()]));

    assert_eq!(
        reported,
        vec![change(3, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
    let stored = versions(&store, &x());
    assert_eq!(
        stored.len(),
        2,
        "No third version for a record already stored"
    );
    assert_eq!(stored[1].first_read, ten_am(2));
    assert_eq!(stored[1].last_read, ten_am(3));
    // Search a's change stays on its own day, and is not reported again.
    assert_eq!(
        changes(&store, &a),
        vec![change(2, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
}

#[test]
fn a_search_baselined_later_does_not_report_a_sailing_another_search_lists() {
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));

    let reported = record(&mut store, &b, &read(2, vec![x()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &b), Vec::new());
    let stored = versions(&store, &x());
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].last_read, ten_am(2));
    assert_eq!(listing(&store, &b, &x()).version_seen, 1);
}

#[test]
fn a_sailing_new_to_one_search_but_listed_by_another_is_new_there_and_reuses_its_version() {
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));
    record(&mut store, &b, &read(1, Vec::new()));

    let reported = record(&mut store, &b, &read(2, vec![x()]));

    assert_eq!(
        reported,
        vec![change(2, &x(), ChangeKind::New, None, Some(1))]
    );
    assert_eq!(versions(&store, &x()).len(), 1);
    assert_eq!(changes(&store, &a), Vec::new());
}

#[test]
fn one_searchs_removal_does_not_touch_another_searchs_listing() {
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));
    record(&mut store, &b, &read(1, vec![x()]));

    record(&mut store, &a, &read(2, Vec::new()));
    let reported = record(&mut store, &b, &read(2, vec![x()]));

    assert_eq!(reported, Vec::new());
    assert!(!listing(&store, &a, &x()).listed);
    assert!(listing(&store, &b, &x()).listed);
}

#[test]
fn a_record_read_back_to_one_a_search_saw_is_no_change_for_that_search() {
    // D6: a changed sailing is one still listed whose days differ from before. Search b saw record
    // A; the sailing became B (read by search a), then A again (read by search a), so search b
    // reads A, which is what it saw. Its days did not differ, so nothing is to be reported.
    let (a, b) = (search("a"), search("b"));
    let mut store = MemoryStore::new();
    record(&mut store, &a, &read(1, vec![x()]));
    record(&mut store, &b, &read(1, vec![x()]));
    record(&mut store, &a, &read(2, vec![later_in_oranjestad(x())]));
    record(&mut store, &a, &read(3, vec![x()]));

    let reported = record(&mut store, &b, &read(4, vec![x()]));

    assert_eq!(
        reported,
        Vec::new(),
        "Search b read the record it saw on day 1"
    );
    assert_eq!(changes(&store, &b), Vec::new());
}
