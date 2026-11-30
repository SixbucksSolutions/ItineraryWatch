//! A sailing new to a search, changed, or removed from it (D6), judged against the version the
//! search last saw (D59 for what a change to a day is).

use history::{ChangeKind, MemoryStore};
use sailing::{Day, Sailing, Stop};

use crate::common::{
    change, changes, checks, day, day_of, january, later_in_oranjestad, listing, port_stop, read,
    record, scenic_stop, search, span, store_after, time, versions, with_day, x, y, z,
};

#[test]
fn a_sailing_the_search_did_not_list_before_is_new() {
    let id = search("new");
    let mut store = store_after(&id, &[read(1, vec![x()])]);

    let reported = record(&mut store, &id, &read(2, vec![x(), y()]));

    let expected = vec![change(2, &y(), ChangeKind::New, None, Some(1))];
    assert_eq!(reported, expected);
    assert_eq!(changes(&store, &id), expected);
    assert_eq!(versions(&store, &y()).len(), 1);
    let listed = listing(&store, &id, &y());
    assert!(listed.listed);
    assert_eq!(listed.version_seen, 1);
    assert_eq!(listed.spans, vec![span(2, 2)]);
    // The sailing the search already listed is neither new nor changed.
    assert_eq!(listing(&store, &id, &x()).spans, vec![span(1, 2)]);
}

/// The sailing's third day with the stops given.
fn with_stops_on_day_three(stops: Vec<Stop>) -> Sailing {
    with_day(x(), 2, day_of(x().days[2].date(), stops))
}

/// Each way a sailing's days can change, as the sailing the changed read holds.
fn changed_records() -> Vec<(&'static str, Sailing)> {
    let oranjestad = || port_stop("Oranjestad, Aruba", Some(time(8, 0)), Some(time(23, 0)));
    let canal = || scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0)));
    let colon = || port_stop("Colón, Panama", Some(time(17, 0)), Some(time(21, 0)));
    let mut a_day_removed = x();
    a_day_removed.days.pop();
    let mut a_day_added = x();
    a_day_added.days.push(Day::at_sea(january(15)));
    let mut another_title = x();
    "12 Night Southern Caribbean".clone_into(&mut another_title.itinerary.title);
    let a_port_in_place_of_sea = with_day(
        x(),
        1,
        day_of(
            x().days[1].date(),
            vec![port_stop("Willemstad, Curaçao", Some(time(8, 0)), None)],
        ),
    );
    vec![
        ("a port's time changed", later_in_oranjestad(x())),
        (
            "a stop added to a day",
            with_stops_on_day_three(vec![
                oranjestad(),
                port_stop("Palm Beach, Aruba", Some(time(23, 30)), None),
            ]),
        ),
        (
            "a stop in place of another",
            with_stops_on_day_three(vec![colon()]),
        ),
        ("a day at sea made a port", a_port_in_place_of_sea),
        ("a day removed", a_day_removed),
        ("a day added", a_day_added),
        ("the itinerary retitled", another_title),
        (
            "scenic cruising added before a port",
            with_stops_on_day_three(vec![canal(), oranjestad()]),
        ),
    ]
}

#[test]
fn a_listed_sailing_whose_days_differ_is_changed() {
    for (what, record_read) in changed_records() {
        let id = search("changed");
        let mut store = store_after(&id, &[read(1, vec![x(), y()])]);

        let reported = record(&mut store, &id, &read(2, vec![record_read.clone(), y()]));

        let expected = vec![change(2, &x(), ChangeKind::Changed, Some(1), Some(2))];
        assert_eq!(reported, expected, "{what}");
        assert_eq!(changes(&store, &id), expected, "{what}");
        let stored = versions(&store, &x());
        assert_eq!(stored.len(), 2, "{what}");
        assert_eq!(stored[0].sailing, x(), "{what}: Version 1 is kept");
        assert_eq!(stored[1].sailing, record_read, "{what}");
        assert_eq!(stored[1].number, 2, "{what}");
        let listed = listing(&store, &id, &x());
        assert_eq!(listed.version_seen, 2, "{what}");
        assert_eq!(listed.spans, vec![span(1, 2)], "{what}");
        // The other sailing is untouched.
        assert_eq!(versions(&store, &y()).len(), 1, "{what}");
        assert_eq!(listing(&store, &id, &y()).version_seen, 1, "{what}");
    }
}

