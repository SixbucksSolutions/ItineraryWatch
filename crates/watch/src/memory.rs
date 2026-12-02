//! An in-memory [`WatchStore`], for tests.

use std::collections::BTreeMap;
use std::fmt;

use history::{SearchId, UtcSeconds};
use sailing::Date;

use uuid::Uuid;

use crate::{
    AlertState, Claim, DayRecord, DayResult, OwnedWatch, OwnedWatchStore, Owner, OwnerClaim,
    OwnerDayRecord, ResultWrite, UnreadableWatch, Watch, WatchId, WatchStore, WatchWrite,
};

/// An in-memory store with the table's behaviour: a day is claimed once, a result is written once
/// on a claim, and a search with no alert state has none.
///
/// [`MemoryWatchStore::put_watch`] and [`MemoryWatchStore::set_owner`] stand in for Terry's own
/// `put-item`, and [`MemoryWatchStore::put_unreadable_watch`] for an item of his that is not a valid
/// watch. [`MemoryWatchStore::cut_off_after`] makes it refuse every [`WatchStore`] write
/// after a given number, as if the notifier stopped there; [`MemoryWatchStore::reconnect`] lets
/// writes through again.
#[derive(Clone, Debug, Default)]
pub struct MemoryWatchStore {
    /// Each watch's item by its id as stored: a watch, or an unreadable item.
    watches: BTreeMap<String, Result<Watch, UnreadableWatch>>,
    owner: Option<Owner>,
    days: BTreeMap<(WatchId, Date), DayRecord>,
    owner_days: BTreeMap<Date, OwnerDayRecord>,
    alerts: BTreeMap<SearchId, AlertState>,
    allowed: Option<usize>,
}

/// Why a [`MemoryWatchStore`] refused a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryWatchError {
    /// The store was cut off with [`MemoryWatchStore::cut_off_after`], and stored nothing.
    CutOff,
}

impl fmt::Display for MemoryWatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The store is cut off, and stored nothing")
    }
}

impl std::error::Error for MemoryWatchError {}

