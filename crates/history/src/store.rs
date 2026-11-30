//! The store the history is kept in, and [`record_check`], which compares a check and writes it.

use std::collections::BTreeMap;
use std::fmt;

use sailing::{Date, Sailing, SailingKey};

use crate::{Change, Check, CheckRecord, Outcome, SearchId, SearchState, Version, Write, compare};

/// Where the history is kept: the in-memory [`MemoryStore`](crate::MemoryStore) here, and T02's
/// `DynamoDB` table.
pub trait Store {
    /// Why a read or a write failed.
    type Error: std::error::Error;

    /// The search's state: the day of its last successful check, and every listing it has.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn search_state(&self, search: &SearchId) -> Result<SearchState, Self::Error>;

    /// The latest stored version of each of `keys` that has one.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Self::Error>;

    /// The search's check for `day`, if one is stored.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, Self::Error>;

    /// Applies one write that is not a [`Write::Check`]. Each MUST be safe to repeat: a put
    /// replaces the item whole, and a retraction of an item that is not there does nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written, or when `write` is a [`Write::Check`].
    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), Self::Error>;

    /// Writes the check only if none exists for its day: `Ok(false)`, writing nothing, if one did.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, Self::Error>;

    /// Every check of the search, oldest day first.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, Self::Error>;

    /// Every change of the search, by day and then by sailing.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, Self::Error>;

    /// Every version of the sailing, oldest first.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, Self::Error>;
}

/// Why [`record_check`] stored nothing, or did not finish.
#[derive(Debug)]
pub enum RecordError<E> {
    /// The search already has a check for the day. Nothing was written.
    AlreadyChecked {
        /// The day.
        day: Date,
    },
    /// The day is not later than the search's last successful check. Nothing was written.
    NotAfterLastSuccess {
        /// The check's day.
        day: Date,
        /// The day of the search's last successful check.
        last_success: Date,
    },
    /// The store failed. Writes before the failure MAY be stored; the next check finishes them.
    Store(E),
}

impl<E: fmt::Display> fmt::Display for RecordError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyChecked { day } => write!(f, "The search was already checked on {day}"),
            Self::NotAfterLastSuccess { day, last_success } => write!(
                f,
                "The check's day, {day}, is not after the last successful check's, {last_success}"
            ),
            Self::Store(error) => write!(f, "The store failed: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for RecordError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::AlreadyChecked { .. } | Self::NotAfterLastSuccess { .. } => None,
        }
    }
}

/// Records one check of a search: reads its state, compares, and writes in order, the check last
/// and only if none exists for its day. Returns the changes it reported, which are none for a
/// baseline or a failed check.
///
/// # Errors
///
/// [`RecordError::AlreadyChecked`] when the search has a check for the day, and
/// [`RecordError::NotAfterLastSuccess`] when the day is not after its last successful check, each
/// before anything is written; [`RecordError::Store`] when a read or a write fails.
pub fn record_check<S: Store>(
    store: &mut S,
    search: &SearchId,
    check: &Check,
) -> Result<Vec<Change>, RecordError<S::Error>> {
    if store
        .check(search, check.day)
        .map_err(RecordError::Store)?
        .is_some()
    {
        return Err(RecordError::AlreadyChecked { day: check.day });
    }
    let state = store.search_state(search).map_err(RecordError::Store)?;
    if let Some(last_success) = state.last_success
        && check.day <= last_success
    {
        return Err(RecordError::NotAfterLastSuccess {
            day: check.day,
            last_success,
        });
    }
    let keys: Vec<SailingKey> = match &check.outcome {
        Outcome::Read(sailings) => sailings.iter().map(Sailing::key).collect(),
        Outcome::Failed(_) => Vec::new(),
    };
    let latest = if keys.is_empty() {
        BTreeMap::new()
    } else {
        store.latest_versions(&keys).map_err(RecordError::Store)?
    };
    let mut changes = Vec::new();
    for write in compare(search, &state, &latest, check) {
        match &write {
            Write::Check(record) => {
                if !store
                    .put_check_if_absent(search, record)
                    .map_err(RecordError::Store)?
                {
                    return Err(RecordError::AlreadyChecked { day: record.day });
                }
            }
            other => {
                store.put(search, other).map_err(RecordError::Store)?;
                if let Write::Change(change) = other {
                    changes.push(change.clone());
                }
            }
        }
    }
    Ok(changes)
}