#[test]
fn stops_in_another_order_are_a_changed_sailing() {
    // D59: a change in the order of a day's stops is a change to the sailing's days.
    let canal = || scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0)));
    let colon = || port_stop("Colón, Panama", Some(time(17, 0)), Some(time(21, 0)));
    let id = search("order");
    let mut store = store_after(
        &id,
        &[read(
            1,
            vec![with_stops_on_day_three(vec![canal(), colon()])],
        )],
    );

    let reported = record(
        &mut store,
        &id,
        &read(2, vec![with_stops_on_day_three(vec![colon(), canal()])]),
    );

    assert_eq!(
        reported,
        vec![change(2, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
}

#[test]
fn a_sailing_that_is_no_longer_listed_is_removed() {
    let id = search("removed");
    let mut store = store_after(&id, &[read(1, vec![x(), y()])]);

    let reported = record(&mut store, &id, &read(2, vec![y()]));

    let expected = vec![change(2, &x(), ChangeKind::Removed, Some(1), None)];
    assert_eq!(reported, expected);
    assert_eq!(changes(&store, &id), expected);
    // History is never discarded (D10): the version stays, and no version is added.
    assert_eq!(versions(&store, &x()).len(), 1);
    let listed = listing(&store, &id, &x());
    assert!(!listed.listed);
    assert_eq!(listed.spans, vec![span(1, 1)]);
    assert_eq!(listed.version_seen, 1);
}

#[test]
fn a_removed_sailing_is_reported_once() {
    let id = search("removed");
    let mut store = store_after(&id, &[read(1, vec![x(), y()]), read(2, vec![y()])]);

    let reported = record(&mut store, &id, &read(3, vec![y()]));

    assert_eq!(reported, Vec::new());
    assert_eq!(changes(&store, &id).len(), 1);
    assert_eq!(listing(&store, &id, &x()).spans, vec![span(1, 1)]);
}

#[test]
fn an_empty_read_removes_every_listed_sailing() {
    let id = search("emptied");
    let mut store = store_after(&id, &[read(1, vec![x(), y()])]);

    let reported = record(&mut store, &id, &read(2, Vec::new()));

    let mut expected = vec![
        change(2, &x(), ChangeKind::Removed, Some(1), None),
        change(2, &y(), ChangeKind::Removed, Some(1), None),
    ];
    expected.sort_by(|a, b| a.key.cmp(&b.key));
    let mut reported_sorted = reported.clone();
    reported_sorted.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(reported_sorted, expected);
    assert_eq!(changes(&store, &id).len(), 2);
}

#[test]
fn new_changed_and_removed_in_one_check_are_each_reported_once() {
    let id = search("mixed");
    let mut store = MemoryStore::new();
    record(&mut store, &id, &read(1, vec![x(), y(), z()]));

    let reported = record(
        &mut store,
        &id,
        &read(2, vec![later_in_oranjestad(x()), z(), crate::common::w()]),
    );

    let mut expected = vec![
        change(2, &x(), ChangeKind::Changed, Some(1), Some(2)),
        change(2, &y(), ChangeKind::Removed, Some(1), None),
        change(2, &crate::common::w(), ChangeKind::New, None, Some(1)),
    ];
    expected.sort_by(|a, b| a.key.cmp(&b.key));
    let mut got = reported;
    got.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(got, expected);
    let mut stored = changes(&store, &id);
    stored.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(stored, expected);
    assert_eq!(checks(&store, &id).len(), 2);
    assert_eq!(checks(&store, &id)[1].day, day(2));
}

#[test]
fn a_sailing_changed_twice_has_three_versions_and_two_changes() {
    let id = search("twice");
    let mut store = store_after(&id, &[read(1, vec![x()])]);
    let second = later_in_oranjestad(x());
    let mut third = second.clone();
    "Another title".clone_into(&mut third.itinerary.title);

    let first_change = record(&mut store, &id, &read(2, vec![second.clone()]));
    let second_change = record(&mut store, &id, &read(3, vec![third.clone()]));

    assert_eq!(
        first_change,
        vec![change(2, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
    assert_eq!(
        second_change,
        vec![change(3, &x(), ChangeKind::Changed, Some(2), Some(3))]
    );
    let stored = versions(&store, &x());
    assert_eq!(
        stored.iter().map(|v| v.number).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(stored[2].sailing, third);
}
