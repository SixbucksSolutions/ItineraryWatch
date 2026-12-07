//! A sailing's id and its lookup (E0.8-T06-S01; D104, D108, D140, D141, D143): the `history`
//! crate's [`SailingIds`] and [`SailingIdStore`] over the same table, in `docs/history-table.md`'s
//! layout.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The id item** is at `SAILING#<sailing key>`, `ID`, beside the sailing's versions; **the
//!   lookup** at `SAILINGID#<uuid>`, `META`. Both hold `id`, the `UUIDv4` in lowercase with
//!   hyphens, and `key`, the sailing as a listing's `key`.
//! - **Each is one call**: a consistent `GetItem`, a `PutItem` on `attribute_not_exists(pk)`, or a
//!   `DeleteItem` of a lookup with no condition. The protocol over them is the `history` crate's
//!   `ensure_sailing_id`, written once.
//! - **A read refuses an item whose fields do not give back its own `pk` and `sk`**, that has a
//!   field the layout does not list, or **whose `id` is not a `UUIDv4` in lowercase with hyphens,
//!   checked by `watch::parse_uuid_v4`**, the one parser D108 names.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use history::{SailingIdStore, SailingIds};
use sailing::SailingKey;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{Condition, DynamoStore, META, StoreError, from_item, sailing_pk, to_item};

/// The sort key of a sailing's id item, under the sailing's partition key.
const ID: &str = "ID";
/// The prefix of a sailing's lookup's partition key.
const SAILINGID: &str = "SAILINGID#";

/// Both items' attributes but their keys.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SailingIdRecord {
    /// The id, as stored.
    id: String,
    /// The sailing.
    key: SailingKey,
}

/// A lookup's partition key, `SAILINGID#<uuid>`.
fn lookup_pk(id: Uuid) -> String {
    format!("{SAILINGID}{}", id.hyphenated())
}

/// The id in a record read from the item at `pk`, `sk`, checked by the one `UUIDv4` parser (D108).
fn checked_id(record: &SailingIdRecord, pk: &str, sk: &str) -> Result<Uuid, StoreError> {
    watch::parse_uuid_v4(&record.id).ok_or_else(|| StoreError::Unreadable {
        pk: pk.to_owned(),
        sk: sk.to_owned(),
        why: "Its id is not a UUIDv4 in lowercase with hyphens".to_owned(),
    })
}

/// An id item read back, refused unless its fields give back its keys and its id is a `UUIDv4`.
fn id_item(item: HashMap<String, AttributeValue>) -> Result<(Uuid, SailingKey), StoreError> {
    let mut keys = None;
    let record: SailingIdRecord = from_item(item, |record: &SailingIdRecord| {
        let own = (sailing_pk(&record.key)?, ID.to_owned());
        keys = Some(own.clone());
        Ok(own)
    })?;
    let (pk, sk) = keys.unwrap_or_default();
    Ok((checked_id(&record, &pk, &sk)?, record.key))
}

/// A lookup read back, refused unless its fields give back its keys, its id is a `UUIDv4` and its
/// key one the table can hold. The `pk` is compared as text, which [`watch::parse_uuid_v4`] then
/// holds to the one form.
fn lookup_item(item: HashMap<String, AttributeValue>) -> Result<(Uuid, SailingKey), StoreError> {
    let record: SailingIdRecord = from_item(item, |record: &SailingIdRecord| {
        sailing_pk(&record.key)?;
        Ok((format!("{SAILINGID}{}", record.id), META.to_owned()))
    })?;
    let pk = format!("{SAILINGID}{}", record.id);
    Ok((checked_id(&record, &pk, META)?, record.key))
}

/// The condition of a put that makes an item: no item has its key.
fn absent() -> Condition {
    Condition {
        expression: "attribute_not_exists(pk)",
        names: Vec::new(),
        values: Vec::new(),
    }
}

impl SailingIds for DynamoStore {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, StoreError> {
        self.get_item(&sailing_pk(key)?, ID)?
            .map(|item| id_item(item).map(|(id, _)| id))
            .transpose()
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, StoreError> {
        self.get_item(&lookup_pk(id), META)?
            .map(|item| lookup_item(item).map(|(_, key)| key))
            .transpose()
    }
}

impl SailingIdStore for DynamoStore {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, StoreError> {
        // The key is checked before any call: a key the table cannot hold gets no lookup.
        sailing_pk(key)?;
        let record = SailingIdRecord {
            id: id.hyphenated().to_string(),
            key: key.clone(),
        };
        self.put_item(
            to_item(&record, lookup_pk(id), META.to_owned())?,
            Some(absent()),
        )
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, StoreError> {
        let record = SailingIdRecord {
            id: id.hyphenated().to_string(),
            key: key.clone(),
        };
        self.put_item(
            to_item(&record, sailing_pk(key)?, ID.to_owned())?,
            Some(absent()),
        )
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), StoreError> {
        self.delete_item(lookup_pk(id), META.to_owned())
    }

