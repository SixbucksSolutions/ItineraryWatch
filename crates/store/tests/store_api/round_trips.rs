//! Each `Store` method round-trips what it stores: a version, a listing, a change of each kind, a
//! read check and a failed check with its D9 reason and detail, and a search's `META`; and a ship
//! whose name holds `#`, `|` and `%` round-trips through every item that holds a sailing key.
//! These tests run against `DynamoDB` Local, and skip without it.

use std::collections::{BTreeMap, HashMap};

use aws_sdk_dynamodb::types::AttributeValue;
use history::{Change, ChangeKind, Listing, SearchState, Store, Version, Write};
use sailing::{CruiseLine, FailureReason};

use crate::common::{
    change, day, failed_record, key, listing, read_record, sailing, search, span, version,
};

/// The changes sorted as a store returns them: by day, then by the sailing key's own order.
fn sorted(mut changes: Vec<Change>) -> Vec<Change> {
    changes.sort_by(|a, b| (a.day, &a.key).cmp(&(b.day, &b.key)));
    changes
}

#[test]
fn a_version_round_trips() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let eclipse = sailing("Celebrity Eclipse", 10);
    let stored = version(&eclipse, 1, 3);
    store
        .put(&id, &Write::Version(stored.clone()))
        .expect("The version is stored");
    let eclipse_key = eclipse.key();
    assert_eq!(
        store.version(&eclipse_key, 1).expect("The version reads"),
        Some(stored.clone())
    );
    assert_eq!(
        store.version(&eclipse_key, 2).expect("The version reads"),
        None
    );
    assert_eq!(
        store.versions(&eclipse_key).expect("The versions read"),
        vec![stored.clone()]
    );
    assert_eq!(
        store
            .latest_versions(std::slice::from_ref(&eclipse_key))
            .expect("The latest versions read"),
        BTreeMap::from([(eclipse_key, stored)])
    );
}

#[test]
fn a_listing_with_two_spans_and_a_last_change_round_trips() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let (a, b) = (key("Celebrity Eclipse", 10), key("Celebrity Apex", 12));
    let listed = listing(
        &a,
        2,
        vec![span(1, 3), span(7, 9)],
        true,
        Some(change(7, &a, ChangeKind::New, None, Some(2))),
    );
    let removed = listing(&b, 1, vec![span(1, 5)], false, None);
    for each in [&listed, &removed] {
        store
            .put(&id, &Write::Listing(each.clone()))
            .expect("The listing is stored");
    }
    assert_eq!(
        store.search_state(&id).expect("The state reads"),
        SearchState {
            last_success: None,
            listings: BTreeMap::from([(a, listed), (b, removed)]),
        }
    );
}

#[test]
fn a_listing_is_put_whole_and_replaces_the_one_before() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let a = key("Celebrity Eclipse", 10);
    let first = listing(
        &a,
        2,
        vec![span(1, 3), span(7, 9)],
        true,
        Some(change(9, &a, ChangeKind::Changed, Some(1), Some(2))),
    );
    let second = listing(&a, 2, vec![span(1, 10)], true, None);
    for each in [&first, &second] {
        store
            .put(&id, &Write::Listing(each.clone()))
            .expect("The listing is stored");
    }
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(
        state.listings,
        BTreeMap::from([(a, second)]),
        "Nothing of the first listing is left"
    );
}

#[test]
fn a_change_of_each_kind_round_trips() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let (a, b, c) = (
        key("Celebrity Eclipse", 10),
        key("Celebrity Apex", 12),
        key("Celebrity Edge", 14),
    );
    let all = vec![
        change(5, &a, ChangeKind::New, None, Some(1)),
        change(5, &b, ChangeKind::Changed, Some(1), Some(2)),
        change(5, &c, ChangeKind::Removed, Some(2), None),
    ];
    for each in &all {
        store
            .put(&id, &Write::Change(each.clone()))
            .expect("The change is stored");
    }
    assert_eq!(store.changes(&id).expect("The changes read"), sorted(all));
}

