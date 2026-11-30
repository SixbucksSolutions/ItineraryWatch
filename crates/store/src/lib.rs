//! The history's store over one `DynamoDB` table (E0.4-T02-S01; D37, D66, D75), in
//! docs/history-table.md's layout.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Skeleton: the bodies follow.

use std::collections::BTreeMap;
use std::fmt;

use history::{Change, CheckRecord, SearchId, SearchState, Version, Write};
use sailing::{CruiseLine, Date, SailingKey};

/// The history's [`history::Store`] over one `DynamoDB` table in docs/history-table.md's layout.
pub struct DynamoStore {
    client: aws_sdk_dynamodb::Client,
    table: String,
    runtime: tokio::runtime::Handle,
}

impl DynamoStore {
    /// The store over `table`, through `client`.
    ///
    /// `runtime` runs the SDK's futures: each method calls `runtime.block_on`, so a method MUST be
    /// called from a thread outside the runtime's async context, such as `spawn_blocking`'s or a
    /// test's own thread.
    #[must_use]
    pub fn new(
        client: aws_sdk_dynamodb::Client,
        table: impl Into<String>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            client,
            table: table.into(),
            runtime,
        }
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
        let _ = (&self.client, &self.table, &self.runtime);
        let _ = (search, cruise_line, search_url);
        unimplemented!()
    }

    /// The search's `META` item, read consistently, if stored: its cruise line and search URL.
    ///
    /// # Errors
    ///
    /// When `DynamoDB` fails, or the item cannot be read.
    pub fn search(&self, search: &SearchId) -> Result<Option<(CruiseLine, String)>, StoreError> {
        let _ = search;
        unimplemented!()
    }
}

impl history::Store for DynamoStore {
    type Error = StoreError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, StoreError> {
        let _ = search;
        unimplemented!()
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, StoreError> {
        let _ = keys;
        unimplemented!()
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, StoreError> {
        let _ = (key, number);
        unimplemented!()
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, StoreError> {
        let _ = (search, day);
        unimplemented!()
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), StoreError> {
        let _ = (search, write);
        unimplemented!()
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, StoreError> {
        let _ = (search, check);
        unimplemented!()
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, StoreError> {
        let _ = search;
        unimplemented!()
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, StoreError> {
        let _ = search;
        unimplemented!()
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, StoreError> {
        let _ = key;
        unimplemented!()
    }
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
    /// `put` was given a [`Write::Check`], which goes through `put_check_if_absent` only.
    CheckThroughPut,
    /// A stored item that cannot be read back as its type.
    Unreadable {
        /// The item's partition key.
        pk: String,
        /// The item's sort key.
        sk: String,
        /// Why it cannot be read.
        why: String,
    },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let _ = f;
        unimplemented!()
    }
}

impl std::error::Error for StoreError {}

/// The sailing key's text in a table key (docs/history-table.md, D75): `<line>|<ship>|<date>`,
/// with `%`, `#` and `|` percent-encoded in the ship, in one pass.
#[must_use]
pub fn encode_sailing_key(key: &SailingKey) -> String {
    let _ = key;
    unimplemented!()
}

/// The reverse of [`encode_sailing_key`], in one pass.
///
/// # Errors
///
/// A [`SailingKeyError`] when `text` is not a sailing key.
pub fn decode_sailing_key(text: &str) -> Result<SailingKey, SailingKeyError> {
    let _ = text;
    unimplemented!()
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
