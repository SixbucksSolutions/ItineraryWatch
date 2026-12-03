//! The owned watches (E0.7-T01-S03, D104): a watch with an `owner` and a `UUIDv4` id, the API's put
//! and delete conditional on its owner, the read of one by its id, and the owner's `userId`, over
//! the layout in `docs/history-table.md`. The tests run against `DynamoDB` Local, and skip without
//! it.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use sailing::CruiseLine;
use uuid::Uuid;
use watch::{Audience, OwnedWatch, OwnedWatchStore, Search, WatchId, WatchStore, WatchWrite};

type Item = HashMap<String, AttributeValue>;

const MINE: &str = "6f1c9a52-3b7e-4d08-8c41-0a5e2b9d7f13";
const THEIRS: &str = "b2d4e6f8-1a3c-4e5b-9d7f-123456789abc";
const WATCH_A: &str = "0e8f3b1a-7c24-4a69-b5d0-9f1e2c3a4b5d";
const WATCH_B: &str = "c3a1f0d2-8e64-4b17-a9c5-5d2e7f401b68";
const CELEBRITY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11";

fn s(text: &str) -> AttributeValue {
    AttributeValue::S(text.to_owned())
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).expect("A real UUID")
}

fn id(text: &str) -> WatchId {
    WatchId::new(text).expect("A real id")
}

fn owned(watch_id: &str, owner: &str, title: &str) -> OwnedWatch {
    OwnedWatch::new(
        id(watch_id),
        uuid(owner),
        title,
        vec![Search::new(CruiseLine::Celebrity, CELEBRITY).expect("A search")],
    )
    .expect("An owned watch")
}

/// The item of a watch in the table, as `scan` gives it, by its key.
fn stored(harness: &crate::common::Harness, table: &str, sk: &str) -> Option<Item> {
    harness
        .scan(table)
        .into_iter()
        .find(|item| item.get("sk") == Some(&s(sk)))
}

/// An item under an owned watch's key that no code makes: no `owner`, and the v0.6 form's
/// recipients, as a v0.6 watch with a UUID for its id would be.
fn v06_shaped_item(watch_id: &str) -> Item {
    HashMap::from([
        ("pk".to_owned(), s("WATCHES")),
        ("sk".to_owned(), s(&format!("WATCH#{watch_id}"))),
        ("id".to_owned(), s(watch_id)),
        ("title".to_owned(), s("Terry's")),
        (
            "searches".to_owned(),
            AttributeValue::L(vec![AttributeValue::M(HashMap::from([
                ("cruiseLine".to_owned(), s("celebrity")),
                ("url".to_owned(), s(CELEBRITY)),
            ]))]),
        ),
        (
            "recipients".to_owned(),
            AttributeValue::L(vec![AttributeValue::M(HashMap::from([(
                "email".to_owned(),
                s("one@example.com"),
            )]))]),
        ),
    ])
}

#[test]
fn an_owned_watch_is_put_with_its_owner_and_no_recipients_and_read_back() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let mine = owned(WATCH_A, MINE, "Jan 2028");
    assert_eq!(
        store.owned_watch(uuid(MINE), mine.id()).expect("A read"),
        None
    );
    assert_eq!(store.put_owned_watch(&mine).expect("Put"), WatchWrite::Done);
    assert_eq!(
        harness.keys(&table),
        [("WATCHES".to_owned(), format!("WATCH#{WATCH_A}"))]
    );
    let item = stored(&harness, &table, &format!("WATCH#{WATCH_A}")).expect("The item");
    assert_eq!(item.get("owner"), Some(&s(MINE)));
    assert_eq!(item.get("id"), Some(&s(WATCH_A)));
    assert!(!item.contains_key("recipients"));
    assert_eq!(
        store.owned_watch(uuid(MINE), mine.id()).expect("A read"),
        Some(mine.clone())
    );
    // The notifier's read finds it too, as one owned by the user.
    let watches = store.watches().expect("Watches read");
    assert_eq!(watches.len(), 1);
    let watch = watches[0].as_ref().expect("A valid watch");
    assert_eq!(watch.audience(), &Audience::Owner(uuid(MINE)));
}

