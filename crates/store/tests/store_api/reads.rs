//! The store's reads: a search's last success looks past failed checks, the latest versions give
//! the highest number of each key that has one, checks, changes and versions come back in the
//! order `history::MemoryStore` gives them, and one search's items do not leak into another's.
//! A search's one listing, its listings alone and its latest check (E0.8-T01-S02) read the same
//! from both stores. These tests run against `DynamoDB` Local, and skip without it, but for the
//! memory store's half of the narrower reads.

use std::collections::BTreeMap;

use history::{
    Change, ChangeKind, MemoryStore, SailingIdStore, Store, Version, Write, ensure_sailing_id,
};
use sailing::{CruiseLine, FailureReason, SailingKey};
use store::encode_sailing_key;

use crate::common::{
    change, date, day, failed_record, key, listing, read_record, sailing, search, span, version,
};

#[test]
fn a_search_with_no_read_check_has_no_last_success() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    assert_eq!(
        store
            .search_state(&id)
            .expect("The state reads")
            .last_success,
        None
    );
    for of_month in 1..=3 {
        assert!(
            store
                .put_check_if_absent(
                    &id,
                    &failed_record(of_month, FailureReason::Refused, "Celebrity refused.")
                )
                .expect("The check is stored")
        );
    }
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(state.last_success, None, "Only failed checks are stored");
    assert!(state.listings.is_empty());
    assert!(!state.baselined());
}

#[test]
fn the_last_success_is_the_latest_read_check_looking_past_failed_ones() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    // Put in an order other than the days': a failed check of day 9 before the read of day 4.
    let checks = [
        failed_record(
            9,
            FailureReason::Unreachable,
            "Celebrity could not be reached.",
        ),
        read_record(2, 5),
        read_record(4, 6),
        failed_record(3, FailureReason::Refused, "Celebrity refused."),
        failed_record(
            5,
            FailureReason::Challenge,
            "Celebrity asked for a challenge.",
        ),
        failed_record(
            6,
            FailureReason::OtherMarket,
            "Celebrity answered for another market.",
        ),
        failed_record(7, FailureReason::NotJson, "The body was not JSON."),
        failed_record(8, FailureReason::HttpStatus, "Celebrity answered 503."),
        failed_record(
            10,
            FailureReason::Incomplete,
            "Celebrity held more results.",
        ),
        failed_record(
            11,
            FailureReason::UnexpectedShape,
            "The body was an unexpected shape.",
        ),
        failed_record(
            12,
            FailureReason::MaintenancePage,
            "Celebrity is under maintenance.",
        ),
    ];
    for record in &checks {
        store
            .put_check_if_absent(&id, record)
            .expect("The check is stored");
    }
    assert_eq!(
        store
            .search_state(&id)
            .expect("The state reads")
            .last_success,
        Some(day(4)),
        "Day 4's read is the latest, though eight failed checks follow it"
    );
    store
        .put_check_if_absent(&id, &read_record(13, 6))
        .expect("The check is stored");
    store
        .put_check_if_absent(
            &id,
            &failed_record(14, FailureReason::Refused, "Celebrity refused."),
        )
        .expect("The check is stored");
    assert_eq!(
        store
            .search_state(&id)
            .expect("The state reads")
            .last_success,
        Some(day(13))
    );
}

#[test]
fn a_search_state_holds_every_listing_of_its_search_by_sailing_key() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let keys = [
        key("Eclipse", 20),
        key("Eclipse II", 5),
        key("A#", 10),
        key("A$", 11),
        key("Celebrity Apex", 12),
    ];
    let listings: BTreeMap<SailingKey, _> = keys
        .iter()
        .map(|each| {
            (
                each.clone(),
                listing(each, 1, vec![span(1, 2), span(5, 6)], true, None),
            )
        })
        .collect();
    for each in listings.values() {
        store
            .put(&id, &Write::Listing(each.clone()))
            .expect("The listing is stored");
    }
    store
        .put_check_if_absent(&id, &read_record(6, 5))
        .expect("The check is stored");
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(state.last_success, Some(day(6)));
    assert_eq!(state.listings, listings);
}