    fn unsettled_sailing_id(key: &SailingKey) -> StoreError {
        StoreError::SailingIdUnsettled { key: key.clone() }
    }
}

#[cfg(test)]
mod tests {
    use aws_sdk_dynamodb::types::AttributeValue;
    use sailing::{CruiseLine, Date, SailingKey};
    use uuid::Uuid;

    use super::{ID, SailingIdRecord, id_item, lookup_item, lookup_pk};
    use crate::{META, StoreError, sailing_pk, to_item};

    const ID_TEXT: &str = "3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13";

    fn key(ship: &str) -> SailingKey {
        SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure: Date::new(2028, 1, 17).expect("A real date"),
        }
    }

    fn id() -> Uuid {
        watch::parse_uuid_v4(ID_TEXT).expect("A UUIDv4")
    }

    fn record(text: &str, ship: &str) -> SailingIdRecord {
        SailingIdRecord {
            id: text.to_owned(),
            key: key(ship),
        }
    }

    #[test]
    fn both_items_are_stored_under_the_documented_keys_with_the_documented_attributes() {
        let pk = sailing_pk(&key("Ship #1")).expect("A key");
        assert_eq!(pk, "SAILING#celebrity|Ship %231|2028-01-17");
        assert_eq!(lookup_pk(id()), format!("SAILINGID#{ID_TEXT}"));
        let item =
            to_item(&record(ID_TEXT, "Ship #1"), pk.clone(), ID.to_owned()).expect("An item");
        let mut names: Vec<&str> = item.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(names, ["id", "key", "pk", "sk"]);
        assert_eq!(item["sk"], AttributeValue::S("ID".to_owned()));
        assert_eq!(item["id"], AttributeValue::S(ID_TEXT.to_owned()));
        let AttributeValue::M(stored) = &item["key"] else {
            panic!("The key is a map, as a listing's");
        };
        assert_eq!(stored["ship"], AttributeValue::S("Ship #1".to_owned()));
        assert_eq!(
            stored["cruiseLine"],
            AttributeValue::S("celebrity".to_owned())
        );
        assert_eq!(
            stored["departure"],
            AttributeValue::S("2028-01-17".to_owned())
        );
        assert_eq!(id_item(item).expect("Readable"), (id(), key("Ship #1")));
    }

    #[test]
    fn an_item_whose_fields_disagree_with_its_keys_is_refused() {
        // An id item under another sailing's key, and one under another sort key.
        let item = to_item(
            &record(ID_TEXT, "Celebrity Eclipse"),
            sailing_pk(&key("Celebrity Beyond")).expect("A key"),
            ID.to_owned(),
        )
        .expect("An item");
        assert!(matches!(id_item(item), Err(StoreError::Unreadable { .. })));
        let item = to_item(
            &record(ID_TEXT, "Celebrity Eclipse"),
            sailing_pk(&key("Celebrity Eclipse")).expect("A key"),
            "V#000001".to_owned(),
        )
        .expect("An item");
        assert!(id_item(item).is_err());
        // A lookup under another id.
        let other = Uuid::new_v4();
        let item = to_item(
            &record(ID_TEXT, "Celebrity Eclipse"),
            lookup_pk(other),
            META.to_owned(),
        )
        .expect("An item");
        assert!(lookup_item(item).is_err());
        let item = to_item(
            &record(ID_TEXT, "Celebrity Eclipse"),
            lookup_pk(id()),
            META.to_owned(),
        )
        .expect("An item");
        assert!(lookup_item(item).is_ok());
    }

    #[test]
    fn an_id_that_is_not_a_lowercase_uuidv4_or_a_field_too_many_is_refused() {
        let upper = ID_TEXT.to_uppercase();
        let v1 = "3f2a9c1e-5b7d-1e08-9a41-6c0d2b8e7f13";
        let no_hyphens = ID_TEXT.replace('-', "");
        for bad in [upper.as_str(), v1, no_hyphens.as_str(), "", "slug"] {
            let item = to_item(
                &record(bad, "Celebrity Eclipse"),
                sailing_pk(&key("Celebrity Eclipse")).expect("A key"),
                ID.to_owned(),
            )
            .expect("An item");
            assert!(id_item(item).is_err(), "{bad:?}");
        }
        let mut item = to_item(
            &record(ID_TEXT, "Celebrity Eclipse"),
            sailing_pk(&key("Celebrity Eclipse")).expect("A key"),
            ID.to_owned(),
        )
        .expect("An item");
        item.insert("extra".to_owned(), AttributeValue::S("x".to_owned()));
        assert!(id_item(item).is_err());
    }

    #[test]
    fn the_id_item_is_picked_up_by_no_versions_query() {
        assert!(!ID.starts_with(crate::V));
        // Nor is a lookup picked up by a read of the sailings' partition keys.
        assert!(!super::SAILINGID.starts_with("SAILING#"));
    }
}
