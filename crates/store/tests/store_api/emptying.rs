//! `DynamoStore::delete_every_item`, which the rehearsal's step 1 empties its table with
//! (E0.4-T03-S02): every item deleted, whatever its kind, and a second call deleting nothing. The
//! tests run against `DynamoDB` Local, and skip without it.

use history::{ChangeKind, Store, Write};
use sailing::CruiseLine;

use crate::common::{change, key, listing, read_record, sailing, search, span, version};

#[test]
fn every_item_is_deleted_and_counted() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let sailing_key = key("Ship", 10);
    for name in ["one", "two"] {
        let id = search(name);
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
    }
    store
        .put(
            &search("one"),
            &Write::Version(version(&sailing("Ship", 10), 1, 2)),
        )
        .expect("The version is stored");
    assert_eq!(harness.keys(&table).len(), 9);

    assert_eq!(store.delete_every_item().expect("Emptied"), 9);
    assert_eq!(harness.keys(&table), Vec::new());
    assert_eq!(store.delete_every_item().expect("Emptied again"), 0);
}

#[test]
fn an_empty_table_deletes_nothing() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    assert_eq!(store.delete_every_item().expect("Emptied"), 0);
    assert_eq!(harness.keys(&table), Vec::new());
}