#[test]
fn a_change_put_again_is_still_one_change() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let a = key("Celebrity Eclipse", 10);
    let first = change(5, &a, ChangeKind::Changed, Some(1), Some(2));
    let second = change(5, &a, ChangeKind::Changed, Some(1), Some(3));
    for each in [&first, &second] {
        store
            .put(&id, &Write::Change(each.clone()))
            .expect("The change is stored");
    }
    assert_eq!(store.changes(&id).expect("The changes read"), vec![second]);
}

#[test]
fn a_read_check_and_a_failed_check_with_each_reason_round_trip() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let reasons = [
        FailureReason::Unreachable,
        FailureReason::Refused,
        FailureReason::Challenge,
        FailureReason::MaintenancePage,
        FailureReason::HttpStatus,
        FailureReason::NotJson,
        FailureReason::UnexpectedShape,
        FailureReason::FiltersNotEchoed,
        FailureReason::Incomplete,
        FailureReason::OtherMarket,
        FailureReason::EmptyUnconfirmed,
        FailureReason::NotImplemented,
        FailureReason::BrowserError,
    ];
    let mut expected = vec![read_record(1, 24), read_record(2, 0)];
    for (index, reason) in reasons.into_iter().enumerate() {
        let of_month = 3 + u8::try_from(index).expect("Few reasons");
        expected.push(failed_record(
            of_month,
            reason,
            "Celebrity answered \"Under Maintenance\" for the 'US' market.\nSecond line: é, 🚢, 100%, #, |.",
        ));
    }
    for record in &expected {
        assert!(
            store
                .put_check_if_absent(&id, record)
                .expect("The check is stored"),
            "The day {} had no check",
            record.day
        );
    }
    for record in &expected {
        assert_eq!(
            store.check(&id, record.day).expect("The check reads"),
            Some(record.clone())
        );
    }
    assert_eq!(store.checks(&id).expect("The checks read"), expected);
    assert_eq!(
        store.check(&id, day(30)).expect("The check reads"),
        None,
        "A day with no check has none"
    );
}

#[test]
fn a_checks_time_is_an_n_attribute_when_known_and_left_out_when_not() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("round-trips");
    let mut timed = read_record(1, 24);
    timed.elapsed_ms = Some(1_250);
    let mut failed = failed_record(
        2,
        FailureReason::Unreachable,
        "Celebrity could not be reached.",
    );
    failed.elapsed_ms = Some(0);
    let older = read_record(3, 2);
    for record in [&timed, &failed, &older] {
        assert!(
            store
                .put_check_if_absent(&id, record)
                .expect("The check is stored")
        );
    }
    for record in [&timed, &failed, &older] {
        assert_eq!(
            store.check(&id, record.day).expect("The check reads"),
            Some(record.clone())
        );
    }
    assert_eq!(
        store.checks(&id).expect("The checks read"),
        vec![timed, failed, older]
    );
    let items = harness.scan(&table);
    let elapsed = |sk: &str| {
        items
            .iter()
            .find(|item| item.get("sk") == Some(&AttributeValue::S(sk.to_owned())))
            .expect("The item is stored")
            .get("elapsedMs")
            .cloned()
    };
    assert_eq!(
        elapsed("CHECK#2026-12-01"),
        Some(AttributeValue::N("1250".to_owned()))
    );
    assert_eq!(
        elapsed("CHECK#2026-12-02"),
        Some(AttributeValue::N("0".to_owned()))
    );
    assert_eq!(elapsed("CHECK#2026-12-03"), None, "None is left out");
}

