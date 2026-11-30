//! A sailing the search listed, then did not, then lists again is new again (D6), and its listing
//! keeps both spans.

use history::ChangeKind;

use crate::common::{
    change, changes, failed, later_in_oranjestad, listing, read, record, search, span, store_after,
    versions, x,
};

#[test]
fn a_sailing_listed_again_is_new_again_and_keeps_both_spans() {
    let id = search("again");
    let mut store = store_after(&id, &[read(1, vec![x()]), read(2, Vec::new())]);

    let reported = record(&mut store, &id, &read(3, vec![x()]));

    assert_eq!(
        reported,
        vec![change(3, &x(), ChangeKind::New, None, Some(1))]
    );
    // The same record: its one version is reused, not stored twice.
    assert_eq!(versions(&store, &x()).len(), 1);
    let listed = listing(&store, &id, &x());
    assert!(listed.listed);
    assert_eq!(listed.version_seen, 1);
    assert_eq!(listed.spans, vec![span(1, 1), span(3, 3)]);
    // The removal on day 2 and the new on day 3 are both kept.
    assert_eq!(
        changes(&store, &id),
        vec![
            change(2, &x(), ChangeKind::Removed, Some(1), None),
            change(3, &x(), ChangeKind::New, None, Some(1)),
        ]
    );
}

#[test]
fn a_sailing_listed_again_with_another_record_is_new_with_the_later_version() {
    let id = search("again");
    let mut store = store_after(&id, &[read(1, vec![x()]), read(2, Vec::new())]);

    let reported = record(&mut store, &id, &read(3, vec![later_in_oranjestad(x())]));

    assert_eq!(
        reported,
        vec![change(3, &x(), ChangeKind::New, None, Some(2))]
    );
    assert_eq!(versions(&store, &x()).len(), 2);
    let listed = listing(&store, &id, &x());
    assert_eq!(listed.version_seen, 2);
    assert_eq!(listed.spans, vec![span(1, 1), span(3, 3)]);
}

#[test]
fn a_sailing_removed_and_listed_again_twice_keeps_every_span() {
    let id = search("again");
    let mut store = store_after(
        &id,
        &[
            read(1, vec![x()]),
            read(2, vec![x()]),
            read(3, Vec::new()),
            read(4, vec![x()]),
            read(5, Vec::new()),
        ],
    );

    let reported = record(&mut store, &id, &read(6, vec![x()]));

    assert_eq!(
        reported,
        vec![change(6, &x(), ChangeKind::New, None, Some(1))]
    );
    assert_eq!(
        listing(&store, &id, &x()).spans,
        vec![span(1, 2), span(4, 4), span(6, 6)]
    );
}

#[test]
fn a_failed_day_between_two_listed_days_does_not_split_the_span() {
    let id = search("again");
    let mut store = store_after(&id, &[read(1, vec![x()]), failed(2)]);

    let reported = record(&mut store, &id, &read(3, vec![x()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &id), Vec::new());
    assert_eq!(listing(&store, &id, &x()).spans, vec![span(1, 3)]);
}

#[test]
fn a_sailing_missing_after_a_failed_day_is_removed_against_the_last_success() {
    let id = search("again");
    let mut store = store_after(&id, &[read(1, vec![x()]), failed(2)]);

    let reported = record(&mut store, &id, &read(3, Vec::new()));

    assert_eq!(
        reported,
        vec![change(3, &x(), ChangeKind::Removed, Some(1), None)]
    );
    assert!(!listing(&store, &id, &x()).listed);
}