#[test]
fn the_latest_versions_are_the_highest_number_of_each_key_that_has_one() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let (a, b, c, d) = (
        sailing("Celebrity Eclipse", 10),
        sailing("Celebrity Apex", 12),
        sailing("Celebrity Edge", 14),
        sailing("Celebrity Beyond", 16),
    );
    // Version 3 of `a` is put between its first and second, and `d` has only a seventh.
    let puts = [
        version(&a, 1, 2),
        version(&a, 3, 4),
        version(&a, 2, 3),
        version(&b, 1, 2),
        version(&d, 7, 8),
    ];
    for each in &puts {
        store
            .put(&id, &Write::Version(each.clone()))
            .expect("The version is stored");
    }
    let asked = [c.key(), a.key(), b.key(), d.key(), a.key()];
    assert_eq!(
        store
            .latest_versions(&asked)
            .expect("The latest versions read"),
        BTreeMap::from([
            (a.key(), version(&a, 3, 4)),
            (b.key(), version(&b, 1, 2)),
            (d.key(), version(&d, 7, 8)),
        ]),
        "Sailing c has no version, so it is left out"
    );
    assert_eq!(
        store
            .latest_versions(&[c.key()])
            .expect("The latest versions read"),
        BTreeMap::new()
    );
    assert_eq!(
        store
            .latest_versions(&[])
            .expect("The latest versions read"),
        BTreeMap::new()
    );
}

#[test]
fn the_latest_versions_of_a_hundred_and_thirty_keys_are_all_read() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let mut asked = Vec::new();
    let mut expected = BTreeMap::new();
    for index in 0..130_u32 {
        let ship = format!("Ship {index:03}");
        let each = sailing(&ship, 10);
        asked.push(each.key());
        if index % 2 == 0 {
            let stored = version(&each, 1 + index % 3, 2);
            store
                .put(&id, &Write::Version(stored.clone()))
                .expect("The version is stored");
            expected.insert(each.key(), stored);
        }
    }
    assert_eq!(
        store
            .latest_versions(&asked)
            .expect("The latest versions read"),
        expected
    );
}

#[test]
fn versions_come_back_by_number_and_the_latest_is_the_highest_number() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let eclipse = sailing("Celebrity Eclipse", 10);
    // Nine and ten, and ninety-nine and a hundred, are in order as numbers and not as text.
    let numbers = [10, 2, 9, 1, 100, 99, 11];
    for number in numbers {
        store
            .put(&id, &Write::Version(version(&eclipse, number, 2)))
            .expect("The version is stored");
    }
    let read = store.versions(&eclipse.key()).expect("The versions read");
    assert_eq!(
        read.iter().map(|each| each.number).collect::<Vec<_>>(),
        vec![1, 2, 9, 10, 11, 99, 100]
    );
    assert_eq!(
        store
            .latest_versions(&[eclipse.key()])
            .expect("The latest versions read")[&eclipse.key()]
            .number,
        100
    );
    for number in numbers {
        assert_eq!(
            store
                .version(&eclipse.key(), number)
                .expect("The version reads"),
            Some(version(&eclipse, number, 2))
        );
    }
}

#[test]
fn checks_come_back_oldest_day_first() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let dates = [
        date(2026, 12, 10),
        date(2026, 12, 2),
        date(2027, 1, 1),
        date(2026, 12, 31),
        date(2026, 12, 9),
        date(2027, 1, 20),
        date(2026, 11, 30),
    ];
    for on in dates {
        let mut record = read_record(1, 1);
        record.day = on;
        assert!(
            store
                .put_check_if_absent(&id, &record)
                .expect("The check is stored")
        );
    }
    let mut expected = dates;
    expected.sort();
    assert_eq!(
        store
            .checks(&id)
            .expect("The checks read")
            .iter()
            .map(|record| record.day)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn changes_come_back_by_day_and_then_by_the_sailing_keys_own_order() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("reads");
    let norwegian = SailingKey {
        cruise_line: CruiseLine::Norwegian,
        ship: "Norwegian Prima".to_owned(),
        departure: date(2028, 1, 3),
    };
    // `Eclipse II` is written before `Eclipse`, and `A$` before `A#`: the texts' order is not the
    // keys' own.
    let keys = [
        key("Eclipse", 20),
        key("Eclipse II", 5),
        key("A#", 10),
        key("A$", 11),
        key("A!", 12),
        key("A%", 13),
        norwegian,
    ];
    let mut by_text = keys.to_vec();
    by_text.sort_by_key(encode_sailing_key);
    let mut by_order = keys.to_vec();
    by_order.sort();
    assert_ne!(
        by_text, by_order,
        "The test's ships are ones whose texts sort apart from the keys' order"
    );

    let mut changes: Vec<Change> = Vec::new();
    for each in &keys {
        changes.push(change(3, each, ChangeKind::New, None, Some(1)));
    }
    for each in &keys[1..3] {
        changes.push(change(2, each, ChangeKind::Removed, Some(1), None));
    }
    for each in &keys[3..] {
        changes.push(Change {
            day: date(2027, 1, 1),
            ..change(1, each, ChangeKind::Changed, Some(1), Some(2))
        });
    }
    let mut expected = changes.clone();
    expected.sort_by(|a, b| (a.day, &a.key).cmp(&(b.day, &b.key)));
    // Put in the opposite order.
    for each in changes.iter().rev() {
        store
            .put(&id, &Write::Change(each.clone()))
            .expect("The change is stored");
    }
    assert_eq!(store.changes(&id).expect("The changes read"), expected);
}

