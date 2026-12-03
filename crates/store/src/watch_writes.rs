//! The API's writes of an owned watch, and the read of one by its id (E0.7-T01-S03, D104), over
//! the layout in docs/history-table.md.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A put only makes a watch**: `attribute_not_exists(pk)`, with an id the API made.
//! - **A replace and a delete are conditional on the owner**: `attribute_exists(pk) AND #owner =
//!   :owner`. A v0.6 watch has no `owner`, so neither ever touches one.
//! - **A failed condition is [`WatchWrite::NotTheCallers`]**, never an error, and says nothing of
//!   whether the key holds another's watch (D104: the API answers 404, never 403). Any other
//!   failure is a [`StoreError`].
//! - **No new `DynamoDB` action** (D47): `PutItem`, `DeleteItem`, `GetItem` and `Query` only.
//! - **The read is one strongly consistent `GetItem`**, and an item whose `owner` is not the
//!   caller's is not read as a watch at all, so that its text can reach no error.

use aws_sdk_dynamodb::operation::delete_item::DeleteItemError;
use aws_sdk_dynamodb::types::AttributeValue;
use uuid::Uuid;
use watch::{OwnedWatch, OwnedWatchStore, WatchId, WatchWrite};

use super::{
    Condition, DynamoStore, StoreError, WATCHES, dynamo, to_item, watch_from_item, watch_sk,
};

/// The owner's UUID as an item holds it: lowercase, with hyphens.
fn owner_attribute(owner: Uuid) -> AttributeValue {
    AttributeValue::S(owner.hyphenated().to_string())
}

impl DynamoStore {
    /// Deletes one item on `expression`, which uses `#owner` and `:owner`: `Ok(false)`, deleting
    /// nothing, when the condition fails.
    fn delete_item_if_owner(
        &self,
        pk: &str,
        sk: &str,
        expression: &'static str,
        owner: Uuid,
    ) -> Result<bool, StoreError> {
        let request = self
            .client
            .delete_item()
            .table_name(&self.table)
            .key("pk", AttributeValue::S(pk.to_owned()))
            .key("sk", AttributeValue::S(sk.to_owned()))
            .condition_expression(expression)
            .expression_attribute_names("#owner", "owner")
            .expression_attribute_values(":owner", owner_attribute(owner));
        match self.block_on(request.send()) {
            Ok(_) => Ok(true),
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(DeleteItemError::is_conditional_check_failed_exception) =>
            {
                Ok(false)
            }
            Err(error) => Err(dynamo(&error)),
        }
    }
}

impl OwnedWatchStore for DynamoStore {
    fn owned_watch(&self, owner: Uuid, id: &WatchId) -> Result<Option<OwnedWatch>, StoreError> {
        let Some(item) = self.get_item(WATCHES, &watch_sk(id))? else {
            return Ok(None);
        };
        // Another's item, a v0.6 watch's (which has no `owner`) and one with an owner of another
        // type are not the caller's, and are not parsed, whatever they hold.
        if item.get("owner") != Some(&owner_attribute(owner)) {
            return Ok(None);
        }
        let watch = watch_from_item(item)?;
        let unreadable = |why: &str| StoreError::Unreadable {
            pk: WATCHES.to_owned(),
            sk: watch_sk(id),
            why: why.to_owned(),
        };
        OwnedWatch::try_from(watch)
            .map(Some)
            .map_err(|_| unreadable("Its owner is not the one its attributes name"))
    }

    fn put_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, StoreError> {
        let item = to_item(watch.watch(), WATCHES.to_owned(), watch_sk(watch.id()))?;
        let condition = Condition {
            expression: "attribute_not_exists(pk)",
            names: vec![],
            values: vec![],
        };
        Ok(if self.put_item(item, Some(condition))? {
            WatchWrite::Done
        } else {
            WatchWrite::NotTheCallers
        })
    }

    fn replace_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, StoreError> {
        let item = to_item(watch.watch(), WATCHES.to_owned(), watch_sk(watch.id()))?;
        let condition = Condition {
            expression: "attribute_exists(pk) AND #owner = :owner",
            names: vec![("#owner", "owner")],
            values: vec![(":owner", owner_attribute(watch.owner()))],
        };
        Ok(if self.put_item(item, Some(condition))? {
            WatchWrite::Done
        } else {
            WatchWrite::NotTheCallers
        })
    }

    fn delete_owned_watch(&mut self, owner: Uuid, id: &WatchId) -> Result<WatchWrite, StoreError> {
        let deleted = self.delete_item_if_owner(
            WATCHES,
            &watch_sk(id),
            "attribute_exists(pk) AND #owner = :owner",
            owner,
        )?;
        Ok(if deleted {
            WatchWrite::Done
        } else {
            WatchWrite::NotTheCallers
        })
    }
}
