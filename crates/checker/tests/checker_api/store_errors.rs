//! What the store's failures make of a check: a store that cannot be read refuses it before any
//! request, a store cut off halfway is [`CheckError::Store`] and the same day finishes it, and
//! [`history::record_check`]'s other errors reach the caller as theirs.

use std::collections::BTreeMap;

use checker::CheckError;
use history::{
    Change, CheckRecord, MemoryError, MemoryStore, SailingIdStore, SailingIds, SearchId,
    SearchState, Store, Uuid, Version, Write,
};
use sailing::{Date, SailingKey};

use crate::common::{FakeFetch, Rehearsal, TERRY, check_ok, day, digest, id_of, rehearsal_keys};

const STEP_1: &str = "rehearsal/step-1-baseline.json";
const STEP_2: &str = "rehearsal/step-2-changed-added-removed.json";

/// A [`MemoryStore`] that misbehaves in one chosen way.
struct Faulty {
    /// The store every call goes to, unless the fault says otherwise.
    inner: MemoryStore,
    /// What goes wrong.
    fault: Fault,
}

/// How a [`Faulty`] store misbehaves.
#[derive(Clone, Copy)]
enum Fault {
    /// Every read of the search's check or state fails.
    UnreadableSearch,
    /// [`Store::check`] finds no check, as a check that raced another would, so only the
    /// conditional write of the check finds the one stored.
    HidesChecks,
    /// Each sailing's latest version is numbered one past the one stored, and no version is
    /// found by its number, so the version a listing names is neither the latest nor stored.
    LosesVersions,
}

impl Store for Faulty {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, Self::Error> {
        match self.fault {
            Fault::UnreadableSearch => Err(MemoryError::CutOff),
            Fault::HidesChecks | Fault::LosesVersions => self.inner.search_state(search),
        }
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Self::Error> {
        match self.fault {
            Fault::LosesVersions => Ok(self
                .inner
                .latest_versions(keys)?
                .into_iter()
                .map(|(key, version)| {
                    let number = version.number + 1;
                    (key, Version { number, ..version })
                })
                .collect()),
            Fault::UnreadableSearch | Fault::HidesChecks => self.inner.latest_versions(keys),
        }
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, Self::Error> {
        match self.fault {
            Fault::LosesVersions => Ok(None),
            Fault::UnreadableSearch | Fault::HidesChecks => self.inner.version(key, number),
        }
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, Self::Error> {
        match self.fault {
            Fault::UnreadableSearch => Err(MemoryError::CutOff),
            Fault::HidesChecks => Ok(None),
            Fault::LosesVersions => self.inner.check(search, day),
        }
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), Self::Error> {
        self.inner.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, Self::Error> {
        self.inner.put_check_if_absent(search, check)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, Self::Error> {
        self.inner.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, Self::Error> {
        self.inner.changes(search)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, Self::Error> {
        self.inner.versions(key)
    }
}

impl SailingIds for Faulty {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, MemoryError> {
        self.inner.sailing_id(key)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, MemoryError> {
        self.inner.sailing_lookup(id)
    }
}

impl SailingIdStore for Faulty {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, MemoryError> {
        self.inner.put_sailing_lookup(id, key)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, MemoryError> {
        self.inner.put_sailing_id(key, id)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), MemoryError> {
        self.inner.delete_sailing_lookup(id)
    }

    fn unsettled_sailing_id(key: &SailingKey) -> MemoryError {
        MemoryStore::unsettled_sailing_id(key)
    }
}

/// One check of Terry's search on the UTC day `of_month` of December 2026, into a faulty store.
fn check_faulty(
    store: &mut Faulty,
    fetch: &FakeFetch,
    of_month: u8,
) -> Result<checker::Checked, CheckError<MemoryError>> {
    let clock = move || crate::common::ten_am(of_month);
    checker::check_search(
        store,
        &celebrity::CelebrityAdapter,
        TERRY,
        fetch,
        day(of_month),
        &clock,
    )
}

#[test]
fn a_store_that_cannot_be_read_fails_the_check_before_any_request() {
    let mut store = Faulty {
        inner: MemoryStore::new(),
        fault: Fault::UnreadableSearch,
    };
    let fetch = FakeFetch::never();

    let result = check_faulty(&mut store, &fetch, 1);

    assert!(
        matches!(result, Err(CheckError::Store(MemoryError::CutOff))),
        "{result:?}"
    );
    assert_eq!(fetch.calls(), 0, "No request was made");
    assert_eq!(store.inner.writes(), 0, "Nothing was stored");
}

#[test]
fn a_store_cut_off_halfway_is_a_store_error_and_the_same_day_finishes_the_check() {
    let (mut rehearsal, _) = Rehearsal::through(1);
    rehearsal.store.cut_off_after(1);
    let fetch = FakeFetch::serving_fixture(STEP_2);

    let result = crate::common::check(&mut rehearsal.store, TERRY, &fetch, 2);

    assert!(
        matches!(result, Err(CheckError::Store(MemoryError::CutOff))),
        "{result:?}"
    );
    assert_eq!(fetch.calls(), 1, "The read was made");
    assert!(
        rehearsal.checks().iter().all(|check| check.day == day(1)),
        "The day's check was not stored, so the day is not checked"
    );

    rehearsal.store.reconnect();
    let again = check_ok(
        &mut rehearsal.store,
        TERRY,
        &FakeFetch::serving_fixture(STEP_2),
        2,
    );

    let (uninterrupted, steps) = Rehearsal::through(2);
    assert_eq!(again.record, steps[1].record);
    let finished = rehearsal.digest();
    let expected = uninterrupted.digest();
    assert_eq!(finished.checks, expected.checks);
    assert_eq!(finished.changes, expected.changes);
    assert_eq!(finished.state, expected.state);
    assert_eq!(finished.versions, expected.versions);
}

#[test]
fn a_check_the_conditional_write_finds_is_already_checked_after_its_read() {
    let mut inner = MemoryStore::new();
    check_ok(
        &mut inner,
        TERRY,
        &FakeFetch::failing("Connection reset"),
        1,
    );
    let mut store = Faulty {
        inner,
        fault: Fault::HidesChecks,
    };
    let fetch = FakeFetch::serving_fixture(STEP_1);

    let result = check_faulty(&mut store, &fetch, 1);

    assert!(
        matches!(&result, Err(CheckError::AlreadyChecked { day: checked }) if *checked == day(1)),
        "{result:?}"
    );
    assert_eq!(
        fetch.calls(),
        1,
        "Only the conditional write found the check"
    );
    let checks = store.inner.checks(&id_of(TERRY)).expect("The checks read");
    assert_eq!(checks.len(), 1);
    assert!(
        checks[0].result.failure_reason().is_some(),
        "The day's first check is kept"
    );
}

#[test]
fn a_store_missing_a_version_a_listing_names_is_inconsistent_and_nothing_is_written() {
    let mut inner = MemoryStore::new();
    check_ok(&mut inner, TERRY, &FakeFetch::serving_fixture(STEP_1), 1);
    let id = id_of(TERRY);
    let before = digest(&inner, &id, &rehearsal_keys());
    let mut store = Faulty {
        inner,
        fault: Fault::LosesVersions,
    };

    let result = check_faulty(&mut store, &FakeFetch::serving_fixture(STEP_2), 2);

    assert!(
        matches!(result, Err(CheckError::Inconsistent(_))),
        "{result:?}"
    );
    assert_eq!(digest(&store.inner, &id, &rehearsal_keys()), before);
}
