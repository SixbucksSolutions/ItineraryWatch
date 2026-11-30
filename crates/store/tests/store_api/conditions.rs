//! The store's conditions and refusals: a check is written only if its day has none, a version only
//! if its number is free or holds the same record, a version number past 999999 and a sailing key
//! over 900 bytes are refused before any call, a check is refused through `put`, and a retraction
//! of an absent item is no error. These tests run against `DynamoDB` Local, and skip without it.

use history::{ChangeKind, Store, Write};
use sailing::FailureReason;
use store::{StoreError, encode_sailing_key};

use crate::common::{
    change, day, failed_record, key, later_in_oranjestad, listing, read_record, sailing, search,
    span, version,
};

#[test]
fn a_check_is_written_only_when_its_day_has_none() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("conditions");
    let first = read_record(5, 3);
    let second = failed_record(5, FailureReason::Refused, "Celebrity refused the request.");
    assert!(
        store
            .put_check_if_absent(&id, &first)
            .expect("The first check is stored"),
        "The day had no check"
    );
    assert!(
        !store
            .put_check_if_absent(&id, &second)
            .expect("The second check is refused without an error"),
        "The day had a check"
    );
    assert_eq!(
        store.check(&id, day(5)).expect("The check reads"),
        Some(first.clone()),
        "The stored check is the first"
    );
    assert_eq!(store.checks(&id).expect("The checks read"), vec![first]);
    assert!(
        !store
            .put_check_if_absent(&id, &read_record(5, 3))
            .expect("The same check again is refused without an error"),
        "A repeat of the same check is refused too"
    );
}

#[test]
fn a_check_of_another_day_or_another_search_is_written() {
    let harness = start!();
    let mut store = harness.store();
    let (one, other) = (search("conditions"), search("another"));
    assert!(
        store
            .put_check_if_absent(&one, &read_record(5, 3))
            .expect("The check is stored")
    );
    assert!(
        store
            .put_check_if_absent(&one, &read_record(6, 3))
            .expect("The next day's check is stored")
    );
    assert!(
        store
            .put_check_if_absent(&other, &read_record(5, 4))
            .expect("Another search's check is stored")
    );
    assert_eq!(store.checks(&one).expect("The checks read").len(), 2);
    assert_eq!(
        store.checks(&other).expect("The checks read"),
        vec![read_record(5, 4)]
    );
}

#[test]
fn a_version_put_twice_with_the_same_record_passes() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("conditions");
    let eclipse = sailing("Celebrity Eclipse", 10);
    let stored = version(&eclipse, 1, 3);
    for _ in 0..2 {
        store
            .put(&id, &Write::Version(stored.clone()))
            .expect("A repeat of a version is safe");
    }
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![stored]
    );
}

#[test]
fn a_version_put_again_with_the_same_record_moves_its_last_read() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("conditions");
    let eclipse = sailing("Celebrity Eclipse", 10);
    store
        .put(&id, &Write::Version(version(&eclipse, 1, 3)))
        .expect("The version is stored");
    store
        .put(&id, &Write::Version(version(&eclipse, 1, 8)))
        .expect("The same record read again moves its last read");
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![version(&eclipse, 1, 8)],
        "There is still one version, read last on the later day"
    );
}

#[test]
fn a_version_under_a_taken_number_with_another_record_is_refused_and_leaves_the_stored_one() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("conditions");
    let eclipse = sailing("Celebrity Eclipse", 10);
    let stored = version(&eclipse, 1, 3);
    store
        .put(&id, &Write::Version(stored.clone()))
        .expect("The version is stored");
    let other = version(&later_in_oranjestad(eclipse.clone()), 1, 9);
    let refused = store
        .put(&id, &Write::Version(other))
        .expect_err("The number is taken by another record");
    match refused {
        StoreError::VersionTaken { key, number } => {
            assert_eq!(key, eclipse.key());
            assert_eq!(number, 1);
        }
        other => panic!("Expected VersionTaken, found {other:?}"),
    }
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![stored],
        "The stored version is as it was, last read and all"
    );
}

#[test]
fn a_version_of_the_next_number_is_stored_beside_the_first() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("conditions");
    let eclipse = sailing("Celebrity Eclipse", 10);
    let changed = later_in_oranjestad(eclipse.clone());
    let (one, two) = (version(&eclipse, 1, 3), version(&changed, 2, 4));
    for each in [&one, &two] {
        store
            .put(&id, &Write::Version(each.clone()))
            .expect("The version is stored");
    }
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![one, two]
    );
}

#[test]
fn a_version_past_999999_is_refused_and_999999_is_stored() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("conditions");
    let eclipse = sailing("Celebrity Eclipse", 10);
    for number in [1_000_000, 1_000_001, u32::MAX] {
        let refused = store
            .put(&id, &Write::Version(version(&eclipse, number, 3)))
            .expect_err("The number does not fit V#<nnnnnn>");
        match refused {
            StoreError::VersionTooHigh { key, number: given } => {
                assert_eq!(key, eclipse.key());
                assert_eq!(given, number);
            }
            other => panic!("Expected VersionTooHigh for {number}, found {other:?}"),
        }
    }
    assert!(
        harness.keys(&table).is_empty(),
        "A refused version leaves nothing stored"
    );
    let last = version(&eclipse, 999_999, 3);
    store
        .put(&id, &Write::Version(last.clone()))
        .expect("Version 999999 is the last one stored");
    assert_eq!(
        store.version(&eclipse.key(), 999_999).expect("It reads"),
        Some(last.clone())
    );
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![last]
    );
}