#[test]
fn one_searchs_items_do_not_leak_into_another_searchs_reads() {
    let harness = start!();
    let mut store = harness.store();
    let (one, ten) = (search("search-1"), search("search-10"));
    let (a, b) = (key("Celebrity Eclipse", 10), key("Celebrity Apex", 12));
    store
        .put_search(&one, CruiseLine::Celebrity, "https://example.com/one")
        .expect("The search is stored");
    store
        .put_check_if_absent(&one, &read_record(2, 1))
        .expect("The check is stored");
    store
        .put(
            &one,
            &Write::Listing(listing(&a, 1, vec![span(2, 2)], true, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &one,
            &Write::Change(change(2, &a, ChangeKind::New, None, Some(1))),
        )
        .expect("The change is stored");

    assert_eq!(store.search(&ten).expect("The search reads"), None);
    assert_eq!(store.checks(&ten).expect("The checks read"), Vec::new());
    assert_eq!(store.changes(&ten).expect("The changes read"), Vec::new());
    assert_eq!(
        store.search_state(&ten).expect("The state reads"),
        history::SearchState::default()
    );
    assert_eq!(store.check(&ten, day(2)).expect("The check reads"), None);

    store
        .put_check_if_absent(
            &ten,
            &failed_record(2, FailureReason::Refused, "Celebrity refused."),
        )
        .expect("The check is stored");
    store
        .put(
            &ten,
            &Write::Listing(listing(&b, 1, vec![span(2, 2)], false, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &ten,
            &Write::Change(change(2, &b, ChangeKind::Removed, Some(1), None)),
        )
        .expect("The change is stored");

    assert_eq!(
        store.checks(&one).expect("The checks read"),
        vec![read_record(2, 1)]
    );
    assert_eq!(
        store.changes(&one).expect("The changes read"),
        vec![change(2, &a, ChangeKind::New, None, Some(1))]
    );
    let state = store.search_state(&one).expect("The state reads");
    assert_eq!(state.listings.keys().collect::<Vec<_>>(), vec![&a]);
    assert_eq!(state.last_success, Some(day(2)));
    let state = store.search_state(&ten).expect("The state reads");
    assert_eq!(state.listings.keys().collect::<Vec<_>>(), vec![&b]);
    assert_eq!(
        state.last_success, None,
        "Search 10 has only a failed check"
    );
}

#[test]
fn a_sailings_versions_are_shared_by_every_search_and_are_not_a_searchs_items() {
    let harness = start!();
    let mut store = harness.store();
    let (one, two) = (search("search-1"), search("search-2"));
    let eclipse = sailing("Celebrity Eclipse", 10);
    let numbered = sailing("Celebrity Eclipse II", 10);
    store
        .put(&one, &Write::Version(version(&eclipse, 1, 2)))
        .expect("The version is stored");
    store
        .put(&two, &Write::Version(version(&numbered, 1, 2)))
        .expect("The version is stored");
    for id in [&one, &two] {
        assert_eq!(store.checks(id).expect("The checks read"), Vec::new());
        assert_eq!(store.changes(id).expect("The changes read"), Vec::new());
        assert!(
            store
                .search_state(id)
                .expect("The state reads")
                .listings
                .is_empty()
        );
    }
    assert_eq!(
        store.versions(&eclipse.key()).expect("The versions read"),
        vec![version(&eclipse, 1, 2)],
        "Ship Eclipse does not read Eclipse II's version"
    );
    assert_eq!(
        store.versions(&numbered.key()).expect("The versions read"),
        vec![version(&numbered, 1, 2)]
    );
}

/// Puts two searches' listings and checks into `store`, then reads them back through
/// `Store::listing`, `Store::listings` and `Store::latest_check`, which MUST agree with
/// `search_state` and `checks` and never cross from one search to the other.
fn the_narrower_reads_agree_with_the_wide_ones<S: Store>(store: &mut S)
where
    S::Error: std::fmt::Debug,
{
    let (id, other, empty) = (
        search("narrow"),
        search("narrow-other"),
        search("narrow-none"),
    );
    let (a, b, c) = (key("Eclipse", 20), key("A#|%", 10), key("Apex", 12));
    let kept_a = listing(&a, 2, vec![span(1, 2), span(5, 6)], true, None);
    let kept_b = listing(&b, 1, vec![span(1, 3)], false, None);
    for each in [&kept_a, &kept_b] {
        store
            .put(&id, &Write::Listing(each.clone()))
            .expect("The listing is stored");
    }
    store
        .put(
            &other,
            &Write::Listing(listing(&c, 1, vec![span(4, 4)], true, None)),
        )
        .expect("The listing is stored");
    // Put out of the days' order, the latest a failed check after the last read.
    for record in [
        read_record(6, 5),
        failed_record(9, FailureReason::Refused, "Celebrity refused."),
        read_record(2, 4),
    ] {
        store
            .put_check_if_absent(&id, &record)
            .expect("The check is stored");
    }
    store
        .put_check_if_absent(&other, &read_record(11, 1))
        .expect("The check is stored");

    assert_eq!(store.listing(&id, &a).expect("Reads"), Some(kept_a.clone()));
    assert_eq!(store.listing(&id, &b).expect("Reads"), Some(kept_b.clone()));
    assert_eq!(
        store.listing(&id, &c).expect("Reads"),
        None,
        "Another search's"
    );
    assert_eq!(store.listing(&empty, &a).expect("Reads"), None);
    let listings = store.listings(&id).expect("Reads");
    assert_eq!(listings, BTreeMap::from([(a, kept_a), (b, kept_b)]));
    assert_eq!(listings, store.search_state(&id).expect("Reads").listings);
    assert!(store.listings(&empty).expect("Reads").is_empty());
    assert_eq!(
        store.latest_check(&id).expect("Reads"),
        Some(failed_record(
            9,
            FailureReason::Refused,
            "Celebrity refused."
        ))
    );
    assert_eq!(
        store.latest_check(&id).expect("Reads"),
        store.checks(&id).expect("Reads").pop()
    );
    assert_eq!(
        store.latest_check(&other).expect("Reads"),
        Some(read_record(11, 1))
    );
    assert_eq!(store.latest_check(&empty).expect("Reads"), None);
}

/// `Store::changes_since` MUST give what `Store::changes` gives from that day on, and nothing of
/// another search's, nor a check's or a listing's, which sort after a change's.
fn changes_since_gives_the_changes_from_that_day_on<S: Store>(store: &mut S)
where
    S::Error: std::fmt::Debug,
{
    let (id, other) = (search("since"), search("since-other"));
    let keys = [key("Eclipse", 20), key("A#", 10), key("~ Last", 11)];
    let mut changes: Vec<Change> = Vec::new();
    for (of_month, kind) in [
        (1, ChangeKind::New),
        (8, ChangeKind::Changed),
        (9, ChangeKind::Removed),
    ] {
        for each in &keys {
            changes.push(change(of_month, each, kind, Some(1), Some(2)));
        }
    }
    for each in changes.iter().rev() {
        store
            .put(&id, &Write::Change(each.clone()))
            .expect("The change is stored");
    }
    store
        .put(
            &other,
            &Write::Change(change(9, &keys[0], ChangeKind::New, None, Some(1))),
        )
        .expect("The change is stored");
    // Items that sort after the changes in the search's partition.
    store
        .put_check_if_absent(&id, &read_record(9, 3))
        .expect("The check is stored");
    store
        .put(
            &id,
            &Write::Listing(listing(&keys[0], 1, vec![span(1, 9)], true, None)),
        )
        .expect("The listing is stored");

    let all = store.changes(&id).expect("The changes read");
    assert_eq!(all, {
        let mut sorted = changes.clone();
        sorted.sort_by(|a, b| (a.day, &a.key).cmp(&(b.day, &b.key)));
        sorted
    });
    for first in [day(1), day(2), day(8), day(9), day(10)] {
        let expected: Vec<Change> = all
            .iter()
            .filter(|each| each.day >= first)
            .cloned()
            .collect();
        assert_eq!(
            store.changes_since(&id, first).expect("The changes read"),
            expected,
            "From {first}"
        );
    }
    assert_eq!(store.changes_since(&id, day(9)).expect("Reads").len(), 3);
    assert_eq!(
        store
            .changes_since(&search("since-none"), day(1))
            .expect("Reads"),
        Vec::new()
    );
}

#[test]
fn a_dynamodb_stores_changes_since_agree_with_its_changes() {
    let harness = start!();
    changes_since_gives_the_changes_from_that_day_on(&mut harness.store());
}

#[test]
fn a_memory_stores_changes_since_agree_with_its_changes() {
    changes_since_gives_the_changes_from_that_day_on(&mut MemoryStore::new());
}

/// `Store::versions_from` MUST give what `Store::versions` gives from that number on (E0.12-T04-S01,
/// D269), in the order of the numbers and not of their text, nothing of another sailing's, and not
/// the sailing's id item, which sits beside its versions; **a `first` above every version gives
/// none, and so does one above the highest number a key holds**.
fn versions_from_gives_the_versions_from_that_number_on<S: SailingIdStore>(store: &mut S)
where
    S::Error: std::fmt::Debug,
{
    let id = search("from");
    let eclipse = sailing("Celebrity Eclipse", 10);
    let numbered = sailing("Celebrity Eclipse II", 10);
    // Nine and ten, and ninety-nine and a hundred, are in order as numbers and not as text.
    for number in [10, 2, 9, 1, 100, 99, 11] {
        store
            .put(&id, &Write::Version(version(&eclipse, number, 2)))
            .expect("The version is stored");
    }
    store
        .put(&id, &Write::Version(version(&numbered, 50, 2)))
        .expect("The version is stored");
    ensure_sailing_id(store, &eclipse.key()).expect("The id is made");

    let all = store.versions(&eclipse.key()).expect("The versions read");
    assert_eq!(
        all.iter().map(|each| each.number).collect::<Vec<_>>(),
        vec![1, 2, 9, 10, 11, 99, 100]
    );
    for first in [0, 1, 2, 3, 10, 11, 12, 99, 100] {
        let expected: Vec<Version> = all
            .iter()
            .filter(|each| each.number >= first)
            .cloned()
            .collect();
        assert_eq!(
            store
                .versions_from(&eclipse.key(), first)
                .expect("The versions read"),
            expected,
            "From {first}"
        );
    }
    assert_eq!(
        store
            .versions_from(&eclipse.key(), 99)
            .expect("Reads")
            .iter()
            .map(|each| each.number)
            .collect::<Vec<_>>(),
        vec![99, 100]
    );
    // Above every version, and above the highest number `V#<nnnnnn>` holds.
    for first in [101, 999_999, 1_000_000, u32::MAX] {
        assert_eq!(
            store
                .versions_from(&eclipse.key(), first)
                .expect("The versions read"),
            Vec::new(),
            "From {first}"
        );
    }
    assert_eq!(
        store
            .versions_from(&numbered.key(), 1)
            .expect("The versions read"),
        vec![version(&numbered, 50, 2)],
        "Ship Eclipse II reads only its own"
    );
    assert_eq!(
        store
            .versions_from(&key("Never Read", 10), 1)
            .expect("The versions read"),
        Vec::new()
    );
}

#[test]
fn a_dynamodb_stores_versions_from_agree_with_its_versions() {
    let harness = start!();
    versions_from_gives_the_versions_from_that_number_on(&mut harness.store());
}

#[test]
fn a_memory_stores_versions_from_agree_with_its_versions() {
    versions_from_gives_the_versions_from_that_number_on(&mut MemoryStore::new());
}

#[test]
fn a_dynamodb_stores_narrower_reads_agree_with_its_wide_ones() {
    let harness = start!();
    the_narrower_reads_agree_with_the_wide_ones(&mut harness.store());
}

#[test]
fn a_memory_stores_narrower_reads_agree_with_its_wide_ones() {
    the_narrower_reads_agree_with_the_wide_ones(&mut MemoryStore::new());
}