#[test]
fn the_owner_replaces_its_watch_whole_and_another_user_cannot() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let first = owned(WATCH_A, MINE, "Jan 2028");
    assert_eq!(
        store.put_owned_watch(&first).expect("Put"),
        WatchWrite::Done
    );
    let renamed = owned(WATCH_A, MINE, "Renamed");
    // A put only makes a watch: at a key already held, even the owner's, it writes nothing.
    assert_eq!(
        store.put_owned_watch(&renamed).expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store.replace_owned_watch(&renamed).expect("Replaced"),
        WatchWrite::Done
    );
    assert_eq!(
        store.owned_watch(uuid(MINE), first.id()).expect("A read"),
        Some(renamed.clone())
    );
    // Another user's put or replace of the same key writes nothing, and is no error.
    let taken = owned(WATCH_A, THEIRS, "Taken");
    assert_eq!(
        store
            .put_owned_watch(&taken)
            .expect("A refusal, not an error"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store
            .replace_owned_watch(&taken)
            .expect("A refusal, not an error"),
        WatchWrite::NotTheCallers
    );
    // A replace of a key nothing holds answers the same, and makes nothing.
    assert_eq!(
        store
            .replace_owned_watch(&owned(WATCH_B, MINE, "Elsewhere"))
            .expect("A refusal, not an error"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store.owned_watch(uuid(MINE), first.id()).expect("A read"),
        Some(renamed)
    );
    assert_eq!(
        store.owned_watch(uuid(THEIRS), first.id()).expect("A read"),
        None
    );
    assert_eq!(harness.keys(&table).len(), 1);
}

#[test]
fn a_delete_needs_the_owner_and_a_missing_watch_answers_as_another_users_does() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let mine = owned(WATCH_A, MINE, "Jan 2028");
    store.put_owned_watch(&mine).expect("Put");
    assert_eq!(
        store
            .delete_owned_watch(uuid(THEIRS), mine.id())
            .expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        harness.keys(&table).len(),
        1,
        "Another's delete removed nothing"
    );
    // A watch that is not stored answers the same, so the caller cannot tell the two apart.
    assert_eq!(
        store
            .delete_owned_watch(uuid(MINE), &id(WATCH_B))
            .expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store
            .delete_owned_watch(uuid(MINE), mine.id())
            .expect("Deleted"),
        WatchWrite::Done
    );
    assert_eq!(harness.keys(&table), Vec::new());
    assert_eq!(
        store
            .delete_owned_watch(uuid(MINE), mine.id())
            .expect("A refusal"),
        WatchWrite::NotTheCallers
    );
}

#[test]
fn an_item_with_no_owner_is_never_replaced_deleted_or_read_as_the_callers() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    harness.put_item(&table, v06_shaped_item(WATCH_A));
    let before = stored(&harness, &table, &format!("WATCH#{WATCH_A}")).expect("The item");
    let mine = owned(WATCH_A, MINE, "Mine");
    assert_eq!(
        store.put_owned_watch(&mine).expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store.replace_owned_watch(&mine).expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store
            .delete_owned_watch(uuid(MINE), mine.id())
            .expect("A refusal"),
        WatchWrite::NotTheCallers
    );
    assert_eq!(
        store.owned_watch(uuid(MINE), mine.id()).expect("A read"),
        None
    );
    assert_eq!(
        stored(&harness, &table, &format!("WATCH#{WATCH_A}")),
        Some(before)
    );
}

#[test]
fn another_users_malformed_item_is_not_parsed_and_leaks_nothing() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let mut item = v06_shaped_item(WATCH_A);
    item.remove("recipients");
    item.insert("owner".to_owned(), s(THEIRS));
    item.insert("title".to_owned(), s(""));
    harness.put_item(&table, item);
    assert_eq!(
        store.owned_watch(uuid(MINE), &id(WATCH_A)).expect("None"),
        None
    );
    // The owner's own malformed item is an error with no address in it.
    let mut item = v06_shaped_item(WATCH_B);
    item.remove("recipients");
    item.insert("owner".to_owned(), s(MINE));
    item.insert("title".to_owned(), s("someone@example.com"));
    item.insert("searches".to_owned(), s("someone@example.com"));
    harness.put_item(&table, item);
    let error = store
        .owned_watch(uuid(MINE), &id(WATCH_B))
        .expect_err("Unreadable");
    assert!(!error.to_string().contains("example.com"), "{error}");
}

#[test]
fn the_notifiers_read_lists_owned_and_v0_6_watches_and_each_is_the_form_it_was() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    // A v0.6 watch under a slug, as Terry puts it.
    let mut slug = v06_shaped_item("jan-2028");
    slug.insert("pk".to_owned(), s("WATCHES"));
    harness.put_item(&table, slug);
    store
        .put_owned_watch(&owned(WATCH_A, MINE, "One"))
        .expect("Put");
    store
        .put_owned_watch(&owned(WATCH_B, THEIRS, "Two"))
        .expect("Put");
    let watches: Vec<_> = store
        .watches()
        .expect("Watches read")
        .into_iter()
        .map(|watch| watch.expect("A valid watch"))
        .collect();
    let forms: Vec<(&str, Option<Uuid>)> = watches
        .iter()
        .map(|watch| (watch.id().as_str(), watch.owner()))
        .collect();
    // The table's order of the ids: the UUIDs begin with digits and a letter, the slug after them.
    assert_eq!(
        forms,
        [
            (WATCH_A, Some(uuid(MINE))),
            (WATCH_B, Some(uuid(THEIRS))),
            ("jan-2028", None),
        ]
    );
}

#[test]
fn the_owners_user_id_is_read_when_there_and_its_absence_breaks_nothing() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let mut item: Item = HashMap::from([
        ("pk".to_owned(), s("OWNER")),
        ("sk".to_owned(), s("META")),
        ("email".to_owned(), s("owner@example.com")),
    ]);
    harness.put_item(&table, item.clone());
    let owner = store.owner().expect("Reads").expect("An owner");
    assert_eq!(owner.user_id(), None);
    item.insert("userId".to_owned(), s(MINE));
    harness.put_item(&table, item.clone());
    let owner = store.owner().expect("Reads").expect("An owner");
    assert_eq!(owner.user_id(), Some(uuid(MINE)));
    item.insert("userId".to_owned(), s("not a uuid"));
    harness.put_item(&table, item);
    let error = store.owner().expect_err("A bad userId is refused");
    assert!(!error.to_string().contains("example.com"), "{error}");
}
