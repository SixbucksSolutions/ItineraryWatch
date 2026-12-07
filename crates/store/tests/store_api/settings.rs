//! The settings item (E0.9-T01-S04, D147): read with one `Query`, written whole, the defaults when
//! it is absent, and refused when it breaks the layout, over `docs/history-table.md`. Items are put
//! behind the store's back where the layout is held to the document. The tests run against
//! `DynamoDB` Local, and skip without it.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use sailing::CruiseLine;
use store::{Settings, SettingsStore, StoreError};

type Item = HashMap<String, AttributeValue>;

fn s(text: &str) -> AttributeValue {
    AttributeValue::S(text.to_owned())
}

/// The item as the document lays it out.
fn item(reminder: AttributeValue, paused: &[&str]) -> Item {
    HashMap::from([
        ("pk".to_owned(), s("SETTINGS")),
        ("sk".to_owned(), s("META")),
        ("reminderDays".to_owned(), reminder),
        (
            "pausedLines".to_owned(),
            AttributeValue::L(paused.iter().map(|name| s(name)).collect()),
        ),
    ])
}

#[test]
fn no_item_reads_as_the_defaults() {
    let harness = start!();
    let store = harness.store();
    assert_eq!(store.settings().expect("Reads"), Settings::default());
}

#[test]
fn the_settings_are_stored_as_one_item_under_the_documented_keys_and_replaced_whole() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let both = Settings::new(Some(3), [CruiseLine::Norwegian, CruiseLine::Celebrity])
        .expect("Valid settings");
    store.put_settings(&both).expect("Stored");
    assert_eq!(
        harness.keys(&table),
        [("SETTINGS".to_owned(), "META".to_owned())]
    );
    assert_eq!(
        harness.scan(&table),
        [item(
            AttributeValue::N("3".to_owned()),
            &["celebrity", "norwegian"]
        )]
    );
    assert_eq!(store.settings().expect("Reads"), both);

    // A second write replaces the item: the paused line that is left out is no longer paused, and
    // never is a NULL.
    let one = Settings::new(None, [CruiseLine::Norwegian]).expect("Valid settings");
    store.put_settings(&one).expect("Replaced");
    assert_eq!(harness.keys(&table).len(), 1);
    assert_eq!(
        harness.scan(&table),
        [item(AttributeValue::Null(true), &["norwegian"])]
    );
    assert_eq!(store.settings().expect("Reads"), one);
}

#[test]
fn an_item_put_by_hand_is_read_and_one_that_breaks_the_layout_is_refused() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    harness.put_item(
        &table,
        item(AttributeValue::N("30".to_owned()), &["celebrity"]),
    );
    assert_eq!(
        store.settings().expect("Reads"),
        Settings::new(Some(30), [CruiseLine::Celebrity]).expect("Valid settings")
    );

    for bad in [
        item(AttributeValue::N("0".to_owned()), &[]),
        item(AttributeValue::N("31".to_owned()), &[]),
        item(AttributeValue::N("7.5".to_owned()), &[]),
        item(AttributeValue::N("7".to_owned()), &["royal"]),
        item(
            AttributeValue::N("7".to_owned()),
            &["norwegian", "norwegian"],
        ),
        item(s("seven"), &[]),
    ] {
        harness.put_item(&table, bad);
        let error = store.settings().expect_err("Refused, not the defaults");
        assert!(matches!(error, StoreError::Unreadable { .. }), "{error}");
        let text = error.to_string();
        assert!(!text.contains("royal") && !text.contains("seven"), "{text}");
    }
}
