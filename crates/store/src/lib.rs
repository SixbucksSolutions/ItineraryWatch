//! The history's store over one `DynamoDB` table (E0.4-T02-S01; D37, D66, D75): the `history`
//! crate's [`Store`] in docs/history-table.md's layout, with the AWS SDK for Rust, and, since
//! E0.6-T01-S03 (D96), the `watch` crate's [`WatchStore`] over the same table.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate does not build its client: the caller does, with its own credentials and endpoint,
//! so that it never reaches AWS by itself, and its tests reach `DynamoDB` Local only.
//!
//! # What the store MUST do
//!
//! - **Every read is strongly consistent** (`ConsistentRead`), through one helper for `GetItem`
//!   and one for `Query`. The `history` crate requires it of a search's state, its checks and the
//!   versions ([`Store`] says why); the other reads use it too, since it costs nothing at this
//!   scale and leaves no read to get wrong.
//! - **Every `Query` reads every page**, through the SDK's paginator, except a sailing's latest
//!   version and a search's latest check, each the first item read newest first
//!   (`query_newest`). A search's one listing is a `GetItem` (E0.8-T01-S02).
//! - **Each write is one call, in the order [`history::record_check`] gives them**: a version is
//!   put on the condition that no version is stored under its number or the one stored holds the
//!   same record, so that a number is never reused for another record; a listing and a change are
//!   put whole; a retraction is a delete with no condition; and the check is put only if none is
//!   stored for its day, through [`Store::put_check_if_absent`] only.
//! - **Every list comes back in the `history` crate's order**, as [`history::MemoryStore`]'s does,
//!   so that the two stores return equal values for one history: the table's order of an encoded
//!   sailing key is not [`SailingKey`]'s own (docs/history-table.md), so the lists are sorted after
//!   they are read.
//! - **A sailing key is written and parsed by [`encode_sailing_key`] and [`decode_sailing_key`]
//!   only**, each one pass, and a key over 900 bytes is refused before any call.
//! - **A store given a deadline ([`DynamoStore::with_deadline`]) MUST make no call once it has
//!   passed, and MUST cut off a call still running when it passes** (E0.7-T04-S02): each such
//!   call fails as an SDK timeout, [`StoreError::Dynamo`], whose text names the deadline. The API
//!   function gives one, so that it answers before API Gateway gives up; a store with none runs
//!   each call to the end its client's own timeouts allow.
//! - **[`DynamoStore::delete_every_item`] empties the table, and MUST be called on the rehearsal's
//!   table only** (E0.4-T03-S02): it is the store's one `Scan`, and the rehearsal's step 1 its one
//!   caller. The data table's history MUST NOT be discarded (D10).
//! - **A sailing's id** (E0.8-T06-S01; D140, D143) is two items, the id item at `SAILING#<sailing
//!   key>`, `ID`, and the lookup at `SAILINGID#<uuid>`, `META`: the `history` crate's
//!   [`history::SailingIds`] and [`history::SailingIdStore`], in `sailing_ids.rs`, each read
//!   consistent and each write one conditional put or one delete. **Every id read is checked by
//!   `watch::parse_uuid_v4`.**
//!
//! - **The instance's settings** (E0.9-T01-S04; D147) are one item, `SETTINGS`, `META`, in
//!   `settings.rs`: [`SettingsStore`] for [`DynamoStore`], one consistent `Query` and one
//!   unconditional `PutItem`, the defaults when no item is stored, and an error, never the
//!   defaults, for one that breaks the layout. [`MemorySettingsStore`] is the in-memory one.
//!
//! # The watches' items (E0.6-T01-S03)
//!
//! - **A watch** is at `WATCHES`, `WATCH#<id>`, so that one `Query` lists every watch, every page
//!   read. Terry put a v0.6 watch himself (`infra/watch.example.json`); the store only reads
//!   one, and **a read refuses an item whose id is not a [`WatchId`](watch::WatchId) or whose
//!   fields do not give back its own keys**.
//!   **Each watch's item is read on its own** (E0.6-T02-S01, D99): one that is refused is an
//!   [`UnreadableWatch`] in its place, its id the one its `sk` holds, and the others are still
//!   read.
//! - **An owned watch** (E0.7-T01-S03, D104) is the same item with an `owner` and no
//!   `recipients`, and its id a `UUIDv4`. **The API's
//!   writes of one**, put and delete conditional on its owner, and the read of one by its id,
//!   are `watch::OwnedWatchStore` for [`DynamoStore`], in `watch_writes.rs`.
//! - **A watch's day** is at `WATCH#<id>`, `DAY#<YYYY-MM-DD>`, claimed with
//!   `attribute_not_exists(pk)` and its result written by a put of the whole item, conditioned on
//!   the claim read still being stored, with its `claimedAt`, and holding no result (so that the
//!   store makes no `UpdateItem` call, which no role holds).
//! - **The admins' day** (E0.6-T02-S01's owner's day, E0.9-T02-S02) is at `OWNER`,
//!   `DAY#<YYYY-MM-DD>`, claimed and recorded with exactly a watch's day's conditions, through the
//!   same two helpers. It holds no address. **The owner's own item, `OWNER`, `META`, is no longer
//!   read** (D147, 3): the admins are the `account` crate's.
//! - **A search's alert state** is at `SEARCH#<id>`, `ALERT`. **No history read can pick it up**:
//!   each of those is a `Query` whose sort key begins with `CHECK#`, `LISTED#` or `CHANGE#`, and
//!   a unit test pins that `ALERT` begins with none of them. The state has no field that names
//!   its key, so the item read is the item asked for.
//! - **No error text holds an email address** (D92): an unreadable item's keys and `why` are
//!   passed through [`watch::hide_addresses`].
//!
//! # The items' attributes
//!
//! Each item holds `pk` and `sk`, and its type's fields as top-level attributes under their serde
//! JSON names, converted from JSON to `DynamoDB`'s own types by one function each way. A version's
//! `sailing` is the one exception: one string holding the `sailing` crate's JSON of the record, so
//! that its condition compares the record exactly. docs/history-table.md lists them item by item.
//! **Every field is stored, the key's too**, and a read refuses an item whose fields do not give
//! back its own `pk` and `sk`.

mod accounts;
mod attempts;
mod sailing_ids;
mod settings;
mod watch_writes;

pub use settings::{
    DEFAULT_REMINDER_DAYS, MAX_REMINDER_DAYS, MIN_REMINDER_DAYS, MemorySettingsStore, SETTINGS,
    Settings, SettingsError, SettingsStore,
};

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::fmt::Write as _;
use std::time::Instant;

use aws_sdk_dynamodb::Client;
use aws_sdk_dynamodb::error::{DisplayErrorContext, SdkError};
use aws_sdk_dynamodb::operation::put_item::PutItemError;
use aws_sdk_dynamodb::types::AttributeValue;
use history::{
    Change, CheckRecord, CheckResult, Listing, SearchId, SearchState, Store, Version, Write,
};
use sailing::{CruiseLine, Date, SailingKey};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Number, Value};
use watch::{
    AlertState, Claim, DayRecord, DayResult, OwnerClaim, OwnerDayRecord, ResultWrite,
    UnreadableWatch, Watch, WatchId, WatchStore,
};

/// One item, as the SDK holds it.
type Item = HashMap<String, AttributeValue>;

/// The longest a sailing key's text MAY be, in bytes, well inside `DynamoDB`'s 1,024 for a sort
/// key (docs/history-table.md). The API refuses a sailing's path whose key is longer
/// (E0.8-T01-S02), since no item can be stored under it.
pub const MAX_KEY_BYTES: usize = 900;

/// The highest version's number that `V#<nnnnnn>` holds.
const MAX_VERSION: u32 = 999_999;

/// The history's [`Store`] over one `DynamoDB` table in docs/history-table.md's layout.
pub struct DynamoStore {
    client: Client,
    table: String,
    runtime: tokio::runtime::Handle,
    deadline: Option<Instant>,
}

/// The text of the SDK timeout a call fails with when the store's deadline has passed.
pub const DEADLINE_PASSED: &str = "The request's deadline passed before the call ended";

impl DynamoStore {
    /// The store over `table`, through `client`.
    ///
    /// `runtime` runs the SDK's futures: each method calls `runtime.block_on`, so a method MUST be
    /// called from a thread outside the runtime's async context, such as `spawn_blocking`'s or a
    /// test's own thread. **The runtime MUST be a multi-thread one with its I/O and time drivers
    /// enabled** (`Builder::new_multi_thread().enable_all()`): on a current-thread runtime, a
    /// handle's `block_on` drives no I/O, and a request hangs.
    #[must_use]
    pub fn new(client: Client, table: impl Into<String>, runtime: tokio::runtime::Handle) -> Self {
        Self {
            client,
            table: table.into(),
            runtime,
            deadline: None,
        }
    }

    /// The same store, whose calls MUST end by `deadline`: a call is not started once it has
    /// passed, and one still running when it passes is cut off, each failing as an SDK timeout
    /// whose text is [`DEADLINE_PASSED`]. A call cut off MAY still have been carried out by
    /// `DynamoDB`, as with any timeout.
    #[must_use]
    pub const fn with_deadline(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }

    /// Puts the search's `META` item, whole: its cruise line and search URL. Safe to repeat.
    ///
    /// # Errors
    ///
    /// When `DynamoDB` fails.
    pub fn put_search(
        &mut self,
        search: &SearchId,
        cruise_line: CruiseLine,
        search_url: &str,
    ) -> Result<(), StoreError> {
        let mut item = keyed(search_pk(search), META.to_owned());
        item.insert(
            "cruiseLine".to_owned(),
            AttributeValue::S(cruise_line_name(cruise_line)),
        );
        item.insert(
            "searchUrl".to_owned(),
            AttributeValue::S(search_url.to_owned()),
        );
        self.put_item(item, None)?;
        Ok(())
    }

    /// The search's `META` item, read consistently, if stored: its cruise line and search URL.
    ///
    /// # Errors
    ///
    /// When `DynamoDB` fails, or the item cannot be read.
    pub fn search(&self, search: &SearchId) -> Result<Option<(CruiseLine, String)>, StoreError> {
        let (pk, sk) = (search_pk(search), META.to_owned());
        let Some(item) = self.get_item(&pk, &sk)? else {
            return Ok(None);
        };
        let unreadable = |why: String| StoreError::Unreadable {
            pk: pk.clone(),
            sk: sk.clone(),
            why,
        };
        let text = |name: &str| match item.get(name) {
            Some(AttributeValue::S(text)) => Ok(text.clone()),
            _ => Err(unreadable(format!("It has no string attribute `{name}`"))),
        };
        let cruise_line = serde_json::from_value(Value::String(text("cruiseLine")?))
            .map_err(|error| unreadable(format!("Its cruise line is not one: {error}")))?;
        Ok(Some((cruise_line, text("searchUrl")?)))
    }