impl MemoryWatchStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a watch, replacing the item with its id.
    pub fn put_watch(&mut self, watch: Watch) {
        self.watches
            .insert(watch.id().as_str().to_owned(), Ok(watch));
    }

    /// Puts an item that is not a valid watch, as if Terry had typed one wrong, replacing the item
    /// with its id: [`WatchStore::watches`] gives it back as an [`UnreadableWatch`] in the place of
    /// its id among the good ones, `id` and `why` with their `@` words hidden.
    pub fn put_unreadable_watch(&mut self, id: impl Into<String>, why: impl Into<String>) {
        let id = id.into();
        let unreadable = UnreadableWatch::new(&id, &why.into());
        self.watches.insert(id, Err(unreadable));
    }

    /// Sets the owner.
    pub fn set_owner(&mut self, owner: Owner) {
        self.owner = Some(owner);
    }

    /// Lets `writes` more [`WatchStore`] writes through, then refuses every one with
    /// [`MemoryWatchError::CutOff`], storing nothing, until [`MemoryWatchStore::reconnect`].
    pub fn cut_off_after(&mut self, writes: usize) {
        self.allowed = Some(writes);
    }

    /// Lets every write through again.
    pub fn reconnect(&mut self) {
        self.allowed = None;
    }

    /// The watch's day as stored, for a test to look at.
    #[must_use]
    pub fn day_record(&self, watch: &WatchId, day: Date) -> Option<&DayRecord> {
        self.days.get(&(watch.clone(), day))
    }

    /// The owner's day as stored, for a test to look at.
    #[must_use]
    pub fn owner_day_record(&self, day: Date) -> Option<&OwnerDayRecord> {
        self.owner_days.get(&day)
    }

    /// Takes one write from the allowance, or refuses it when the store is cut off.
    fn admit(&mut self) -> Result<(), MemoryWatchError> {
        match &mut self.allowed {
            Some(0) => Err(MemoryWatchError::CutOff),
            Some(left) => {
                *left -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

impl WatchStore for MemoryWatchStore {
    type Error = MemoryWatchError;

    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, Self::Error> {
        Ok(self.watches.values().cloned().collect())
    }

    fn owner(&self) -> Result<Option<Owner>, Self::Error> {
        Ok(self.owner.clone())
    }

    fn claim_day(
        &mut self,
        watch: &WatchId,
        day: Date,
        claimed_at: UtcSeconds,
    ) -> Result<Claim, Self::Error> {
        let key = (watch.clone(), day);
        if let Some(stored) = self.days.get(&key) {
            return Ok(Claim::AlreadyClaimed(stored.clone()));
        }
        self.admit()?;
        self.days.insert(
            key,
            DayRecord {
                watch: watch.clone(),
                day,
                claimed_at,
                result: None,
            },
        );
        Ok(Claim::Claimed)
    }

    fn record_result(
        &mut self,
        watch: &WatchId,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, Self::Error> {
        let key = (watch.clone(), day);
        match self.days.get(&key) {
            None => return Ok(ResultWrite::NoClaim),
            Some(stored) if stored.result.is_some() => return Ok(ResultWrite::AlreadyRecorded),
            Some(_) => {}
        }
        self.admit()?;
        if let Some(stored) = self.days.get_mut(&key) {
            stored.result = Some(result.clone());
        }
        Ok(ResultWrite::Written)
    }

    fn claim_owner_day(
        &mut self,
        day: Date,
        claimed_at: UtcSeconds,
    ) -> Result<OwnerClaim, Self::Error> {
        if let Some(stored) = self.owner_days.get(&day) {
            return Ok(OwnerClaim::AlreadyClaimed(stored.clone()));
        }
        self.admit()?;
        self.owner_days.insert(
            day,
            OwnerDayRecord {
                day,
                claimed_at,
                result: None,
            },
        );
        Ok(OwnerClaim::Claimed)
    }

    fn record_owner_result(
        &mut self,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, Self::Error> {
        match self.owner_days.get(&day) {
            None => return Ok(ResultWrite::NoClaim),
            Some(stored) if stored.result.is_some() => return Ok(ResultWrite::AlreadyRecorded),
            Some(_) => {}
        }
        self.admit()?;
        if let Some(stored) = self.owner_days.get_mut(&day) {
            stored.result = Some(result.clone());
        }
        Ok(ResultWrite::Written)
    }

    fn alert_state(&self, search: &SearchId) -> Result<Option<AlertState>, Self::Error> {
        Ok(self.alerts.get(search).cloned())
    }

    fn put_alert_state(
        &mut self,
        search: &SearchId,
        state: &AlertState,
    ) -> Result<(), Self::Error> {
        self.admit()?;
        self.alerts.insert(search.clone(), state.clone());
        Ok(())
    }
}

impl MemoryWatchStore {
    /// Whether the item stored under `id` is a readable watch owned by `owner`.
    fn is_owned_by(&self, id: &str, owner: Uuid) -> bool {
        matches!(self.watches.get(id), Some(Ok(watch)) if watch.owner() == Some(owner))
    }
}

impl OwnedWatchStore for MemoryWatchStore {
    fn owned_watch(&self, owner: Uuid, id: &WatchId) -> Result<Option<OwnedWatch>, Self::Error> {
        Ok(match self.watches.get(id.as_str()) {
            Some(Ok(watch)) if watch.owner() == Some(owner) => {
                OwnedWatch::try_from(watch.clone()).ok()
            }
            _ => None,
        })
    }

    fn put_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, Self::Error> {
        let id = watch.id().as_str();
        // The table's condition: nothing under the key.
        if self.watches.contains_key(id) {
            return Ok(WatchWrite::NotTheCallers);
        }
        self.admit()?;
        self.watches
            .insert(id.to_owned(), Ok(watch.watch().clone()));
        Ok(WatchWrite::Done)
    }

    fn replace_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, Self::Error> {
        let id = watch.id().as_str();
        // The table's condition: the stored item exists and has the same owner.
        if !self.is_owned_by(id, watch.owner()) {
            return Ok(WatchWrite::NotTheCallers);
        }
        self.admit()?;
        self.watches
            .insert(id.to_owned(), Ok(watch.watch().clone()));
        Ok(WatchWrite::Done)
    }

    fn delete_owned_watch(&mut self, owner: Uuid, id: &WatchId) -> Result<WatchWrite, Self::Error> {
        if !self.is_owned_by(id.as_str(), owner) {
            return Ok(WatchWrite::NotTheCallers);
        }
        self.admit()?;
        self.watches.remove(id.as_str());
        Ok(WatchWrite::Done)
    }
}