#[test]
fn a_check_whose_time_is_not_a_whole_number_is_unreadable() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let id = search("round-trips");
    let s = |text: &str| AttributeValue::S(text.to_owned());
    let n = |text: &str| AttributeValue::N(text.to_owned());
    let bad = [
        ("2026-12-01", n("-5")),
        ("2026-12-02", n("1.5")),
        ("2026-12-03", s("12")),
        ("2026-12-04", AttributeValue::Null(true)),
    ];
    for (day_text, value) in bad {
        harness.put_item(
            &table,
            HashMap::from([
                ("pk".to_owned(), s("SEARCH#round-trips")),
                ("sk".to_owned(), s(&format!("CHECK#{day_text}"))),
                ("day".to_owned(), s(day_text)),
                ("readAt".to_owned(), n("1")),
                ("requests".to_owned(), n("1")),
                ("elapsedMs".to_owned(), value),
                (
                    "result".to_owned(),
                    AttributeValue::M(HashMap::from([
                        ("outcome".to_owned(), s("read")),
                        ("sailings".to_owned(), n("0")),
                    ])),
                ),
            ]),
        );
    }
    for of_month in 1..=4 {
        assert!(store.check(&id, day(of_month)).is_err(), "Day {of_month}");
    }
    assert!(store.checks(&id).is_err());
}

#[test]
fn a_search_round_trips_through_its_meta_item() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    assert_eq!(store.search(&id).expect("The search reads"), None);
    let url = "https://www.celebritycruises.com/cruises?search=a%20b&sort=PRICE&q=é#top";
    store
        .put_search(&id, CruiseLine::Celebrity, url)
        .expect("The search is stored");
    assert_eq!(
        store.search(&id).expect("The search reads"),
        Some((CruiseLine::Celebrity, url.to_owned()))
    );
    assert_eq!(
        store.search(&search("another")).expect("The search reads"),
        None,
        "Another search has no META item"
    );
}

#[test]
fn a_search_put_again_is_put_whole() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    for _ in 0..2 {
        store
            .put_search(&id, CruiseLine::Celebrity, "https://example.com/a")
            .expect("A repeat is safe");
    }
    store
        .put_search(&id, CruiseLine::Norwegian, "https://example.com/b")
        .expect("A search is replaced");
    assert_eq!(
        store.search(&id).expect("The search reads"),
        Some((CruiseLine::Norwegian, "https://example.com/b".to_owned()))
    );
}

#[test]
fn a_meta_item_is_neither_a_check_nor_a_listing_nor_a_change() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    store
        .put_search(&id, CruiseLine::Celebrity, "https://example.com/a")
        .expect("The search is stored");
    assert_eq!(store.checks(&id).expect("The checks read"), Vec::new());
    assert_eq!(store.changes(&id).expect("The changes read"), Vec::new());
    assert_eq!(
        store.search_state(&id).expect("The state reads"),
        SearchState::default()
    );
}

/// Ships whose names hold the characters the sailing key's text writes another way, and two whose
/// names a second decoding pass would confuse, and one that is a prefix of another.
const AWKWARD_SHIPS: [&str; 11] = [
    "Ship #1",
    "Ship %23",
    "Ship %2523",
    "Ship %",
    "A|B",
    "A%7CB",
    "100%",
    "A#",
    "Étoile 🚢",
    "Eclipse",
    "Eclipse II",
];

#[test]
fn a_ship_with_a_hash_a_bar_and_a_percent_round_trips_through_every_item() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let mut versions: Vec<Version> = Vec::new();
    let mut listings: BTreeMap<_, Listing> = BTreeMap::new();
    let mut changes: Vec<Change> = Vec::new();
    for (index, ship) in AWKWARD_SHIPS.into_iter().enumerate() {
        let departs = 10 + u8::try_from(index).expect("Few ships");
        let sailing = sailing(ship, departs);
        let sailing_key = sailing.key();
        assert_eq!(sailing_key.ship, ship);
        let stored = version(&sailing, 1, 2);
        let listed = listing(
            &sailing_key,
            1,
            vec![span(1, 2)],
            true,
            Some(change(2, &sailing_key, ChangeKind::New, None, Some(1))),
        );
        store
            .put(&id, &Write::Version(stored.clone()))
            .expect("The version is stored");
        store
            .put(&id, &Write::Listing(listed.clone()))
            .expect("The listing is stored");
        store
            .put(
                &id,
                &Write::Change(listed.last_change.clone().expect("A change")),
            )
            .expect("The change is stored");
        versions.push(stored);
        changes.push(listed.last_change.clone().expect("A change"));
        listings.insert(sailing_key, listed);
    }
    for stored in &versions {
        let sailing_key = stored.sailing.key();
        assert_eq!(
            store.versions(&sailing_key).expect("The versions read"),
            vec![stored.clone()],
            "Ship {:?} holds only its own version",
            sailing_key.ship
        );
        assert_eq!(
            store.version(&sailing_key, 1).expect("The version reads"),
            Some(stored.clone())
        );
    }
    let keys: Vec<_> = versions.iter().map(|stored| stored.sailing.key()).collect();
    assert_eq!(
        store
            .latest_versions(&keys)
            .expect("The latest versions read"),
        versions
            .iter()
            .map(|stored| (stored.sailing.key(), stored.clone()))
            .collect::<BTreeMap<_, _>>()
    );
    assert_eq!(
        store.search_state(&id).expect("The state reads").listings,
        listings
    );
    assert_eq!(
        store.changes(&id).expect("The changes read"),
        sorted(changes)
    );
}