    /// Deletes every item in the table, and returns how many it deleted (E0.4-T03-S02).
    ///
    /// **It MUST be called on the rehearsal's table only** (`itinerarywatch-rehearsal`), whose
    /// step 1 empties it: the history in the data table MUST NOT be discarded (D10), and the
    /// checker and the history function never call it, nor does their role allow the `Scan` it
    /// makes. It reads every page of a consistent `Scan` of the items' keys alone, then deletes
    /// each item with one `DeleteItem`, with no condition, so that it is safe to repeat: a call
    /// cut off halfway is finished by the next.
    ///
    /// # Errors
    ///
    /// When `DynamoDB` fails, or an item has no string `pk` or `sk`. Items deleted before the
    /// failure stay deleted.
    pub fn delete_every_item(&mut self) -> Result<usize, StoreError> {
        let stream = self
            .client
            .scan()
            .table_name(&self.table)
            .projection_expression("pk, sk")
            .consistent_read(true)
            .into_paginator()
            .items()
            .send();
        let items: Result<Vec<Item>, _> = self.block_on(stream.collect());
        let items = items.map_err(|error| dynamo(&error))?;
        let mut deleted = 0;
        for mut item in items {
            let (Some(AttributeValue::S(pk)), Some(AttributeValue::S(sk))) =
                (item.remove("pk"), item.remove("sk"))
            else {
                return Err(StoreError::Dynamo(
                    "A scanned item has no string pk or sk".to_owned(),
                ));
            };
            self.delete_item(pk, sk)?;
            deleted += 1;
        }
        Ok(deleted)
    }

    /// Claims a day, a watch's or the owner's, with `attribute_not_exists(pk)`: `None` when this
    /// call claimed it, or the stored record when it was claimed before, and nothing is written.
    fn claim<T: DayItem>(&self, record: &T) -> Result<Option<T>, StoreError> {
        let (pk, sk) = record.keys();
        let item = to_item(record, pk.clone(), sk.clone())?;
        let condition = Condition {
            expression: "attribute_not_exists(pk)",
            names: Vec::new(),
            values: Vec::new(),
        };
        if self.put_item(item, Some(condition))? {
            return Ok(None);
        }
        let stored = self
            .get_item(&pk, &sk)?
            .ok_or_else(|| StoreError::Dynamo("A claimed day's item is not stored".to_owned()))?;
        Ok(Some(day_from_item(stored)?))
    }

    /// Writes `result` on the day's claim at `pk`, `sk`, a watch's or the owner's, once.
    fn record<T: DayItem>(
        &self,
        pk: &str,
        sk: &str,
        result: &DayResult,
    ) -> Result<ResultWrite, StoreError> {
        let Some(item) = self.get_item(pk, sk)? else {
            return Ok(ResultWrite::NoClaim);
        };
        // The claim's own `claimedAt`, as stored, which the put's condition compares.
        let claimed_at = item.get("claimedAt").cloned();
        let mut record: T = day_from_item(item)?;
        if record.result().is_some() {
            return Ok(ResultWrite::AlreadyRecorded);
        }
        let claimed_at = claimed_at.ok_or_else(|| {
            StoreError::Dynamo("A claimed day's item has no claimedAt".to_owned())
        })?;
        record.set_result(result.clone());
        // The claim's fields never change, so the whole item is put again with the result, on the
        // condition that it is still the claim read and still holds none: a claim deleted and
        // made again between the read and the put keeps its own `claimedAt`. A `PutItem` keeps
        // every role to the four calls the history makes (D47): no role needs `UpdateItem`.
        let condition = Condition {
            expression: "attribute_exists(pk) AND #claimedAt = :claimedAt AND \
                         (attribute_not_exists(#result) OR attribute_type(#result, :null))",
            names: vec![("#claimedAt", "claimedAt"), ("#result", "result")],
            values: vec![
                (":claimedAt", claimed_at),
                (":null", AttributeValue::S("NULL".to_owned())),
            ],
        };
        if self.put_item(
            to_item(&record, pk.to_owned(), sk.to_owned())?,
            Some(condition),
        )? {
            return Ok(ResultWrite::Written);
        }
        // The condition failed: between the read and the put, the claim was deleted, or another
        // run recorded its result, or the claim was deleted and made again, which is no longer
        // the claim this call read and is left to the run that made it.
        match self.get_item(pk, sk)?.map(day_from_item::<T>).transpose()? {
            None => Ok(ResultWrite::NoClaim),
            Some(stored) if stored.result().is_some() => Ok(ResultWrite::AlreadyRecorded),
            Some(_) => Err(StoreError::Dynamo(
                "The day's claim was made again while its result was written, and nothing was \
                 written"
                    .to_owned(),
            )),
        }
    }

    /// Runs one of the SDK's calls to its end, or until the store's deadline, if it has one:
    /// none is started once the deadline has passed, and one still running then is dropped, which
    /// cuts it off. Either is an SDK timeout whose text is [`DEADLINE_PASSED`].
    fn block_on<T, E, R>(
        &self,
        future: impl Future<Output = Result<T, SdkError<E, R>>>,
    ) -> Result<T, SdkError<E, R>> {
        let Some(deadline) = self.deadline else {
            return self.runtime.block_on(future);
        };
        if Instant::now() >= deadline {
            return Err(SdkError::timeout_error(DEADLINE_PASSED));
        }
        self.runtime.block_on(async move {
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), future)
                .await
                .unwrap_or_else(|_| Err(SdkError::timeout_error(DEADLINE_PASSED)))
        })
    }

    /// One item, read consistently, if it is stored.
    fn get_item(&self, pk: &str, sk: &str) -> Result<Option<Item>, StoreError> {
        let output = self
            .block_on(
                self.client
                    .get_item()
                    .table_name(&self.table)
                    .key("pk", AttributeValue::S(pk.to_owned()))
                    .key("sk", AttributeValue::S(sk.to_owned()))
                    .consistent_read(true)
                    .send(),
            )
            .map_err(|error| dynamo(&error))?;
        Ok(output.item)
    }

    /// Every item under `pk` whose `sk` begins with `prefix`, read consistently, every page, in
    /// the table's order of `sk`.
    fn query_all(&self, pk: &str, prefix: &str) -> Result<Vec<Item>, StoreError> {
        let stream = self
            .client
            .query()
            .table_name(&self.table)
            .key_condition_expression("pk = :pk AND begins_with(sk, :prefix)")
            .expression_attribute_values(":pk", AttributeValue::S(pk.to_owned()))
            .expression_attribute_values(":prefix", AttributeValue::S(prefix.to_owned()))
            .consistent_read(true)
            .into_paginator()
            .items()
            .send();
        let items: Result<Vec<Item>, _> = self.block_on(stream.collect());
        items.map_err(|error| dynamo(&error))
    }

    /// Every item under `pk` whose `sk` is from `low` to `high`, both included, read consistently,
    /// every page, in the table's order of `sk`.
    fn query_between(&self, pk: &str, low: &str, high: &str) -> Result<Vec<Item>, StoreError> {
        let stream = self
            .client
            .query()
            .table_name(&self.table)
            .key_condition_expression("pk = :pk AND sk BETWEEN :low AND :high")
            .expression_attribute_values(":pk", AttributeValue::S(pk.to_owned()))
            .expression_attribute_values(":low", AttributeValue::S(low.to_owned()))
            .expression_attribute_values(":high", AttributeValue::S(high.to_owned()))
            .consistent_read(true)
            .into_paginator()
            .items()
            .send();
        let items: Result<Vec<Item>, _> = self.block_on(stream.collect());
        items.map_err(|error| dynamo(&error))
    }

    /// The last item under `pk` whose `sk` begins with `prefix`, in the table's order of `sk`, read
    /// consistently: one `Query`, newest first, limit 1.
    fn query_newest(&self, pk: &str, prefix: &str) -> Result<Option<Item>, StoreError> {
        let output = self
            .block_on(
                self.client
                    .query()
                    .table_name(&self.table)
                    .key_condition_expression("pk = :pk AND begins_with(sk, :prefix)")
                    .expression_attribute_values(":pk", AttributeValue::S(pk.to_owned()))
                    .expression_attribute_values(":prefix", AttributeValue::S(prefix.to_owned()))
                    .consistent_read(true)
                    .scan_index_forward(false)
                    .limit(1)
                    .send(),
            )
            .map_err(|error| dynamo(&error))?;
        Ok(output.items.unwrap_or_default().into_iter().next())
    }

    /// Puts one item whole, on `condition` if one is given: `Ok(false)`, writing nothing, when the
    /// condition fails.
    fn put_item(&self, item: Item, condition: Option<Condition>) -> Result<bool, StoreError> {
        let mut request = self
            .client
            .put_item()
            .table_name(&self.table)
            .set_item(Some(item));
        if let Some(condition) = condition {
            request = request.condition_expression(condition.expression);
            for (name, attribute) in condition.names {
                request = request.expression_attribute_names(name, attribute);
            }
            for (name, value) in condition.values {
                request = request.expression_attribute_values(name, value);
            }
        }
        match self.block_on(request.send()) {
            Ok(_) => Ok(true),
            Err(error)
                if error
                    .as_service_error()
                    .is_some_and(PutItemError::is_conditional_check_failed_exception) =>
            {
                Ok(false)
            }
            Err(error) => Err(dynamo(&error)),
        }
    }

    /// Deletes one item, with no condition: deleting one that is not there does nothing.
    fn delete_item(&self, pk: String, sk: String) -> Result<(), StoreError> {
        self.block_on(
            self.client
                .delete_item()
                .table_name(&self.table)
                .key("pk", AttributeValue::S(pk))
                .key("sk", AttributeValue::S(sk))
                .send(),
        )
        .map_err(|error| dynamo(&error))?;
        Ok(())
    }

    /// Puts a version on the condition that no version is stored under its number, or the one
    /// stored holds the same record.
    fn put_version(&self, version: &Version) -> Result<(), StoreError> {
        let key = version.sailing.key();
        let item = version_item(version)?;
        let record = item
            .get("sailing")
            .cloned()
            .ok_or_else(|| StoreError::Dynamo("A version's record was not written".to_owned()))?;
        let condition = Condition {
            expression: "attribute_not_exists(pk) OR #sailing = :sailing",
            names: vec![("#sailing", "sailing")],
            values: vec![(":sailing", record)],
        };
        if self.put_item(item, Some(condition))? {
            Ok(())
        } else {
            Err(StoreError::VersionTaken {
                key,
                number: version.number,
            })
        }
    }
}

