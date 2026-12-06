//! An in-memory [`Store`], for tests and the rehearsal's logic, which a test can cut off after a
//! given number of writes.

use std::collections::BTreeMap;
use std::fmt;

use sailing::{Date, SailingKey};

use crate::{
    Attempt, AttemptClaim, AttemptStore, Change, CheckRecord, CheckResult, Listing, SearchId,
    SearchState, Store, Version, Write,
};

/// An in-memory store, laid out as the table is: a search's checks, listings, changes and attempts,
/// and each sailing's versions.
///
/// [`MemoryStore::cut_off_after`] makes it refuse every write after the given number, as if the
/// check's process stopped there, so that a test can cut a check off halfway;
/// [`MemoryStore::reconnect`] lets writes through again.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    checks: BTreeMap<(SearchId, Date), CheckRecord>,
    listings: BTreeMap<(SearchId, SailingKey), Listing>,
    changes: BTreeMap<(SearchId, Date, SailingKey), Change>,
    versions: BTreeMap<(SailingKey, u32), Version>,
    attempts: BTreeMap<(SearchId, Date), Attempt>,
    writes: usize,
    allowed: Option<usize>,
}

impl MemoryStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets `writes` more writes through, then refuses every write with [`MemoryError::CutOff`],
    /// storing nothing, until [`MemoryStore::reconnect`].
    pub fn cut_off_after(&mut self, writes: usize) {
        self.allowed = Some(writes);
    }

    /// Lets every write through again.
    pub fn reconnect(&mut self) {
        self.allowed = None;
    }

    /// How many writes the store has applied since it was made: each [`Store::put`] and each
    /// [`Store::put_check_if_absent`] that stored its check, and each
    /// [`AttemptStore::claim_attempt`] that claimed its attempt.
    #[must_use]
    pub const fn writes(&self) -> usize {
        self.writes
    }

    /// Takes one write from the allowance, or refuses it when the store is cut off.
    fn admit(&mut self) -> Result<(), MemoryError> {
        match &mut self.allowed {
            Some(0) => Err(MemoryError::CutOff),
            Some(left) => {
                *left -= 1;
                self.writes += 1;
                Ok(())
            }
            None => {
                self.writes += 1;
                Ok(())
            }
        }
    }
}

/// Why a [`MemoryStore`] refused a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryError {
    /// The store was cut off with [`MemoryStore::cut_off_after`], and stored nothing.
    CutOff,
    /// [`Store::put`] was given a [`Write::Check`], which goes through
    /// [`Store::put_check_if_absent`] only.
    CheckThroughPut,
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CutOff => "The store is cut off, and stored nothing",
            Self::CheckThroughPut => "A check is written only if absent, never through put",
        })
    }
}

impl std::error::Error for MemoryError {}

impl Store for MemoryStore {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, Self::Error> {
        let last_success = self
            .checks
            .iter()
            .filter(|((id, _), check)| {
                id == search && matches!(check.result, CheckResult::Read { .. })
            })
            .map(|((_, day), _)| *day)
            .max();
        Ok(SearchState {
            last_success,
            listings: self.listings(search)?,
        })
    }

    fn listing(&self, search: &SearchId, key: &SailingKey) -> Result<Option<Listing>, Self::Error> {
        Ok(self.listings.get(&(search.clone(), key.clone())).cloned())
    }

    fn listings(&self, search: &SearchId) -> Result<BTreeMap<SailingKey, Listing>, Self::Error> {
        Ok(self
            .listings
            .iter()
            .filter(|((id, _), _)| id == search)
            .map(|((_, key), listing)| (key.clone(), listing.clone()))
            .collect())
    }

    fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, Self::Error> {
        Ok(self
            .checks
            .iter()
            .rev()
            .find(|((id, _), _)| id == search)
            .map(|(_, check)| check.clone()))
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Self::Error> {
        Ok(keys
            .iter()
            .filter_map(|key| {
                self.versions
                    .range((key.clone(), 0)..=(key.clone(), u32::MAX))
                    .next_back()
                    .map(|(_, version)| (key.clone(), version.clone()))
            })
            .collect())
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, Self::Error> {
        Ok(self.versions.get(&(key.clone(), number)).cloned())
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, Self::Error> {
        Ok(self.checks.get(&(search.clone(), day)).cloned())
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), Self::Error> {
        if matches!(write, Write::Check(_)) {
            return Err(MemoryError::CheckThroughPut);
        }
        self.admit()?;
        match write {
            Write::Version(version) => {
                self.versions
                    .insert((version.sailing.key(), version.number), version.clone());
            }
            Write::RetractChange { day, key } => {
                self.changes.remove(&(search.clone(), *day, key.clone()));
            }
            Write::Listing(listing) => {
                self.listings
                    .insert((search.clone(), listing.key.clone()), listing.clone());
            }
            Write::RetractListing(key) => {
                self.listings.remove(&(search.clone(), key.clone()));
            }
            Write::Change(change) => {
                self.changes.insert(
                    (search.clone(), change.day, change.key.clone()),
                    change.clone(),
                );
            }
            Write::Check(_) => unreachable!("A check is refused above"),
        }
        Ok(())
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, Self::Error> {
        let key = (search.clone(), check.day);
        if self.checks.contains_key(&key) {
            return Ok(false);
        }
        self.admit()?;
        self.checks.insert(key, check.clone());
        Ok(true)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, Self::Error> {
        Ok(self
            .checks
            .iter()
            .filter(|((id, _), _)| id == search)
            .map(|(_, check)| check.clone())
            .collect())
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, Self::Error> {
        Ok(self
            .changes
            .iter()
            .filter(|((id, _, _), _)| id == search)
            .map(|(_, change)| change.clone())
            .collect())
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, Self::Error> {
        Ok(self
            .versions
            .range((key.clone(), 0)..=(key.clone(), u32::MAX))
            .map(|(_, version)| version.clone())
            .collect())
    }
}

impl AttemptStore for MemoryStore {
    fn claim_attempt(&mut self, attempt: &Attempt) -> Result<AttemptClaim, Self::Error> {
        let key = (attempt.search.clone(), attempt.day);
        if let Some(stored) = self.attempts.get(&key) {
            return Ok(AttemptClaim::AlreadyAttempted(stored.clone()));
        }
        self.admit()?;
        self.attempts.insert(key, attempt.clone());
        Ok(AttemptClaim::Claimed)
    }

    fn attempt(&self, search: &SearchId, day: Date) -> Result<Option<Attempt>, Self::Error> {
        Ok(self.attempts.get(&(search.clone(), day)).cloned())
    }
}