/// A ship whose sailing key's text is exactly `length` bytes, made of `filler`, which takes
/// `width` bytes in the text, and one `a` when `length` is not a multiple of it.
fn ship_for_key_text_of(length: usize, filler: char, width: usize) -> String {
    // "celebrity|" and "|2028-01-10" make 21 bytes.
    let ship_bytes = length - 21;
    let mut ship: String = std::iter::repeat_n(filler, ship_bytes / width).collect();
    ship.push_str(&"a".repeat(ship_bytes % width));
    let text = encode_sailing_key(&key(&ship, 10));
    assert_eq!(text.len(), length, "The test's ship is the length it names");
    ship
}

#[test]
fn a_sailing_key_of_900_bytes_is_stored_and_one_of_901_is_refused() {
    // Each filler is written in as many bytes as its width: 'a' in one, 'é' in two, and '%' as
    // `%25` in three, so that the limit is judged on the key's text and not on the ship's name.
    for (filler, width) in [('a', 1), ('é', 2), ('%', 3)] {
        let harness = start!();
        let (mut store, table) = harness.store_and_table();
        let id = search("conditions");

        let long = ship_for_key_text_of(900, filler, width);
        let long_key = key(&long, 10);
        let stored = version(&sailing(&long, 10), 1, 2);
        let listed = listing(&long_key, 1, vec![span(1, 2)], true, None);
        let reported = change(2, &long_key, ChangeKind::New, None, Some(1));
        store
            .put(&id, &Write::Version(stored.clone()))
            .expect("A key of 900 bytes has a version");
        store
            .put(&id, &Write::Listing(listed.clone()))
            .expect("A key of 900 bytes has a listing");
        store
            .put(&id, &Write::Change(reported.clone()))
            .expect("A key of 900 bytes has a change");
        assert_eq!(
            store.versions(&long_key).expect("The versions read"),
            vec![stored],
            "Filler {filler:?}"
        );
        assert_eq!(
            store.search_state(&id).expect("The state reads").listings[&long_key],
            listed
        );
        assert_eq!(
            store.changes(&id).expect("The changes read"),
            vec![reported]
        );
        let items = harness.keys(&table).len();
        assert_eq!(
            items, 3,
            "Filler {filler:?}: a version, a listing, a change"
        );

        let too_long = ship_for_key_text_of(901, filler, width);
        let too_long_key = key(&too_long, 10);
        for write in [
            Write::Version(version(&sailing(&too_long, 10), 1, 2)),
            Write::Listing(listing(&too_long_key, 1, vec![span(1, 2)], true, None)),
            Write::Change(change(2, &too_long_key, ChangeKind::New, None, Some(1))),
        ] {
            let refused = store
                .put(&id, &write)
                .expect_err("A key of 901 bytes is refused");
            match refused {
                StoreError::KeyTooLong { key } => assert_eq!(key, too_long_key),
                other => panic!("Expected KeyTooLong, found {other:?}"),
            }
        }
        assert_eq!(
            harness.keys(&table).len(),
            items,
            "Filler {filler:?}: a refused write stores nothing"
        );
    }
}

#[test]
fn a_ship_of_a_thousand_bytes_is_refused_by_every_write_that_holds_its_key() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("conditions");
    let ship = "S".repeat(1000);
    let long_key = key(&ship, 10);
    for write in [
        Write::Version(version(&sailing(&ship, 10), 1, 2)),
        Write::Listing(listing(&long_key, 1, vec![span(1, 2)], true, None)),
        Write::Change(change(2, &long_key, ChangeKind::New, None, Some(1))),
    ] {
        let refused = store
            .put(&id, &write)
            .expect_err("A ship of 1000 bytes is refused");
        assert!(
            matches!(&refused, StoreError::KeyTooLong { key } if *key == long_key),
            "Expected KeyTooLong, found {refused:?}"
        );
    }
    assert!(harness.keys(&table).is_empty(), "Nothing was stored");
}

#[test]
fn a_check_put_through_put_is_refused_and_stores_nothing() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("conditions");
    let refused = store
        .put(&id, &Write::Check(read_record(5, 3)))
        .expect_err("A check goes through put_check_if_absent only");
    assert!(
        matches!(refused, StoreError::CheckThroughPut),
        "Expected CheckThroughPut, found {refused:?}"
    );
    assert_eq!(store.check(&id, day(5)).expect("The check reads"), None);
    assert!(harness.keys(&table).is_empty(), "Nothing was stored");
}

#[test]
fn retracting_an_absent_change_or_listing_is_no_error() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("conditions");
    let a = key("Celebrity Eclipse", 10);
    for _ in 0..2 {
        store
            .put(
                &id,
                &Write::RetractChange {
                    day: day(4),
                    key: a.clone(),
                },
            )
            .expect("A retraction of an absent change does nothing");
        store
            .put(&id, &Write::RetractListing(a.clone()))
            .expect("A retraction of an absent listing does nothing");
    }
    assert!(harness.keys(&table).is_empty(), "Nothing was stored");
}
