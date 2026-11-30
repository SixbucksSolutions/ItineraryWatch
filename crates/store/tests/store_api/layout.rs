//! The items' keys, as `docs/history-table.md` sets them: `SEARCH#<id>` with `META`,
//! `CHECK#<day>`, `LISTED#<sailing key>` and `CHANGE#<day>#<sailing key>`, and `SAILING#<sailing
//! key>` with `V#<nnnnnn>`. The tests look at the table behind the store's back, so that the
//! layout, which the epic's other stories read, is held to the document. They run against
//! `DynamoDB` Local, and skip without it.

use history::{ChangeKind, Store, Write};
use sailing::CruiseLine;

use crate::common::{change, key, listing, read_record, sailing, search, span, version};

#[test]
fn each_item_is_stored_under_the_documented_keys() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("abc123");
    let ship = "Ship #1";
    let departing = sailing(ship, 10);
    let sailing_key = key(ship, 10);

    store
        .put_search(&id, CruiseLine::Celebrity, "https://example.com/a")
        .expect("The search is stored");
    store
        .put_check_if_absent(&id, &read_record(1, 1))
        .expect("The check is stored");
    store
        .put(
            &id,
            &Write::Listing(listing(&sailing_key, 1, vec![span(1, 1)], true, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &id,
            &Write::Change(change(2, &sailing_key, ChangeKind::New, None, Some(1))),
        )
        .expect("The change is stored");
    for number in [1, 42, 999_999] {
        store
            .put(&id, &Write::Version(version(&departing, number, 2)))
            .expect("The version is stored");
    }

    let mut expected: Vec<(String, String)> = [
        ("SEARCH#abc123", "META"),
        ("SEARCH#abc123", "CHECK#2026-12-01"),
        ("SEARCH#abc123", "LISTED#celebrity|Ship %231|2028-01-10"),
        (
            "SEARCH#abc123",
            "CHANGE#2026-12-02#celebrity|Ship %231|2028-01-10",
        ),
        ("SAILING#celebrity|Ship %231|2028-01-10", "V#000001"),
        ("SAILING#celebrity|Ship %231|2028-01-10", "V#000042"),
        ("SAILING#celebrity|Ship %231|2028-01-10", "V#999999"),
    ]
    .into_iter()
    .map(|(pk, sk)| (pk.to_owned(), sk.to_owned()))
    .collect();
    expected.sort();
    assert_eq!(harness.keys(&table), expected);
}

#[test]
fn a_store_writes_no_other_prefix_of_its_own() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("abc123");
    let sailing_key = key("Celebrity Eclipse", 10);
    store
        .put_search(&id, CruiseLine::Norwegian, "https://example.com/a")
        .expect("The search is stored");
    store
        .put(
            &id,
            &Write::Version(version(&sailing("Celebrity Eclipse", 10), 1, 1)),
        )
        .expect("The version is stored");
    store
        .put(
            &id,
            &Write::Listing(listing(&sailing_key, 1, vec![span(1, 1)], true, None)),
        )
        .expect("The listing is stored");
    for (pk, _) in harness.keys(&table) {
        assert!(
            pk.starts_with("SEARCH#") || pk.starts_with("SAILING#"),
            "Partition key {pk:?} MUST start with SEARCH# or SAILING#"
        );
    }
}

#[test]
fn a_retraction_deletes_the_items_the_layout_names() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("abc123");
    let sailing_key = key("Celebrity Eclipse", 10);
    store
        .put(
            &id,
            &Write::Listing(listing(&sailing_key, 1, vec![span(1, 1)], true, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &id,
            &Write::Change(change(2, &sailing_key, ChangeKind::New, None, Some(1))),
        )
        .expect("The change is stored");
    assert_eq!(harness.keys(&table).len(), 2);
    store
        .put(&id, &Write::RetractListing(sailing_key.clone()))
        .expect("The listing is retracted");
    store
        .put(
            &id,
            &Write::RetractChange {
                day: crate::common::day(2),
                key: sailing_key,
            },
        )
        .expect("The change is retracted");
    assert!(harness.keys(&table).is_empty(), "No item is left");
}
