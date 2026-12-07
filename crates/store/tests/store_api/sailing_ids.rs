//! A sailing's id over `DynamoDB` (E0.8-T06-S01; D140, D141, D143): the items' keys and
//! attributes as `docs/history-table.md` sets them, one id under two first writers, a leftover
//! lookup that never resolves, a check's ids, and the backfill's `Scan`. They run against
//! `DynamoDB` Local, and skip without it.

use std::collections::{BTreeMap, HashMap};

use aws_sdk_dynamodb::types::AttributeValue;
use history::{
    Change, CheckRecord, EnsuredId, SailingIdStore, SailingIds, SearchId, SearchState, Store,
    Version, Write, ensure_sailing_id, record_check, sailing_by_id,
};
use sailing::{Date, SailingKey};
use store::{DynamoStore, StoreError};
use uuid::Uuid;

use crate::common::{key, read, sailing, search, version};

/// A store that, at its first put of an id item, lets `rival` run the whole of
/// `ensure_sailing_id` on the same table first: two first writers of one sailing, interleaved.
struct Racing {
    ours: DynamoStore,
    rival: Option<DynamoStore>,
}

impl Store for Racing {
    type Error = StoreError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, StoreError> {
        self.ours.search_state(search)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, StoreError> {
        self.ours.latest_versions(keys)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, StoreError> {
        self.ours.version(key, number)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, StoreError> {
        self.ours.check(search, day)
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), StoreError> {
        self.ours.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, StoreError> {
        self.ours.put_check_if_absent(search, check)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, StoreError> {
        self.ours.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, StoreError> {
        self.ours.changes(search)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, StoreError> {
        self.ours.versions(key)
    }
}

impl SailingIds for Racing {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, StoreError> {
        self.ours.sailing_id(key)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, StoreError> {
        self.ours.sailing_lookup(id)
    }
}

impl SailingIdStore for Racing {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, StoreError> {
        self.ours.put_sailing_lookup(id, key)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, StoreError> {
        if let Some(mut rival) = self.rival.take() {
            let won = ensure_sailing_id(&mut rival, key)?;
            assert!(matches!(won, EnsuredId::Made(_)), "The rival makes the id");
        }
        self.ours.put_sailing_id(key, id)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), StoreError> {
        self.ours.delete_sailing_lookup(id)
    }

    fn unsettled_sailing_id(key: &SailingKey) -> StoreError {
        DynamoStore::unsettled_sailing_id(key)
    }
}

/// The string attribute `name` of an item.
fn text(item: &HashMap<String, AttributeValue>, name: &str) -> String {
    match item.get(name) {
        Some(AttributeValue::S(text)) => text.clone(),
        other => panic!("The attribute {name} is not a string: {other:?}"),
    }
}

#[test]
fn an_id_is_made_once_under_the_documented_keys_and_found_after() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let sailing_key = key("Ship #1", 10);
    let made = ensure_sailing_id(&mut store, &sailing_key).expect("Made");
    let EnsuredId::Made(id) = made else {
        panic!("The first writer makes the id: {made:?}");
    };
    assert_eq!(
        harness.keys(&table),
        vec![
            (
                "SAILING#celebrity|Ship %231|2028-01-10".to_owned(),
                "ID".to_owned()
            ),
            (format!("SAILINGID#{id}"), "META".to_owned()),
        ]
    );
    for item in harness.scan(&table) {
        assert_eq!(text(&item, "id"), id.to_string());
        let mut names: Vec<&String> = item.keys().collect();
        names.sort();
        assert_eq!(names, ["id", "key", "pk", "sk"]);
    }
    assert_eq!(
        ensure_sailing_id(&mut store, &sailing_key).expect("Found"),
        EnsuredId::Found(id)
    );
    assert_eq!(
        sailing_by_id(&store, id).expect("Readable"),
        Some(sailing_key)
    );
    assert_eq!(harness.keys(&table).len(), 2, "Nothing more is written");
}

#[test]
fn two_first_writers_racing_on_one_sailing_end_with_one_id_and_one_lookup() {
    let harness = start!();
    let (ours, table) = harness.store_and_table();
    let mut racing = Racing {
        ours,
        rival: Some(harness.store_over(&table)),
    };
    let sailing_key = key("Celebrity Eclipse", 10);
    let ours = ensure_sailing_id(&mut racing, &sailing_key).expect("Settled");
    let EnsuredId::Found(winner) = ours else {
        panic!("The writer that lost uses the winner's id: {ours:?}");
    };
    let store = harness.store_over(&table);
    assert_eq!(
        store.sailing_id(&sailing_key).expect("Readable"),
        Some(winner)
    );
    assert_eq!(
        harness.keys(&table),
        vec![
            (
                "SAILING#celebrity|Celebrity Eclipse|2028-01-10".to_owned(),
                "ID".to_owned()
            ),
            (format!("SAILINGID#{winner}"), "META".to_owned()),
        ],
        "The loser's lookup is deleted"
    );
}

#[test]
fn a_leftover_lookup_never_resolves() {
    let harness = start!();
    let mut store = harness.store();
    let sailing_key = key("Celebrity Eclipse", 10);
    let id = ensure_sailing_id(&mut store, &sailing_key)
        .expect("Made")
        .id();
    let leftover = Uuid::new_v4();
    assert!(
        store
            .put_sailing_lookup(leftover, &sailing_key)
            .expect("Put")
    );
    assert!(
        !store
            .put_sailing_lookup(leftover, &sailing_key)
            .expect("Refused")
    );
    assert_eq!(sailing_by_id(&store, leftover).expect("Readable"), None);
    assert_eq!(
        sailing_by_id(&store, id).expect("Readable"),
        Some(sailing_key.clone())
    );
    assert!(
        !store
            .put_sailing_id(&sailing_key, leftover)
            .expect("Refused")
    );
    store.delete_sailing_lookup(leftover).expect("Deleted");
    store
        .delete_sailing_lookup(leftover)
        .expect("Deleting nothing is no error");
    assert_eq!(store.sailing_lookup(leftover).expect("Readable"), None);
}

#[test]
fn an_item_typed_wrong_is_refused() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let sailing_key = key("Celebrity Eclipse", 10);
    let id = Uuid::new_v4();
    let pk = format!("SAILING#{}", store::encode_sailing_key(&sailing_key));
    let key_map = AttributeValue::M(HashMap::from([
        (
            "cruiseLine".to_owned(),
            AttributeValue::S("celebrity".to_owned()),
        ),
        (
            "ship".to_owned(),
            AttributeValue::S("Celebrity Eclipse".to_owned()),
        ),
        (
            "departure".to_owned(),
            AttributeValue::S("2028-01-10".to_owned()),
        ),
    ]));
    harness.put_item(
        &table,
        HashMap::from([
            ("pk".to_owned(), AttributeValue::S(pk)),
            ("sk".to_owned(), AttributeValue::S("ID".to_owned())),
            (
                "id".to_owned(),
                AttributeValue::S(id.to_string().to_uppercase()),
            ),
            ("key".to_owned(), key_map.clone()),
        ]),
    );
    assert!(matches!(
        store.sailing_id(&sailing_key),
        Err(StoreError::Unreadable { .. })
    ));
    // A lookup whose key is another id's.
    let other = Uuid::new_v4();
    harness.put_item(
        &table,
        HashMap::from([
            (
                "pk".to_owned(),
                AttributeValue::S(format!("SAILINGID#{other}")),
            ),
            ("sk".to_owned(), AttributeValue::S("META".to_owned())),
            ("id".to_owned(), AttributeValue::S(id.to_string())),
            ("key".to_owned(), key_map),
        ]),
    );
    assert!(matches!(
        store.sailing_lookup(other),
        Err(StoreError::Unreadable { .. })
    ));
}

#[test]
fn a_check_gives_each_sailing_it_lists_an_id_and_its_versions_read_past_it() {
    let harness = start!();
    let mut store = harness.store();
    let id = search("ids");
    let listed = vec![
        sailing("Celebrity Eclipse", 10),
        sailing("Celebrity Edge", 12),
    ];
    record_check(&mut store, &id, &read(1, listed.clone())).expect("Stored");
    for each in &listed {
        let made = store.sailing_id(&each.key()).expect("Readable");
        let made = made.expect("Each sailing listed has an id");
        assert_eq!(
            sailing_by_id(&store, made).expect("Readable"),
            Some(each.key())
        );
        // The id item sits under the sailing's partition key, and no read of the versions picks
        // it up.
        assert_eq!(store.versions(&each.key()).expect("Readable").len(), 1);
        assert_eq!(
            store
                .latest_versions(&[each.key()])
                .expect("Readable")
                .len(),
            1
        );
    }
}

#[test]
fn the_backfill_scan_finds_each_sailing_once_by_its_first_version() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("abc123");
    let one = sailing("Odd #1 | 100%", 10);
    let two = sailing("Celebrity Eclipse", 12);
    for (each, number) in [(&one, 1), (&one, 2), (&two, 1)] {
        store
            .put(&id, &Write::Version(version(each, number, 2)))
            .expect("The version is stored");
    }
    // A sailing with no first version, which the table never holds, is not found.
    store
        .put(
            &id,
            &Write::Version(version(&sailing("Celebrity Edge", 14), 2, 2)),
        )
        .expect("The version is stored");
    ensure_sailing_id(&mut store, &two.key()).expect("Made");
    store
        .put_search(&id, sailing::CruiseLine::Celebrity, "https://example.com/a")
        .expect("Stored");
    let mut expected = vec![one.key(), two.key()];
    expected.sort();
    assert_eq!(store.sailing_keys().expect("Scanned"), expected);
    assert!(harness.keys(&table).len() > expected.len());
}
