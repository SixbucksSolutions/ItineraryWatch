//! A store that refuses every write after a given number, as `history::MemoryStore::cut_off_after`
//! does, around any other store: so that a check can be cut off halfway over `DynamoDB` too, a
//! sailing's id's writes among them (E0.8-T06-S01).

use std::collections::BTreeMap;
use std::fmt;

use history::{
    Change, CheckRecord, Listing, SailingIdStore, SailingIds, SearchId, SearchState, Store,
    Version, Write,
};
use sailing::{Date, SailingKey};
use uuid::Uuid;

/// A store around `S` that can be cut off.
pub(crate) struct CutOff<S> {
    inner: S,
    allowed: Option<usize>,
    writes: usize,
}

/// Why a [`CutOff`] store failed.
#[derive(Debug)]
pub(crate) enum CutOffError<E> {
    /// The store was cut off, and stored nothing.
    CutOff,
    /// The store inside failed.
    Inner(E),
}

impl<E: fmt::Display> fmt::Display for CutOffError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CutOff => f.write_str("The store is cut off, and stored nothing"),
            Self::Inner(error) => write!(f, "The store inside failed: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for CutOffError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::CutOff => None,
            Self::Inner(error) => Some(error),
        }
    }
}

impl<S: Store> CutOff<S> {
    /// A store that lets every write through until it is cut off.
    pub(crate) const fn new(inner: S) -> Self {
        Self {
            inner,
            allowed: None,
            writes: 0,
        }
    }

    /// Lets `writes` more writes through, then refuses every write, storing nothing, until
    /// [`CutOff::reconnect`].
    pub(crate) const fn cut_off_after(&mut self, writes: usize) {
        self.allowed = Some(writes);
    }

    /// Lets every write through again.
    pub(crate) const fn reconnect(&mut self) {
        self.allowed = None;
    }

    /// How many writes the store has let through: each put that is not a check, each check that
    /// was stored, each put of a sailing's id item or lookup that was stored, and each delete of a
    /// lookup, as `history::MemoryStore` counts them.
    pub(crate) const fn writes(&self) -> usize {
        self.writes
    }

    /// Takes one write from the allowance, or refuses it when the store is cut off.
    fn admit(&mut self) -> Result<(), CutOffError<S::Error>> {
        match &mut self.allowed {
            Some(0) => Err(CutOffError::CutOff),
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

impl<S: Store> Store for CutOff<S>
where
    S::Error: 'static,
{
    type Error = CutOffError<S::Error>;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, Self::Error> {
        self.inner.search_state(search).map_err(CutOffError::Inner)
    }

    fn listing(&self, search: &SearchId, key: &SailingKey) -> Result<Option<Listing>, Self::Error> {
        self.inner.listing(search, key).map_err(CutOffError::Inner)
    }

    fn listings(&self, search: &SearchId) -> Result<BTreeMap<SailingKey, Listing>, Self::Error> {
        self.inner.listings(search).map_err(CutOffError::Inner)
    }

    fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, Self::Error> {
        self.inner.latest_check(search).map_err(CutOffError::Inner)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Self::Error> {
        self.inner.latest_versions(keys).map_err(CutOffError::Inner)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, Self::Error> {
        self.inner.version(key, number).map_err(CutOffError::Inner)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, Self::Error> {
        self.inner.check(search, day).map_err(CutOffError::Inner)
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), Self::Error> {
        if !matches!(write, Write::Check(_)) {
            self.admit()?;
        }
        self.inner.put(search, write).map_err(CutOffError::Inner)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, Self::Error> {
        if self
            .inner
            .check(search, check.day)
            .map_err(CutOffError::Inner)?
            .is_some()
        {
            return Ok(false);
        }
        self.admit()?;
        self.inner
            .put_check_if_absent(search, check)
            .map_err(CutOffError::Inner)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, Self::Error> {
        self.inner.checks(search).map_err(CutOffError::Inner)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, Self::Error> {
        self.inner.changes(search).map_err(CutOffError::Inner)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, Self::Error> {
        self.inner.versions(key).map_err(CutOffError::Inner)
    }
}

impl<S: SailingIds> SailingIds for CutOff<S>
where
    S::Error: 'static,
{
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, Self::Error> {
        self.inner.sailing_id(key).map_err(CutOffError::Inner)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, Self::Error> {
        self.inner.sailing_lookup(id).map_err(CutOffError::Inner)
    }
}

impl<S: SailingIdStore> SailingIdStore for CutOff<S>
where
    S::Error: 'static,
{
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, Self::Error> {
        if self.sailing_lookup(id)?.is_some() {
            return Ok(false);
        }
        self.admit()?;
        self.inner
            .put_sailing_lookup(id, key)
            .map_err(CutOffError::Inner)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, Self::Error> {
        if self.sailing_id(key)?.is_some() {
            return Ok(false);
        }
        self.admit()?;
        self.inner
            .put_sailing_id(key, id)
            .map_err(CutOffError::Inner)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), Self::Error> {
        self.admit()?;
        self.inner
            .delete_sailing_lookup(id)
            .map_err(CutOffError::Inner)
    }

    fn unsettled_sailing_id(key: &SailingKey) -> Self::Error {
        CutOffError::Inner(S::unsettled_sailing_id(key))
    }
}