#[test]
fn a_retraction_removes_exactly_one_item() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("round-trips");
    let (eclipse, numbered) = (key("Eclipse", 10), key("Eclipse II", 10));
    let on_another_day = key("Eclipse", 11);
    let spans = vec![span(1, 2)];
    for each in [&eclipse, &numbered, &on_another_day] {
        store
            .put(
                &id,
                &Write::Listing(listing(each, 1, spans.clone(), true, None)),
            )
            .expect("The listing is stored");
    }
    let changes = vec![
        change(4, &eclipse, ChangeKind::New, None, Some(1)),
        change(4, &numbered, ChangeKind::New, None, Some(1)),
        change(5, &eclipse, ChangeKind::Removed, Some(1), None),
        change(4, &on_another_day, ChangeKind::New, None, Some(1)),
    ];
    for each in &changes {
        store
            .put(&id, &Write::Change(each.clone()))
            .expect("The change is stored");
    }

    store
        .put(
            &id,
            &Write::RetractChange {
                day: day(4),
                key: eclipse.clone(),
            },
        )
        .expect("The change is retracted");
    assert_eq!(
        store.changes(&id).expect("The changes read"),
        sorted(changes[1..].to_vec()),
        "Only the change of that day and that sailing is gone"
    );

    store
        .put(&id, &Write::RetractListing(eclipse.clone()))
        .expect("The listing is retracted");
    let mut expected = vec![numbered, on_another_day];
    expected.sort();
    assert_eq!(
        store
            .search_state(&id)
            .expect("The state reads")
            .listings
            .into_keys()
            .collect::<Vec<_>>(),
        expected,
        "Only that sailing's listing is gone, and not Eclipse II's"
    );
}

#[test]
fn a_search_id_with_awkward_characters_round_trips() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("Weird id %25|é 🚢/x y");
    let a = key("Celebrity Eclipse", 10);
    store
        .put_search(&id, CruiseLine::Celebrity, "https://example.com/a")
        .expect("The search is stored");
    assert!(
        store
            .put_check_if_absent(&id, &read_record(1, 1))
            .expect("The check is stored")
    );
    let listed = listing(&a, 1, vec![span(1, 1)], true, None);
    store
        .put(&id, &Write::Listing(listed.clone()))
        .expect("The listing is stored");
    let new = change(1, &a, ChangeKind::New, None, Some(1));
    store
        .put(&id, &Write::Change(new.clone()))
        .expect("The change is stored");
    assert_eq!(
        store.search(&id).expect("The search reads"),
        Some((CruiseLine::Celebrity, "https://example.com/a".to_owned()))
    );
    assert_eq!(
        store.checks(&id).expect("The checks read"),
        vec![read_record(1, 1)]
    );
    assert_eq!(store.changes(&id).expect("The changes read"), vec![new]);
    let state = store.search_state(&id).expect("The state reads");
    assert_eq!(state.last_success, Some(day(1)));
    assert_eq!(state.listings, BTreeMap::from([(a, listed)]));
}