/// A condition on a put: its expression, and the names and values it uses.
struct Condition {
    expression: &'static str,
    names: Vec<(&'static str, &'static str)>,
    values: Vec<(&'static str, AttributeValue)>,
}

impl Store for DynamoStore {
    type Error = StoreError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, StoreError> {
        let last_success = self
            .checks(search)?
            .into_iter()
            .filter(|check| matches!(check.result, CheckResult::Read { .. }))
            .map(|check| check.day)
            .max();
        Ok(SearchState {
            last_success,
            listings: self.listings(search)?,
        })
    }

    fn listing(&self, search: &SearchId, key: &SailingKey) -> Result<Option<Listing>, StoreError> {
        let pk = search_pk(search);
        self.get_item(&pk, &listed_sk(key)?)?
            .map(|item| {
                from_item(item, |listing: &Listing| {
                    Ok((pk.clone(), listed_sk(&listing.key)?))
                })
            })
            .transpose()
    }

    fn listings(&self, search: &SearchId) -> Result<BTreeMap<SailingKey, Listing>, StoreError> {
        let pk = search_pk(search);
        let mut listings = BTreeMap::new();
        for item in self.query_all(&pk, LISTED)? {
            let listing: Listing = from_item(item, |listing: &Listing| {
                Ok((pk.clone(), listed_sk(&listing.key)?))
            })?;
            listings.insert(listing.key.clone(), listing);
        }
        Ok(listings)
    }

    fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, StoreError> {
        let pk = search_pk(search);
        self.query_newest(&pk, CHECK)?
            .map(|item| check_from_item(&pk, item))
            .transpose()
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, StoreError> {
        let mut latest = BTreeMap::new();
        for key in keys {
            let pk = sailing_pk(key)?;
            if let Some(item) = self.query_newest(&pk, V)? {
                let version = version_from_item(item)?;
                latest.insert(key.clone(), version);
            }
        }
        Ok(latest)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, StoreError> {
        let pk = sailing_pk(key)?;
        if number > MAX_VERSION {
            return Ok(None);
        }
        self.get_item(&pk, &version_sk(number))?
            .map(version_from_item)
            .transpose()
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, StoreError> {
        let pk = search_pk(search);
        self.get_item(&pk, &check_sk(day))?
            .map(|item| check_from_item(&pk, item))
            .transpose()
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), StoreError> {
        let pk = search_pk(search);
        match write {
            Write::Version(version) => self.put_version(version),
            Write::Listing(listing) => {
                let item = to_item(listing, pk, listed_sk(&listing.key)?)?;
                self.put_item(item, None).map(drop)
            }
            Write::Change(change) => {
                let item = to_item(change, pk, change_sk(change.day, &change.key)?)?;
                self.put_item(item, None).map(drop)
            }
            Write::RetractChange { day, key } => self.delete_item(pk, change_sk(*day, key)?),
            Write::RetractListing(key) => self.delete_item(pk, listed_sk(key)?),
            Write::Check(_) => Err(StoreError::CheckThroughPut),
        }
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, StoreError> {
        let item = to_item(check, search_pk(search), check_sk(check.day))?;
        self.put_item(
            item,
            Some(Condition {
                expression: "attribute_not_exists(pk)",
                names: Vec::new(),
                values: Vec::new(),
            }),
        )
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, StoreError> {
        let pk = search_pk(search);
        let mut checks = self
            .query_all(&pk, CHECK)?
            .into_iter()
            .map(|item| check_from_item(&pk, item))
            .collect::<Result<Vec<_>, _>>()?;
        checks.sort_by_key(|check| check.day);
        Ok(checks)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, StoreError> {
        let pk = search_pk(search);
        changes_from(&pk, self.query_all(&pk, CHANGE)?)
    }

    fn changes_since(&self, search: &SearchId, first: Date) -> Result<Vec<Change>, StoreError> {
        let pk = search_pk(search);
        // One `Query` on `CHANGE#<first>` to the end of the prefix: every sort key of a change
        // begins with `CHANGE#` and a day, so it falls in the range from its day on, and no
        // check's, listing's or other item's does.
        let low = format!("{CHANGE}{first}");
        changes_from(&pk, self.query_between(&pk, &low, CHANGE_END)?)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, StoreError> {
        let pk = sailing_pk(key)?;
        let mut versions = self
            .query_all(&pk, V)?
            .into_iter()
            .map(version_from_item)
            .collect::<Result<Vec<_>, _>>()?;
        versions.sort_by_key(|version| version.number);
        Ok(versions)
    }

    fn versions_from(&self, key: &SailingKey, first: u32) -> Result<Vec<Version>, StoreError> {
        let pk = sailing_pk(key)?;
        // No key holds a number past `MAX_VERSION`, so none is stored from there on.
        if first > MAX_VERSION {
            return Ok(Vec::new());
        }
        // One `Query` on `V#<first>` to `V#<MAX_VERSION>`: a version's sort key is `V#` and six
        // digits, so the text's order is the numbers', and no other item under a sailing's key
        // begins with `V#`.
        let mut versions = self
            .query_between(&pk, &version_sk(first), &version_sk(MAX_VERSION))?
            .into_iter()
            .map(version_from_item)
            .collect::<Result<Vec<_>, _>>()?;
        versions.sort_by_key(|version| version.number);
        Ok(versions)
    }
}

impl WatchStore for DynamoStore {
    type Error = StoreError;

    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, StoreError> {
        let mut watches: Vec<(String, Result<Watch, UnreadableWatch>)> = self
            .query_all(WATCHES, WATCH)?
            .into_iter()
            .map(|item| {
                let id = stored_watch_id(&item);
                let watch = watch_from_item(item)
                    .map_err(|error| UnreadableWatch::new(&id, &unreadable_why(&error)));
                (id, watch)
            })
            .collect();
        watches.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(watches.into_iter().map(|(_, watch)| watch).collect())
    }

    fn claim_day(
        &mut self,
        watch: &WatchId,
        day: Date,
        claimed_at: history::UtcSeconds,
    ) -> Result<Claim, StoreError> {
        let record = DayRecord {
            watch: watch.clone(),
            day,
            claimed_at,
            result: None,
        };
        Ok(match self.claim(&record)? {
            None => Claim::Claimed,
            Some(stored) => Claim::AlreadyClaimed(stored),
        })
    }

    fn record_result(
        &mut self,
        watch: &WatchId,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, StoreError> {
        self.record::<DayRecord>(&day_pk(watch), &day_sk(day), result)
    }

    fn claim_owner_day(
        &mut self,
        day: Date,
        claimed_at: history::UtcSeconds,
    ) -> Result<OwnerClaim, StoreError> {
        let record = OwnerDayRecord {
            day,
            claimed_at,
            result: None,
        };
        Ok(match self.claim(&record)? {
            None => OwnerClaim::Claimed,
            Some(stored) => OwnerClaim::AlreadyClaimed(stored),
        })
    }

    fn record_owner_result(
        &mut self,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, StoreError> {
        self.record::<OwnerDayRecord>(OWNER, &day_sk(day), result)
    }

    fn alert_state(&self, search: &SearchId) -> Result<Option<AlertState>, StoreError> {
        let pk = search_pk(search);
        self.get_item(&pk, ALERT)?
            .map(|item| from_item(item, |_: &AlertState| Ok((pk.clone(), ALERT.to_owned()))))
            .transpose()
    }

    fn put_alert_state(&mut self, search: &SearchId, state: &AlertState) -> Result<(), StoreError> {
        let item = to_item(state, search_pk(search), ALERT.to_owned())?;
        self.put_item(item, None).map(drop)
    }
}

/// The search's `META` item's sort key.
const META: &str = "META";
/// The prefix of a check's sort key.
const CHECK: &str = "CHECK#";
/// The prefix of a listing's sort key.
const LISTED: &str = "LISTED#";
/// The prefix of a change's sort key.
const CHANGE: &str = "CHANGE#";
/// The least string past every sort key that begins with [`CHANGE`]: its last character, `#`, made
/// the next one, `$`. No item has it as its sort key, and every change's is below it.
const CHANGE_END: &str = "CHANGE$";
/// The prefix of a version's sort key.
const V: &str = "V#";
/// The partition key of every watch's item.
const WATCHES: &str = "WATCHES";
/// The prefix of a watch's sort key, and of the partition key of its days.
const WATCH: &str = "WATCH#";
/// The partition key of the admins' day (`OWNER`, `DAY#<YYYY-MM-DD>`), which keeps the retired
/// owner's key (E0.9-T02-S02, D147).
const OWNER: &str = "OWNER";
/// The prefix of a watch's day's sort key.
const DAY: &str = "DAY#";
/// The sort key of a search's alert state, under the search's partition key. **It MUST begin with
/// none of the prefixes the history's queries use**, [`CHECK`], [`LISTED`] and [`CHANGE`].
const ALERT: &str = "ALERT";

/// A search's partition key, `SEARCH#<id>`.
fn search_pk(search: &SearchId) -> String {
    format!("SEARCH#{}", search.as_str())
}

/// The sailing key's text, refused when it is over [`MAX_KEY_BYTES`] or its ship is empty.
fn key_text(key: &SailingKey) -> Result<String, StoreError> {
    if key.ship.is_empty() {
        return Err(StoreError::EmptyShip { key: key.clone() });
    }
    let text = encode_sailing_key(key);
    if text.len() > MAX_KEY_BYTES {
        return Err(StoreError::KeyTooLong { key: key.clone() });
    }
    Ok(text)
}

/// A sailing's partition key, `SAILING#<sailing key>`.
fn sailing_pk(key: &SailingKey) -> Result<String, StoreError> {
    Ok(format!("SAILING#{}", key_text(key)?))
}

/// A check's sort key, `CHECK#<YYYY-MM-DD>`.
fn check_sk(day: Date) -> String {
    format!("{CHECK}{day}")
}

/// A listing's sort key, `LISTED#<sailing key>`.
fn listed_sk(key: &SailingKey) -> Result<String, StoreError> {
    Ok(format!("{LISTED}{}", key_text(key)?))
}

/// The changes the items hold, checked against their keys, by day and then by sailing.
fn changes_from(pk: &str, items: Vec<Item>) -> Result<Vec<Change>, StoreError> {
    let mut changes = items
        .into_iter()
        .map(|item| {
            from_item(item, |change: &Change| {
                Ok((pk.to_owned(), change_sk(change.day, &change.key)?))
            })
        })
        .collect::<Result<Vec<Change>, _>>()?;
    changes.sort_by(|a, b| (a.day, &a.key).cmp(&(b.day, &b.key)));
    Ok(changes)
}

/// A change's sort key, `CHANGE#<YYYY-MM-DD>#<sailing key>`.
fn change_sk(day: Date, key: &SailingKey) -> Result<String, StoreError> {
    Ok(format!("{CHANGE}{day}#{}", key_text(key)?))
}

/// A watch's day's partition key, `WATCH#<id>`.
fn day_pk(watch: &WatchId) -> String {
    format!("{WATCH}{}", watch.as_str())
}

/// A watch's day's sort key, `DAY#<YYYY-MM-DD>`.
fn day_sk(day: Date) -> String {
    format!("{DAY}{day}")
}

/// A watch's item's sort key, `WATCH#<id>`.
fn watch_sk(watch: &WatchId) -> String {
    format!("{WATCH}{}", watch.as_str())
}

/// A version's sort key, `V#<nnnnnn>`, for a number no higher than [`MAX_VERSION`].
fn version_sk(number: u32) -> String {
    format!("{V}{number:06}")
}

/// The cruise line's name in the `sailing` crate's JSON, such as `celebrity`.
fn cruise_line_name(line: CruiseLine) -> String {
    match serde_json::to_value(line) {
        Ok(Value::String(name)) => name,
        // A cruise line is a unit variant, which serde writes as a string.
        _ => unreachable!("A cruise line is written as a string"),
    }
}

/// An item holding only its keys.
fn keyed(pk: String, sk: String) -> Item {
    HashMap::from([
        ("pk".to_owned(), AttributeValue::S(pk)),
        ("sk".to_owned(), AttributeValue::S(sk)),
    ])
}

/// The item for `value`: its keys, and each of its JSON fields as an attribute.
fn to_item<T: Serialize>(value: &T, pk: String, sk: String) -> Result<Item, StoreError> {
    let Value::Object(fields) = serde_json::to_value(value).map_err(|error| {
        StoreError::Dynamo(format!("An item could not be written as JSON: {error}"))
    })?
    else {
        return Err(StoreError::Dynamo(
            "An item was not written as a JSON object".to_owned(),
        ));
    };
    let mut item = keyed(pk, sk);
    item.extend(
        fields
            .into_iter()
            .map(|(name, value)| (name, to_attribute(value))),
    );
    Ok(item)
}

/// The value an item holds, read from its attributes but its keys, and refused unless `keys`
/// gives back the item's own `pk` and `sk` from it.
fn from_item<T: DeserializeOwned>(
    mut item: Item,
    keys: impl FnOnce(&T) -> Result<(String, String), StoreError>,
) -> Result<T, StoreError> {
    let pk = take_key(&mut item, "pk");
    let sk = take_key(&mut item, "sk");
    // A watch's item holds addresses, which no error text MAY carry (D92).
    let unreadable = |why: String| StoreError::Unreadable {
        pk: watch::hide_addresses(&pk),
        sk: watch::hide_addresses(&sk),
        why: watch::hide_addresses(&why),
    };
    let fields = item
        .into_iter()
        .map(|(name, attribute)| {
            from_attribute(attribute)
                .map(|value| (name.clone(), value))
                .map_err(|why| unreadable(format!("Its attribute `{name}` {why}")))
        })
        .collect::<Result<Map<String, Value>, _>>()?;
    let value: T = serde_json::from_value(Value::Object(fields))
        .map_err(|error| unreadable(format!("Its attributes are not its type's: {error}")))?;
    let own = keys(&value).map_err(|error| unreadable(error.to_string()))?;
    if own != (pk.clone(), sk.clone()) {
        return Err(unreadable(format!(
            "Its attributes give the keys {} and {}",
            own.0, own.1
        )));
    }
    Ok(value)
}

/// Takes a key out of an item: its text, or an empty string when it has none.
fn take_key(item: &mut Item, name: &str) -> String {
    match item.remove(name) {
        Some(AttributeValue::S(text)) => text,
        _ => String::new(),
    }
}

/// A check read back from its item.
fn check_from_item(pk: &str, item: Item) -> Result<CheckRecord, StoreError> {
    from_item(item, |check: &CheckRecord| {
        Ok((pk.to_owned(), check_sk(check.day)))
    })
}

/// A watch read back from its item, refused unless its id gives back the item's keys.
fn watch_from_item(item: Item) -> Result<Watch, StoreError> {
    from_item(item, |watch: &Watch| {
        Ok((WATCHES.to_owned(), watch_sk(watch.id())))
    })
}

/// A day's item, a watch's or the owner's: claimed once, its result written once.
trait DayItem: Serialize + DeserializeOwned {
    /// The item's `pk` and `sk`, from its own fields.
    fn keys(&self) -> (String, String);
    /// Its result, once recorded.
    fn result(&self) -> Option<&DayResult>;
    /// Sets its result.
    fn set_result(&mut self, result: DayResult);
}

impl DayItem for DayRecord {
    fn keys(&self) -> (String, String) {
        (day_pk(&self.watch), day_sk(self.day))
    }

    fn result(&self) -> Option<&DayResult> {
        self.result.as_ref()
    }

    fn set_result(&mut self, result: DayResult) {
        self.result = Some(result);
    }
}

impl DayItem for OwnerDayRecord {
    fn keys(&self) -> (String, String) {
        (OWNER.to_owned(), day_sk(self.day))
    }

    fn result(&self) -> Option<&DayResult> {
        self.result.as_ref()
    }

    fn set_result(&mut self, result: DayResult) {
        self.result = Some(result);
    }
}

/// A day, a watch's or the owner's, read back from its item.
fn day_from_item<T: DayItem>(item: Item) -> Result<T, StoreError> {
    from_item(item, |record: &T| Ok(record.keys()))
}

/// A watch's item's id as stored: what its `sk` holds after `WATCH#`, or its whole `sk` when it
/// does not begin so. Its `@` words are hidden by [`UnreadableWatch::new`].
fn stored_watch_id(item: &Item) -> String {
    let sk = match item.get("sk") {
        Some(AttributeValue::S(sk)) => sk.as_str(),
        _ => "",
    };
    sk.strip_prefix(WATCH).unwrap_or(sk).to_owned()
}

/// Why an item is unreadable: the sentence of a [`StoreError::Unreadable`], or the error's text.
fn unreadable_why(error: &StoreError) -> String {
    match error {
        StoreError::Unreadable { why, .. } => why.clone(),
        other => other.to_string(),
    }
}

/// A version's item: its fields, with its `sailing` one string holding the record's JSON.
fn version_item(version: &Version) -> Result<Item, StoreError> {
    let key = version.sailing.key();
    if version.number > MAX_VERSION {
        return Err(StoreError::VersionTooHigh {
            key,
            number: version.number,
        });
    }
    let record = serde_json::to_string(&version.sailing).map_err(|error| {
        StoreError::Dynamo(format!("A version's record could not be written: {error}"))
    })?;
    let mut item = to_item(version, sailing_pk(&key)?, version_sk(version.number))?;
    item.insert("sailing".to_owned(), AttributeValue::S(record));
    Ok(item)
}

/// A version read back from its item, its `sailing` string read as the record's JSON.
fn version_from_item(mut item: Item) -> Result<Version, StoreError> {
    if let Some(AttributeValue::S(record)) = item.get("sailing") {
        let parsed = serde_json::from_str::<Value>(record).map_err(|error| {
            let pk = item.get("pk").and_then(|pk| pk.as_s().ok()).cloned();
            let sk = item.get("sk").and_then(|sk| sk.as_s().ok()).cloned();
            StoreError::Unreadable {
                pk: pk.unwrap_or_default(),
                sk: sk.unwrap_or_default(),
                why: format!("Its record is not JSON: {error}"),
            }
        })?;
        item.insert("sailing".to_owned(), to_attribute(parsed));
    }
    from_item(item, |version: &Version| {
        if version.number > MAX_VERSION {
            return Err(StoreError::VersionTooHigh {
                key: version.sailing.key(),
                number: version.number,
            });
        }
        Ok((
            sailing_pk(&version.sailing.key())?,
            version_sk(version.number),
        ))
    })
}

/// A JSON value as `DynamoDB`'s own type: a string `S`, a number `N`, a boolean `BOOL`, a null
/// `NULL`, a list `L` or a map `M`.
fn to_attribute(value: Value) -> AttributeValue {
    match value {
        Value::Null => AttributeValue::Null(true),
        Value::Bool(flag) => AttributeValue::Bool(flag),
        Value::Number(number) => AttributeValue::N(number.to_string()),
        Value::String(text) => AttributeValue::S(text),
        Value::Array(values) => AttributeValue::L(values.into_iter().map(to_attribute).collect()),
        Value::Object(fields) => AttributeValue::M(
            fields
                .into_iter()
                .map(|(name, value)| (name, to_attribute(value)))
                .collect(),
        ),
    }
}

/// The reverse of [`to_attribute`]: the JSON value of an attribute of one of its six types, or
/// why it is none, as the end of a sentence.
fn from_attribute(attribute: AttributeValue) -> Result<Value, String> {
    Ok(match attribute {
        AttributeValue::Null(_) => Value::Null,
        AttributeValue::Bool(flag) => Value::Bool(flag),
        AttributeValue::N(text) => Value::Number(
            serde_json::from_str::<Number>(&text)
                .map_err(|_| format!("holds the number {text:?}, which JSON cannot"))?,
        ),
        AttributeValue::S(text) => Value::String(text),
        AttributeValue::L(values) => Value::Array(
            values
                .into_iter()
                .map(from_attribute)
                .collect::<Result<_, _>>()?,
        ),
        AttributeValue::M(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(name, value)| from_attribute(value).map(|value| (name, value)))
                .collect::<Result<_, _>>()?,
        ),
        _ => return Err("is of a type the store never writes".to_owned()),
    })
}

/// A `DynamoDB` or SDK failure as a [`StoreError::Dynamo`], with the SDK's whole account of it,
/// its account ids hidden.
fn dynamo<E, R>(error: &SdkError<E, R>) -> StoreError
where
    E: std::error::Error + 'static,
    R: fmt::Debug,
{
    StoreError::Dynamo(hide_account_ids(&DisplayErrorContext(error).to_string()))
}

/// The text with each run of exactly 12 digits, the length of an AWS account id, replaced by
/// `<account id>`: an access-denied error quotes ARNs, which hold one, and a [`StoreError`] MUST
/// NOT carry it into a log or a job summary. A run of another length is kept. It is public so that
/// another AWS service's error text, such as SES's in the notifier, is hidden the same way (D92).
#[must_use]
pub fn hide_account_ids(text: &str) -> String {
    let mut hidden = String::with_capacity(text.len());
    let mut digits = String::new();
    for character in text.chars().chain(std::iter::once('\0')) {
        if character.is_ascii_digit() {
            digits.push(character);
            continue;
        }
        if digits.len() == 12 {
            hidden.push_str("<account id>");
        } else {
            hidden.push_str(&digits);
        }
        digits.clear();
        if character != '\0' {
            hidden.push(character);
        }
    }
    hidden
}

/// Why a read or a write failed. Its text is a sentence for a person, and holds no secret.
#[derive(Debug)]
#[non_exhaustive]
pub enum StoreError {
    /// `DynamoDB`, or the SDK, failed.
    Dynamo(String),
    /// A version is stored under the number with another record: the number is never reused.
    VersionTaken {
        /// The sailing.
        key: SailingKey,
        /// The version's number.
        number: u32,
    },
    /// A version's number past 999999, which `V#<nnnnnn>` cannot hold.
    VersionTooHigh {
        /// The sailing.
        key: SailingKey,
        /// The version's number.
        number: u32,
    },
    /// A sailing key whose text in a table key is over 900 bytes.
    KeyTooLong {
        /// The sailing.
        key: SailingKey,
    },
    /// A sailing key whose ship's name is empty, which a table key MUST NOT hold.
    EmptyShip {
        /// The sailing.
        key: SailingKey,
    },
    /// `put` was given a [`Write::Check`], which goes through `put_check_if_absent` only.
    CheckThroughPut,
    /// A sailing's id could not be settled (E0.8-T06-S01): a new id's lookup already held by
    /// another sailing, or an id item refused as present and then not found. Nothing more was
    /// written.
    SailingIdUnsettled {
        /// The sailing.
        key: SailingKey,
    },
    /// A stored item that cannot be read back as its type.
    Unreadable {
        /// The item's partition key.
        pk: String,
        /// The item's sort key.
        sk: String,
        /// Why it cannot be read, as a sentence.
        why: String,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dynamo(detail) => write!(f, "DynamoDB failed: {detail}"),
            Self::VersionTaken { key, number } => write!(
                f,
                "Version {number} of {} is stored with another record",
                encode_sailing_key(key)
            ),
            Self::VersionTooHigh { key, number } => write!(
                f,
                "Version {number} of {} is past {MAX_VERSION}, the highest a table key holds",
                encode_sailing_key(key)
            ),
            Self::KeyTooLong { key } => write!(
                f,
                "The sailing key {} is over {MAX_KEY_BYTES} bytes",
                encode_sailing_key(key)
            ),
            Self::EmptyShip { key } => write!(
                f,
                "The sailing key {} has an empty ship's name",
                encode_sailing_key(key)
            ),
            Self::CheckThroughPut => {
                f.write_str("A check is written only if absent, never through put")
            }
            Self::SailingIdUnsettled { key } => write!(
                f,
                "The id of the sailing {} could not be settled, and nothing more was written",
                encode_sailing_key(key)
            ),
            Self::Unreadable { pk, sk, why } => {
                write!(f, "The item {pk:?}, {sk:?} cannot be read: {why}")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// The sailing key's text in a table key (docs/history-table.md, D75): `<line>|<ship>|<date>`,
/// with `%`, `#` and `|` percent-encoded in the ship, in one pass.
#[must_use]
pub fn encode_sailing_key(key: &SailingKey) -> String {
    let mut text = cruise_line_name(key.cruise_line);
    text.push('|');
    for character in key.ship.chars() {
        match character {
            '%' => text.push_str("%25"),
            '#' => text.push_str("%23"),
            '|' => text.push_str("%7C"),
            other => text.push(other),
        }
    }
    // Writing to a String cannot fail.
    let _ = write!(text, "|{}", key.departure);
    text
}

/// The reverse of [`encode_sailing_key`], in one pass, left to right.
///
/// It refuses text that [`encode_sailing_key`] would not write: one that is not three parts, an
/// unknown cruise line, an empty ship's name, a raw `#` in it, a `%` not followed by `25`, `23` or
/// `7C`, or a date not written `YYYY-MM-DD`.
///
/// # Errors
///
/// A [`SailingKeyError`] when `text` is not a sailing key.
pub fn decode_sailing_key(text: &str) -> Result<SailingKey, SailingKeyError> {
    let refuse =
        |why: &str| SailingKeyError(format!("The text {text:?} is not a sailing key: {why}"));
    let mut parts = text.split('|');
    let (Some(line), Some(ship), Some(date), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(refuse("it is not three parts separated by '|'"));
    };
    let cruise_line: CruiseLine = serde_json::from_value(Value::String(line.to_owned()))
        .map_err(|_| refuse("its cruise line is not one"))?;
    if ship.is_empty() {
        return Err(refuse("its ship's name is empty"));
    }
    let mut decoded = String::with_capacity(ship.len());
    let mut rest = ship;
    while let Some(at) = rest.find(['%', '#']) {
        decoded.push_str(&rest[..at]);
        let escape = rest.get(at..at + 3);
        decoded.push(match escape {
            Some("%25") => '%',
            Some("%23") => '#',
            Some("%7C") => '|',
            _ if rest[at..].starts_with('#') => return Err(refuse("its ship's name holds a '#'")),
            _ => return Err(refuse("a '%' is not followed by 25, 23 or 7C")),
        });
        rest = &rest[at + 3..];
    }
    decoded.push_str(rest);
    let departure: Date = date
        .parse()
        .map_err(|_| refuse("its date is not a real one written YYYY-MM-DD"))?;
    Ok(SailingKey {
        cruise_line,
        ship: decoded,
        departure,
    })
}

/// Why text is not a sailing key. Its text is a sentence for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SailingKeyError(String);

impl fmt::Display for SailingKeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SailingKeyError {}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use aws_sdk_dynamodb::types::AttributeValue;
    use history::{
        Change, ChangeKind, CheckRecord, CheckResult, Listing, Span, UtcSeconds, Version,
    };
    use sailing::{
        CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
    };
    use serde_json::json;

    use super::{
        ALERT, CHANGE, CHANGE_END, CHECK, DayItem, Item, LISTED, MAX_VERSION, META, StoreError,
        WATCHES, change_sk, check_from_item, check_sk, day_from_item, day_pk, day_sk,
        decode_sailing_key, encode_sailing_key, from_attribute, from_item, hide_account_ids,
        key_text, listed_sk, search_pk, stored_watch_id, to_attribute, to_item, version_from_item,
        version_item, version_sk, watch_from_item, watch_sk,
    };

    fn date(text: &str) -> Date {
        text.parse().expect("A real date")
    }

    fn key(line: CruiseLine, ship: &str, departure: &str) -> SailingKey {
        SailingKey {
            cruise_line: line,
            ship: ship.to_owned(),
            departure: date(departure),
        }
    }

    fn sailing(ship: &str, port: &str) -> Sailing {
        let departure = date("2028-01-17");
        Sailing {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure,
            itinerary: Itinerary {
                code: "EC12D059".to_owned(),
                title: "12 Night Ultimate Southern Caribbean".to_owned(),
            },
            days: vec![Day::port(
                departure,
                Port {
                    name: port.to_owned(),
                    arrival: None,
                    departure: None,
                },
            )],
        }
    }

    fn text(attribute: Option<&AttributeValue>) -> &str {
        attribute
            .and_then(|attribute| attribute.as_s().ok())
            .expect("A string attribute")
    }

    #[test]
    fn the_documents_examples_are_encoded_and_decoded() {
        let examples = [
            (
                key(CruiseLine::Celebrity, "Celebrity Eclipse", "2028-01-17"),
                "celebrity|Celebrity Eclipse|2028-01-17",
            ),
            (
                key(CruiseLine::Celebrity, "Ship #1", "2028-01-17"),
                "celebrity|Ship %231|2028-01-17",
            ),
            (
                key(CruiseLine::Celebrity, "Ship %23", "2028-01-17"),
                "celebrity|Ship %2523|2028-01-17",
            ),
            (
                key(CruiseLine::Norwegian, "A|B", "2027-12-01"),
                "norwegian|A%7CB|2027-12-01",
            ),
            (
                key(CruiseLine::Celebrity, "%#|", "2028-01-17"),
                "celebrity|%25%23%7C|2028-01-17",
            ),
        ];
        for (sailing_key, written) in examples {
            assert_eq!(encode_sailing_key(&sailing_key), written);
            assert_eq!(decode_sailing_key(written), Ok(sailing_key));
        }
    }

    #[test]
    fn decoding_is_one_pass_so_an_escaped_percent_is_never_read_again() {
        let decoded = decode_sailing_key("celebrity|Ship %2523|2028-01-17").expect("A key");
        assert_eq!(decoded.ship, "Ship %23");
        assert_ne!(decoded.ship, "Ship #");
    }

    #[test]
    fn text_that_is_not_a_sailing_key_is_refused() {
        for text in [
            "celebrity|Ship %24|2028-01-17",
            "celebrity|Ship %7c|2028-01-17",
            "celebrity|Ship %2|2028-01-17",
            "celebrity|Ship %|2028-01-17",
            "celebrity|Ship #1|2028-01-17",
            "celebrity|Ship|With|Bar|2028-01-17",
            "celebrity|Celebrity Eclipse",
            "celebrity||2028-01-17",
            "carnival|Ship|2028-01-17",
            "Celebrity|Ship|2028-01-17",
            "celebrity|Ship|2028-1-17",
            "celebrity|Ship|2028-02-30",
            "",
        ] {
            let error = decode_sailing_key(text).expect_err(text);
            assert!(error.to_string().starts_with("The text "), "{error}");
        }
    }

    #[test]
    fn a_key_too_long_or_with_no_ship_is_refused_before_any_call() {
        let long = key(CruiseLine::Celebrity, &"x".repeat(900), "2028-01-17");
        assert!(matches!(
            key_text(&long),
            Err(StoreError::KeyTooLong { .. })
        ));
        assert!(matches!(
            listed_sk(&long),
            Err(StoreError::KeyTooLong { .. })
        ));
        let fits = key(CruiseLine::Celebrity, &"x".repeat(870), "2028-01-17");
        assert_eq!(key_text(&fits).expect("It fits").len(), 891);
        let empty = key(CruiseLine::Celebrity, "", "2028-01-17");
        assert!(matches!(
            key_text(&empty),
            Err(StoreError::EmptyShip { .. })
        ));
    }

    #[test]
    fn a_version_number_is_six_digits_and_one_past_them_is_refused() {
        assert_eq!(version_sk(1), "V#000001");
        assert_eq!(version_sk(999_999), "V#999999");
        let version = Version {
            number: 1_000_000,
            sailing: sailing("Celebrity Eclipse", "A"),
            first_read: UtcSeconds(1),
            last_read: UtcSeconds(2),
        };
        assert!(matches!(
            version_item(&version),
            Err(StoreError::VersionTooHigh {
                number: 1_000_000,
                ..
            })
        ));
    }

    #[test]
    fn json_is_converted_to_attributes_and_back() {
        let value = json!({
            "text": "a", "empty": "", "flag": true, "nothing": null,
            "numbers": [0, -7, 1_796_000_000, u64::MAX, 1.5],
            "nested": { "list": [], "map": {}, "deep": [{ "x": [null, false] }] },
        });
        let attribute = to_attribute(value.clone());
        assert_eq!(from_attribute(attribute), Ok(value));
        assert_eq!(to_attribute(json!(null)), AttributeValue::Null(true));
        assert_eq!(to_attribute(json!(true)), AttributeValue::Bool(true));
        assert_eq!(to_attribute(json!(42)), AttributeValue::N("42".to_owned()));
        assert_eq!(to_attribute(json!("s")), AttributeValue::S("s".to_owned()));
        assert_eq!(
            to_attribute(json!([1])),
            AttributeValue::L(vec![AttributeValue::N("1".to_owned())])
        );
        assert_eq!(
            to_attribute(json!({ "a": "b" })),
            AttributeValue::M(HashMap::from([(
                "a".to_owned(),
                AttributeValue::S("b".to_owned())
            )]))
        );
    }

    #[test]
    fn an_attribute_of_another_type_or_a_number_json_cannot_hold_is_refused() {
        assert!(from_attribute(AttributeValue::Ss(vec!["a".to_owned()])).is_err());
        assert!(from_attribute(AttributeValue::Ns(vec!["1".to_owned()])).is_err());
        assert!(from_attribute(AttributeValue::N("NaN".to_owned())).is_err());
        assert!(from_attribute(AttributeValue::L(vec![AttributeValue::Bs(Vec::new())])).is_err());
        assert_eq!(
            from_attribute(AttributeValue::N("1E+2".to_owned())),
            Ok(json!(100.0))
        );
    }

    #[test]
    fn a_version_is_stored_with_its_record_as_one_string() {
        let version = Version {
            number: 3,
            sailing: sailing("Ship #1", "Nassau"),
            first_read: UtcSeconds(1_796_000_000),
            last_read: UtcSeconds(1_796_086_400),
        };
        let item = version_item(&version).expect("A version's item");
        assert_eq!(
            text(item.get("pk")),
            "SAILING#celebrity|Ship %231|2028-01-17"
        );
        assert_eq!(text(item.get("sk")), "V#000003");
        assert_eq!(
            text(item.get("sailing")),
            serde_json::to_string(&version.sailing).expect("JSON")
        );
        assert_eq!(item.get("number"), Some(&AttributeValue::N("3".to_owned())));
        assert_eq!(
            item.get("firstRead"),
            Some(&AttributeValue::N("1796000000".to_owned()))
        );
        assert_eq!(
            item.get("lastRead"),
            Some(&AttributeValue::N("1796086400".to_owned()))
        );
        assert_eq!(item.len(), 6);
        assert_eq!(version_from_item(item).expect("It reads back"), version);
    }

    #[test]
    fn a_check_is_stored_with_its_result_as_a_map() {
        let pk = "SEARCH#abc";
        for result in [
            CheckResult::Read { sailings: 3 },
            CheckResult::Failed(Failure {
                reason: FailureReason::Unreachable,
                detail: "The site could not be reached".to_owned(),
            }),
        ] {
            let check = CheckRecord {
                day: date("2026-12-01"),
                read_at: UtcSeconds(1_796_000_000),
                requests: 2,
                elapsed_ms: None,
                result,
            };
            let item = to_item(&check, pk.to_owned(), check_sk(check.day)).expect("An item");
            assert_eq!(text(item.get("sk")), "CHECK#2026-12-01");
            assert_eq!(text(item.get("day")), "2026-12-01");
            let Some(AttributeValue::M(result)) = item.get("result") else {
                panic!("The result is a map");
            };
            assert!(result.contains_key("outcome"));
            assert_eq!(check_from_item(pk, item).expect("It reads back"), check);
        }
    }

    #[test]
    fn a_checks_time_is_an_n_attribute_left_out_when_none_and_refused_when_malformed() {
        let pk = "SEARCH#abc";
        let mut check = CheckRecord {
            day: date("2026-12-01"),
            read_at: UtcSeconds(1),
            requests: 1,
            elapsed_ms: Some(1_250),
            result: CheckResult::Read { sailings: 0 },
        };
        let item = to_item(&check, pk.to_owned(), check_sk(check.day)).expect("An item");
        assert_eq!(
            item.get("elapsedMs"),
            Some(&AttributeValue::N("1250".to_owned()))
        );
        assert_eq!(check_from_item(pk, item).expect("It reads back"), check);

        check.elapsed_ms = None;
        let item = to_item(&check, pk.to_owned(), check_sk(check.day)).expect("An item");
        assert!(!item.contains_key("elapsedMs"), "None is left out");
        assert_eq!(
            check_from_item(pk, item).expect("An older check reads"),
            check
        );

        for bad in [
            AttributeValue::N("-1".to_owned()),
            AttributeValue::N("1.5".to_owned()),
            AttributeValue::S("12".to_owned()),
            AttributeValue::Null(true),
        ] {
            let mut item = to_item(&check, pk.to_owned(), check_sk(check.day)).expect("An item");
            item.insert("elapsedMs".to_owned(), bad.clone());
            assert!(
                matches!(
                    check_from_item(pk, item),
                    Err(StoreError::Unreadable { .. })
                ),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_listing_and_a_change_are_stored_field_by_field_and_read_back() {
        let sailing_key = key(CruiseLine::Celebrity, "Celebrity Eclipse", "2028-01-17");
        let change = Change {
            day: date("2026-12-11"),
            key: sailing_key.clone(),
            kind: ChangeKind::New,
            before: None,
            after: Some(2),
        };
        let listing = Listing {
            key: sailing_key.clone(),
            version_seen: 2,
            spans: vec![
                Span {
                    first: date("2026-12-01"),
                    last: date("2026-12-01"),
                },
                Span {
                    first: date("2026-12-11"),
                    last: date("2026-12-11"),
                },
            ],
            listed: true,
            last_change: Some(change.clone()),
        };
        let pk = "SEARCH#abc".to_owned();
        let sk = listed_sk(&sailing_key).expect("A key");
        let item = to_item(&listing, pk.clone(), sk.clone()).expect("An item");
        assert_eq!(
            text(item.get("sk")),
            "LISTED#celebrity|Celebrity Eclipse|2028-01-17"
        );
        assert_eq!(item.get("listed"), Some(&AttributeValue::Bool(true)));
        let Some(AttributeValue::L(spans)) = item.get("spans") else {
            panic!("The spans are a list");
        };
        assert_eq!(spans.len(), 2);
        let read: Listing = from_item(item, |listing: &Listing| {
            Ok((pk.clone(), listed_sk(&listing.key)?))
        })
        .expect("It reads back");
        assert_eq!(read, listing);

        let item = to_item(&change, pk.clone(), "CHANGE#x".to_owned()).expect("An item");
        assert_eq!(item.get("before"), Some(&AttributeValue::Null(true)));
        assert_eq!(text(item.get("kind")), "new");
        let read: Change = from_item(item, |_: &Change| Ok((pk.clone(), "CHANGE#x".to_owned())))
            .expect("It reads back");
        assert_eq!(read, change);
    }

    #[test]
    fn an_item_whose_fields_disagree_with_its_keys_is_unreadable() {
        let check = CheckRecord {
            day: date("2026-12-01"),
            read_at: UtcSeconds(1),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 0 },
        };
        let item = to_item(
            &check,
            "SEARCH#abc".to_owned(),
            check_sk(date("2026-12-02")),
        )
        .expect("An item");
        let error = check_from_item("SEARCH#abc", item).expect_err("Its day disagrees");
        assert!(matches!(error, StoreError::Unreadable { .. }), "{error}");
        assert!(error.to_string().starts_with("The item "), "{error}");

        let mut item: Item =
            to_item(&check, "SEARCH#abc".to_owned(), check_sk(check.day)).expect("An item");
        item.insert("requests".to_owned(), AttributeValue::S("one".to_owned()));
        assert!(matches!(
            check_from_item("SEARCH#abc", item),
            Err(StoreError::Unreadable { .. })
        ));
    }

    /// A DynamoDB-JSON item, as `aws dynamodb put-item --item file://...` takes it, as the SDK's.
    fn dynamodb_json_item(text: &str) -> Item {
        fn attribute(value: &serde_json::Value) -> AttributeValue {
            let serde_json::Value::Object(typed) = value else {
                panic!("An attribute is an object");
            };
            assert_eq!(typed.len(), 1, "An attribute has one type");
            let (kind, inner) = typed.iter().next().expect("One entry");
            match (kind.as_str(), inner) {
                ("S", serde_json::Value::String(text)) => AttributeValue::S(text.clone()),
                ("N", serde_json::Value::String(text)) => AttributeValue::N(text.clone()),
                ("BOOL", serde_json::Value::Bool(flag)) => AttributeValue::Bool(*flag),
                ("NULL", serde_json::Value::Bool(true)) => AttributeValue::Null(true),
                ("L", serde_json::Value::Array(values)) => {
                    AttributeValue::L(values.iter().map(attribute).collect())
                }
                ("M", serde_json::Value::Object(fields)) => AttributeValue::M(
                    fields
                        .iter()
                        .map(|(name, value)| (name.clone(), attribute(value)))
                        .collect(),
                ),
                other => panic!("An attribute of a type the examples do not use: {other:?}"),
            }
        }
        let serde_json::Value::Object(fields) =
            serde_json::from_str(text).expect("The example is JSON")
        else {
            panic!("An item is an object");
        };
        fields
            .iter()
            .map(|(name, value)| (name.clone(), attribute(value)))
            .collect()
    }

    const WATCH_EXAMPLE: &str = include_str!("../../../infra/watch.example.json");
    const OWNED_WATCH_EXAMPLE: &str = include_str!("../../../infra/owned-watch.example.json");

    #[test]
    fn the_watch_example_reads_as_a_valid_watch_and_is_what_the_store_writes() {
        let item = dynamodb_json_item(WATCH_EXAMPLE);
        let watch = watch_from_item(item.clone()).expect("The example is a valid watch");
        assert_eq!(watch.id().as_str(), "jan-2028-caribbean");
        assert_eq!(watch.searches().len(), 2);
        let watch::Audience::Recipients(recipients) = watch.audience() else {
            panic!("The v0.6 example has recipients");
        };
        assert_eq!(recipients.len(), 2);
        assert_eq!(recipients[0].time_zone(), Some("Europe/Berlin"));
        assert_eq!(recipients[1].time_zone(), None);
        assert_eq!(watch.owner(), None);
        // The file is exactly the item the code makes, so it cannot drift from the code.
        let written = to_item(&watch, WATCHES.to_owned(), watch_sk(watch.id())).expect("An item");
        assert_eq!(written, item);
        for recipient in recipients {
            assert!(recipient.email().expose().ends_with("@example.com"));
        }
    }

    #[test]
    fn the_owned_watch_example_reads_as_an_owned_watch_and_is_what_the_store_writes() {
        let item = dynamodb_json_item(OWNED_WATCH_EXAMPLE);
        let watch = watch_from_item(item.clone()).expect("The example is a valid owned watch");
        assert!(watch.id().uuid_v4().is_some());
        assert!(watch.owner().is_some());
        assert!(matches!(watch.audience(), watch::Audience::Owner(_)));
        assert_eq!(watch.searches().len(), 1);
        assert!(!item.contains_key("recipients"));
        let written = to_item(&watch, WATCHES.to_owned(), watch_sk(watch.id())).expect("An item");
        assert_eq!(written, item);
    }

    #[test]
    fn a_watch_item_that_mixes_the_two_forms_is_unreadable_with_no_address() {
        let user_watch = dynamodb_json_item(OWNED_WATCH_EXAMPLE);
        let v06 = dynamodb_json_item(WATCH_EXAMPLE);
        let recipients = v06.get("recipients").cloned().expect("Recipients");
        let user = user_watch.get("owner").cloned().expect("An owner");
        let mut both = user_watch.clone();
        both.insert("recipients".to_owned(), recipients);
        let mut neither = user_watch.clone();
        neither.remove("owner");
        let mut slug_owner = v06.clone();
        slug_owner.insert("owner".to_owned(), user);
        slug_owner.remove("recipients");
        let mut old_owner = user_watch.clone();
        old_owner.insert(
            "owner".to_owned(),
            AttributeValue::S("not a uuid".to_owned()),
        );
        for item in [both, neither, slug_owner, old_owner] {
            let error = watch_from_item(item).expect_err("The mix is refused");
            assert!(matches!(error, StoreError::Unreadable { .. }), "{error}");
            assert!(!error.to_string().contains("example.com"), "{error}");
        }
    }

    #[test]
    fn a_watch_item_that_breaks_a_rule_or_its_keys_is_unreadable() {
        let good = dynamodb_json_item(WATCH_EXAMPLE);
        let set = |name: &str, attribute: AttributeValue| {
            let mut item = good.clone();
            item.insert(name.to_owned(), attribute);
            item
        };
        let text = |text: &str| AttributeValue::S(text.to_owned());
        for item in [
            // Its id disagrees with its sort key.
            set("id", text("another-watch")),
            // Its id breaks the rule.
            set("id", text("Bad Id")),
            set("sk", text("WATCH#Bad Id")),
            // It sits under another partition key.
            set("pk", text("WATCH#jan-2028-caribbean")),
            set("title", text("")),
            set("searches", AttributeValue::L(Vec::new())),
            set("recipients", AttributeValue::L(Vec::new())),
            set("surprise", text("a field the type does not have")),
        ] {
            let error = watch_from_item(item).expect_err("The item is refused");
            assert!(matches!(error, StoreError::Unreadable { .. }), "{error}");
        }
    }

    #[test]
    fn an_unreadable_items_error_never_holds_an_address() {
        let mut item = dynamodb_json_item(WATCH_EXAMPLE);
        // An address where a number is expected: serde's text would quote the value.
        item.insert(
            "title".to_owned(),
            AttributeValue::M(HashMap::from([(
                "note".to_owned(),
                AttributeValue::S("first.recipient@example.com".to_owned()),
            )])),
        );
        item.insert(
            "searches".to_owned(),
            AttributeValue::S("first.recipient@example.com".to_owned()),
        );
        let error = watch_from_item(item).expect_err("Refused");
        assert!(!error.to_string().contains("recipient@"), "{error}");
        assert!(!error.to_string().contains("example.com"), "{error}");

        // An address typed into a key is hidden too, in the text and in the `Debug`.
        let mut item = dynamodb_json_item(WATCH_EXAMPLE);
        item.insert(
            "sk".to_owned(),
            AttributeValue::S("WATCH#first.recipient@example.com".to_owned()),
        );
        let error = watch_from_item(item).expect_err("Refused");
        assert!(!error.to_string().contains("example.com"), "{error}");
        assert!(!format!("{error:?}").contains("example.com"), "{error:?}");
    }

    #[test]
    fn a_days_item_is_keyed_by_its_watch_and_day_and_reads_back() {
        let watch_id = watch::WatchId::new("jan-2028").expect("An id");
        let result = watch::DayResult::new(
            watch::Outcome::Sent,
            Some("Subject".to_owned()),
            vec![
                watch::SendResult::succeeded(1),
                watch::SendResult::failed(2, "Throttled"),
            ],
        )
        .expect("A result");
        for stored in [None, Some(result)] {
            let record = watch::DayRecord {
                watch: watch_id.clone(),
                day: date("2026-12-03"),
                claimed_at: UtcSeconds(1_796_300_000),
                result: stored.clone(),
            };
            let item = to_item(&record, day_pk(&watch_id), day_sk(record.day)).expect("An item");
            assert_eq!(text(item.get("pk")), "WATCH#jan-2028");
            assert_eq!(text(item.get("sk")), "DAY#2026-12-03");
            assert_eq!(text(item.get("watch")), "jan-2028");
            assert_eq!(text(item.get("day")), "2026-12-03");
            assert_eq!(
                item.get("claimedAt"),
                Some(&AttributeValue::N("1796300000".to_owned()))
            );
            match stored {
                None => assert_eq!(item.get("result"), Some(&AttributeValue::Null(true))),
                Some(_) => assert!(matches!(item.get("result"), Some(AttributeValue::M(_)))),
            }
            assert_eq!(
                day_from_item::<watch::DayRecord>(item).expect("It reads back"),
                record
            );
        }
        let record = watch::DayRecord {
            watch: watch_id.clone(),
            day: date("2026-12-03"),
            claimed_at: UtcSeconds(1),
            result: None,
        };
        let item = to_item(&record, day_pk(&watch_id), day_sk(date("2026-12-04"))).expect("Item");
        assert!(matches!(
            day_from_item::<watch::DayRecord>(item),
            Err(StoreError::Unreadable { .. })
        ));
    }

    #[test]
    fn the_owners_days_item_is_keyed_by_owner_and_its_day_and_holds_no_address() {
        let result = watch::DayResult::new(
            watch::Outcome::Sent,
            Some("Subject".to_owned()),
            vec![watch::SendResult::failed(
                1,
                "Address owner@example.com is not verified",
            )],
        )
        .expect("A result");
        let record = watch::OwnerDayRecord {
            day: date("2026-12-03"),
            claimed_at: UtcSeconds(1_796_300_000),
            result: Some(result),
        };
        let (pk, sk) = DayItem::keys(&record);
        assert_eq!((pk.as_str(), sk.as_str()), ("OWNER", "DAY#2026-12-03"));
        let item = to_item(&record, pk, sk).expect("An item");
        let mut names: Vec<&str> = item.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(names, ["claimedAt", "day", "pk", "result", "sk"]);
        assert!(!format!("{item:?}").contains("example.com"));
        assert_eq!(
            day_from_item::<watch::OwnerDayRecord>(item.clone()).expect("It reads back"),
            record
        );
        // The owner's day under a watch's key, or another day's, is refused.
        let mut moved = item.clone();
        moved.insert(
            "sk".to_owned(),
            AttributeValue::S("DAY#2026-12-04".to_owned()),
        );
        assert!(day_from_item::<watch::OwnerDayRecord>(moved).is_err());
        let mut moved = item;
        moved.insert("pk".to_owned(), AttributeValue::S("WATCH#x".to_owned()));
        assert!(day_from_item::<watch::OwnerDayRecord>(moved).is_err());
    }

    #[test]
    fn a_watch_items_stored_id_is_its_sort_keys() {
        let mut item = dynamodb_json_item(WATCH_EXAMPLE);
        assert_eq!(stored_watch_id(&item), "jan-2028-caribbean");
        item.insert("sk".to_owned(), AttributeValue::S("ODD".to_owned()));
        assert_eq!(stored_watch_id(&item), "ODD");
        item.remove("sk");
        assert_eq!(stored_watch_id(&item), "");
    }

    #[test]
    fn an_alert_states_item_is_the_contracts_fields_under_its_searchs_alert_key() {
        let state = watch::AlertState::failing(
            "other_market",
            date("2026-12-03"),
            date("2026-12-03"),
            date("2026-12-03"),
        )
        .expect("A state");
        let pk = search_pk(&history::SearchId::new("abc").expect("An id"));
        let item = to_item(&state, pk.clone(), ALERT.to_owned()).expect("An item");
        assert_eq!(text(item.get("pk")), "SEARCH#abc");
        assert_eq!(text(item.get("sk")), "ALERT");
        assert_eq!(item.get("failing"), Some(&AttributeValue::Bool(true)));
        assert_eq!(text(item.get("reason")), "other_market");
        assert_eq!(text(item.get("since")), "2026-12-03");
        assert_eq!(text(item.get("lastTold")), "2026-12-03");
        assert_eq!(text(item.get("lastDay")), "2026-12-03");
        assert_eq!(item.len(), 7);
        let read: watch::AlertState = from_item(item, |_: &watch::AlertState| {
            Ok((pk.clone(), ALERT.to_owned()))
        })
        .expect("It reads back");
        assert_eq!(read, state);

        let healthy = watch::AlertState::healthy(date("2026-12-04"));
        let item = to_item(&healthy, pk.clone(), ALERT.to_owned()).expect("An item");
        assert_eq!(item.get("reason"), Some(&AttributeValue::Null(true)));
        assert_eq!(item.get("since"), Some(&AttributeValue::Null(true)));
        assert_eq!(item.get("lastTold"), Some(&AttributeValue::Null(true)));
        // An item with its optional fields absent is a healthy state too.
        let mut item = item;
        item.remove("reason");
        item.remove("since");
        item.remove("lastTold");
        let read: watch::AlertState = from_item(item, |_: &watch::AlertState| {
            Ok((pk.clone(), ALERT.to_owned()))
        })
        .expect("It reads back");
        assert_eq!(read, healthy);
        // A failing flag with no reason is refused.
        let mut item = to_item(&healthy, pk.clone(), ALERT.to_owned()).expect("An item");
        item.insert("failing".to_owned(), AttributeValue::Bool(true));
        assert!(
            from_item(item, |_: &watch::AlertState| Ok((
                pk.clone(),
                ALERT.to_owned()
            )))
            .is_err()
        );
    }

    #[test]
    fn the_changes_since_range_holds_every_change_from_its_day_and_no_other_item() {
        let key = |ship: &str| SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: ship.to_owned(),
            departure: date("2028-01-10"),
        };
        let low = format!("{CHANGE}{}", date("2027-01-09"));
        // Every change from that day on is in the range, whatever its ship's name holds, and the
        // days before it are not.
        for ship in ["A", "~", "\u{10FFFF}", "A#B", "%", "Ship #1", "z"] {
            for day in ["2027-01-09", "2027-01-10", "2027-12-31", "9999-12-31"] {
                let sk = change_sk(date(day), &key(ship)).expect("A sort key");
                assert!(
                    low.as_str() <= sk.as_str() && sk.as_str() < CHANGE_END,
                    "{sk} is outside the range"
                );
            }
            let before = change_sk(date("2027-01-08"), &key(ship)).expect("A sort key");
            assert!(
                before.as_str() < low.as_str(),
                "{before} is inside the range"
            );
        }
        // No other item under a search is.
        for sk in [
            check_sk(date("2027-01-10")),
            listed_sk(&key("A")).expect("A sort key"),
            META.to_owned(),
            ALERT.to_owned(),
            "ATTEMPT#2027-01-10".to_owned(),
        ] {
            assert!(
                !(low.as_str() <= sk.as_str() && sk.as_str() <= CHANGE_END),
                "{sk} is inside the range"
            );
        }
    }

    #[test]
    fn the_versions_from_range_holds_every_version_from_its_number_and_no_other_item() {
        let high = version_sk(MAX_VERSION);
        for first in [1, 2, 9, 10, 99, 100, 123_456, MAX_VERSION] {
            let low = version_sk(first);
            // Every version from that number on is in the range, and the numbers before it are
            // not: six digits sort as their numbers do.
            for number in [first, first + 1, first * 10, MAX_VERSION] {
                if number > MAX_VERSION {
                    continue;
                }
                let sk = version_sk(number);
                assert!(
                    low <= sk && sk <= high,
                    "{sk} is outside the range from {first}"
                );
            }
            for number in [0, first - 1, first / 10] {
                if number >= first {
                    continue;
                }
                let sk = version_sk(number);
                assert!(sk < low, "{sk} is inside the range from {first}");
            }
            // No other item under a sailing's key is: its id item, `ID`.
            assert!(
                !(low.as_str() <= "ID" && "ID" <= high.as_str()),
                "The id item is inside the range from {first}"
            );
        }
        assert_eq!(version_sk(1), "V#000001");
        assert_eq!(high, "V#999999");
    }

    #[test]
    fn the_alert_key_is_picked_up_by_none_of_the_historys_prefix_queries() {
        for prefix in [CHECK, LISTED, CHANGE] {
            assert!(!ALERT.starts_with(prefix), "{ALERT} begins with {prefix}");
        }
        assert_ne!(ALERT, META);
    }

    /// The SDK's features chosen give what a test's client needs, and building it makes no
    /// request: it is not used.
    #[test]
    fn a_client_for_dynamodb_local_builds_with_the_features_chosen() {
        use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("A runtime");
        let config = aws_sdk_dynamodb::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-2"))
            .credentials_provider(Credentials::new(
                "dummy",
                "dummy",
                None,
                None,
                "dynamodb-local",
            ))
            .endpoint_url("http://localhost:8000")
            .build();
        let client = aws_sdk_dynamodb::Client::from_conf(config);
        let store = super::DynamoStore::new(client, "table", runtime.handle().clone());
        assert_eq!(store.table, "table");
    }

    /// A store whose client points at a local port that nothing listens on, with no retry: any
    /// call it made would fail as [`StoreError::Dynamo`], so a refusal of another kind, or
    /// `Ok(None)`, shows that no call was made.
    fn store_that_cannot_call() -> (super::DynamoStore, tokio::runtime::Runtime) {
        use aws_sdk_dynamodb::config::retry::RetryConfig;
        use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("A runtime");
        let config = aws_sdk_dynamodb::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-2"))
            .credentials_provider(Credentials::new(
                "dummy",
                "dummy",
                None,
                None,
                "no-endpoint",
            ))
            .endpoint_url("http://127.0.0.1:1")
            .retry_config(RetryConfig::disabled())
            .build();
        let client = aws_sdk_dynamodb::Client::from_conf(config);
        let store = super::DynamoStore::new(client, "table", runtime.handle().clone());
        (store, runtime)
    }

    #[test]
    fn a_call_that_cannot_reach_dynamodb_fails_as_dynamo() {
        use history::{SearchId, Store};

        let (store, _runtime) = store_that_cannot_call();
        let search = SearchId::new("abc").expect("A real id");
        let error = store
            .check(&search, date("2026-12-01"))
            .expect_err("Nothing listens on the port");
        assert!(matches!(error, StoreError::Dynamo(_)), "{error}");
    }

    /// A store whose client points at a local listener that takes the connection and never
    /// answers, bounded by the functions' own timeouts (15 s a call), with `deadline`.
    fn store_that_hangs(
        deadline: std::time::Instant,
    ) -> (
        super::DynamoStore,
        tokio::runtime::Runtime,
        std::net::TcpListener,
    ) {
        use aws_sdk_dynamodb::config::timeout::TimeoutConfig;
        use aws_sdk_dynamodb::config::{BehaviorVersion, Credentials, Region};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("A local port");
        let port = listener.local_addr().expect("Its address").port();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("A runtime");
        let config = aws_sdk_dynamodb::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-2"))
            .credentials_provider(Credentials::new("dummy", "dummy", None, None, "hangs"))
            .endpoint_url(format!("http://127.0.0.1:{port}"))
            .timeout_config(
                TimeoutConfig::builder()
                    .operation_timeout(std::time::Duration::from_secs(15))
                    .build(),
            )
            .build();
        let client = aws_sdk_dynamodb::Client::from_conf(config);
        let store = super::DynamoStore::new(client, "table", runtime.handle().clone())
            .with_deadline(deadline);
        (store, runtime, listener)
    }

    #[test]
    fn a_store_whose_deadline_passed_makes_no_call() {
        use history::{SearchId, Store};

        let (store, _runtime) = store_that_cannot_call();
        let store = store.with_deadline(std::time::Instant::now());
        let search = SearchId::new("abc").expect("A real id");
        let error = store
            .check(&search, date("2026-12-01"))
            .expect_err("The deadline has passed");
        assert!(
            matches!(&error, StoreError::Dynamo(text) if text.contains(super::DEADLINE_PASSED)),
            "{error}"
        );
    }

    #[test]
    fn a_call_still_running_at_the_deadline_is_cut_off_there() {
        use history::{SearchId, Store};

        let started = std::time::Instant::now();
        let deadline = started + std::time::Duration::from_millis(300);
        let (store, _runtime, _listener) = store_that_hangs(deadline);
        let search = SearchId::new("abc").expect("A real id");
        let error = store
            .check(&search, date("2026-12-01"))
            .expect_err("Nothing ever answers");
        assert!(
            matches!(&error, StoreError::Dynamo(text) if text.contains(super::DEADLINE_PASSED)),
            "{error}"
        );
        let took = started.elapsed();
        assert!(took >= std::time::Duration::from_millis(300), "{took:?}");
        assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    }

    #[test]
    fn a_version_past_999999_or_a_bad_key_is_refused_before_any_call() {
        use history::{SearchId, Store, Write};

        let (mut store, _runtime) = store_that_cannot_call();
        let eclipse = key(CruiseLine::Celebrity, "Celebrity Eclipse", "2028-01-17");
        assert!(matches!(store.version(&eclipse, 1_000_000), Ok(None)));
        assert!(matches!(store.version(&eclipse, u32::MAX), Ok(None)));

        let search = SearchId::new("abc").expect("A real id");
        let too_high = Version {
            number: 1_000_000,
            sailing: sailing("Celebrity Eclipse", "A"),
            first_read: UtcSeconds(1),
            last_read: UtcSeconds(2),
        };
        assert!(matches!(
            store.put(&search, &Write::Version(too_high)),
            Err(StoreError::VersionTooHigh { .. })
        ));

        let long = key(CruiseLine::Celebrity, &"x".repeat(900), "2028-01-17");
        let empty = key(CruiseLine::Celebrity, "", "2028-01-17");
        for (bad, empty_ship) in [(&long, false), (&empty, true)] {
            let refused = [
                store.version(bad, 1).map(drop),
                store.versions(bad).map(drop),
                store.latest_versions(std::slice::from_ref(bad)).map(drop),
                store.put(&search, &Write::RetractListing(bad.clone())),
                store.put(
                    &search,
                    &Write::RetractChange {
                        day: date("2026-12-01"),
                        key: bad.clone(),
                    },
                ),
            ];
            for outcome in refused {
                let error = outcome.expect_err("The key is refused");
                assert!(
                    matches!(
                        (&error, empty_ship),
                        (StoreError::KeyTooLong { .. }, false)
                            | (StoreError::EmptyShip { .. }, true)
                    ),
                    "{error}"
                );
            }
        }

        let check = CheckRecord {
            day: date("2026-12-01"),
            read_at: UtcSeconds(1),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 0 },
        };
        assert!(matches!(
            store.put(&search, &Write::Check(check)),
            Err(StoreError::CheckThroughPut)
        ));
    }

    #[test]
    fn an_account_id_in_an_error_is_hidden() {
        let text = "User: arn:aws:sts::123456789012:assumed-role/x is not authorized on \
                    arn:aws:dynamodb:us-east-2:123456789012:table/t (1234567890123, 12345)";
        assert_eq!(
            hide_account_ids(text),
            "User: arn:aws:sts::<account id>:assumed-role/x is not authorized on \
             arn:aws:dynamodb:us-east-2:<account id>:table/t (1234567890123, 12345)"
        );
        assert_eq!(hide_account_ids("123456789012"), "<account id>");
        assert_eq!(hide_account_ids(""), "");
    }

    #[test]
    fn every_error_reads_as_a_sentence() {
        let sailing_key = key(CruiseLine::Celebrity, "Celebrity Eclipse", "2028-01-17");
        for error in [
            StoreError::Dynamo("service error".to_owned()),
            StoreError::VersionTaken {
                key: sailing_key.clone(),
                number: 2,
            },
            StoreError::VersionTooHigh {
                key: sailing_key.clone(),
                number: 1_000_000,
            },
            StoreError::KeyTooLong {
                key: sailing_key.clone(),
            },
            StoreError::EmptyShip { key: sailing_key },
            StoreError::CheckThroughPut,
            StoreError::Unreadable {
                pk: "p".to_owned(),
                sk: "s".to_owned(),
                why: "It is broken".to_owned(),
            },
        ] {
            let text = error.to_string();
            assert!(text.starts_with(char::is_uppercase), "{text}");
        }
    }
}
