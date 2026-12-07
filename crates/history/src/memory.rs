//! An in-memory [`Store`], for tests and the rehearsal's logic, which a test can cut off after a
//! given number of writes.

use std::collections::BTreeMap;
use std::fmt;

use sailing::{Date, SailingKey};
use uuid::Uuid;

use crate::{
    Attempt, AttemptClaim, AttemptStore, Change, CheckRecord, CheckResult, Listing, SailingIdStore,
    SailingIds, SearchId, SearchState, Store, Version, Write, ensure_sailing_id,
};

/// An in-memory store, laid out as the table is: a search's checks, listings, changes and attempts,
/// each sailing's versions, and each sailing's id and its lookup (E0.8-T06-S01).
///
/// [`MemoryStore::cut_off_after`] makes it refuse every write after the given number, as if the
/// check's process stopped there, so that a test can cut a check off halfway;
/// [`MemoryStore::reconnect`] lets writes through again. [`MemoryStore::race_next_sailing_id`]
/// makes the next put of a sailing's id item meet another writer, so that a test can interleave
/// two first writers of one sailing.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    checks: BTreeMap<(SearchId, Date), CheckRecord>,
    listings: BTreeMap<(SearchId, SailingKey), Listing>,
    changes: BTreeMap<(SearchId, Date, SailingKey), Change>,
    versions: BTreeMap<(SailingKey, u32), Version>,
    attempts: BTreeMap<(SearchId, Date), Attempt>,
    sailing_ids: BTreeMap<SailingKey, Uuid>,
    sailing_lookups: BTreeMap<Uuid, SailingKey>,
    race: Option<IdRace>,
    writes: usize,
    allowed: Option<usize>,
}

/// What the next put of a sailing's id item meets ([`MemoryStore::race_next_sailing_id`]), for the
/// tests of [`ensure_sailing_id`](crate::ensure_sailing_id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdRace {
    /// Another first writer of the same sailing runs `ensure_sailing_id` whole just before the
    /// put, and wins: its lookup and its id item are stored first.
    Rival,
    /// The put lands and is reported refused, as when the SDK sends again a put that landed.
    Echo,
    /// The put is refused, and no id item is stored when it is read again, as when one is deleted
    /// by hand between the two.
    Vanish,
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

    /// Makes the next [`SailingIdStore::put_sailing_id`] meet `race`, once.
    pub fn race_next_sailing_id(&mut self, race: IdRace) {
        self.race = Some(race);
    }

    /// Every sailing's lookup, by id, the leftovers of writers that lost or were cut off included.
    #[must_use]
    pub fn sailing_lookups(&self) -> BTreeMap<Uuid, SailingKey> {
        self.sailing_lookups.clone()
    }

    /// Every sailing with a first version, in key order: what `store::DynamoStore`'s
    /// `sailing_keys` Scan finds in the data table, for the backfill (D143, 4).
    #[must_use]
    pub fn sailing_keys(&self) -> Vec<SailingKey> {
        self.versions
            .keys()
            .filter(|(_, number)| *number == 1)
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// How many writes the store has applied since it was made: each [`Store::put`] and each
    /// [`Store::put_check_if_absent`] that stored its check, each
    /// [`AttemptStore::claim_attempt`] that claimed its attempt, and each put of a sailing's id
    /// item or lookup that stored it and each delete of a lookup.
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
    /// A sailing's id could not be settled ([`SailingIdStore::unsettled_sailing_id`]).
    SailingIdUnsettled,
}

impl fmt::Display for MemoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CutOff => "The store is cut off, and stored nothing",
            Self::CheckThroughPut => "A check is written only if absent, never through put",
            Self::SailingIdUnsettled => {
                "A sailing's id could not be settled, and nothing more was \
                                         written"
            }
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

impl SailingIds for MemoryStore {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, Self::Error> {
        Ok(self.sailing_ids.get(key).copied())
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, Self::Error> {
        Ok(self.sailing_lookups.get(&id).cloned())
    }
}

impl SailingIdStore for MemoryStore {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, Self::Error> {
        if self.sailing_lookups.contains_key(&id) {
            return Ok(false);
        }
        self.admit()?;
        self.sailing_lookups.insert(id, key.clone());
        Ok(true)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, Self::Error> {
        match self.race.take() {
            Some(IdRace::Rival) => {
                ensure_sailing_id(self, key)?;
            }
            Some(IdRace::Echo) => {
                self.admit()?;
                self.sailing_ids.insert(key.clone(), id);
                return Ok(false);
            }
            Some(IdRace::Vanish) => return Ok(false),
            None => {}
        }
        if self.sailing_ids.contains_key(key) {
            return Ok(false);
        }
        self.admit()?;
        self.sailing_ids.insert(key.clone(), id);
        Ok(true)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), Self::Error> {
        self.admit()?;
        self.sailing_lookups.remove(&id);
        Ok(())
    }

    fn unsettled_sailing_id(_key: &SailingKey) -> Self::Error {
        MemoryError::SailingIdUnsettled
    }
}
