//! A snapshot of everything a store holds about some searches and sailings, read through every
//! read method of `history::Store`, so that two stores can be compared value for value, and
//! whether each sailing has an id its lookup gives back (`history::SailingIds`), since two stores'
//! random ids can only be compared so.

use std::collections::BTreeMap;

use history::{Change, CheckRecord, SailingIds, SearchId, SearchState, Version, sailing_by_id};
use sailing::{Date, SailingKey};

/// What a store returns for each of its read methods.
#[derive(Debug, PartialEq)]
pub(crate) struct Snapshot {
    /// For each search: its checks, its changes and its state.
    searches: Vec<(Vec<CheckRecord>, Vec<Change>, SearchState)>,
    /// For each search and each day asked about: the check, if stored.
    checks_by_day: Vec<Vec<Option<CheckRecord>>>,
    /// For each sailing: every version, oldest first.
    versions: Vec<Vec<Version>>,
    /// The latest version of each sailing that has one, asked for all at once.
    latest: BTreeMap<SailingKey, Version>,
    /// For each sailing and each number from 1 to 5: the version, if stored.
    versions_by_number: Vec<Vec<Option<Version>>>,
    /// For each sailing: whether it has an id, which its lookup gives back.
    ids: Vec<bool>,
}

impl Snapshot {
    /// Whether any search's checks hold one for `day`.
    pub(crate) fn has_check(&self, day: Date) -> bool {
        self.searches
            .iter()
            .any(|(checks, _, _)| checks.iter().any(|check| check.day == day))
    }
}

/// The snapshot of `store`: each read method, for `searches`, `keys` and `days`.
///
/// # Panics
///
/// When a read fails.
pub(crate) fn snapshot<S: SailingIds>(
    store: &S,
    searches: &[SearchId],
    keys: &[SailingKey],
    days: &[Date],
) -> Snapshot {
    Snapshot {
        searches: searches
            .iter()
            .map(|search| {
                (
                    store.checks(search).expect("The checks read"),
                    store.changes(search).expect("The changes read"),
                    store.search_state(search).expect("The state reads"),
                )
            })
            .collect(),
        checks_by_day: searches
            .iter()
            .map(|search| {
                days.iter()
                    .map(|day| store.check(search, *day).expect("The check reads"))
                    .collect()
            })
            .collect(),
        versions: keys
            .iter()
            .map(|key| store.versions(key).expect("The versions read"))
            .collect(),
        latest: store
            .latest_versions(keys)
            .expect("The latest versions read"),
        versions_by_number: keys
            .iter()
            .map(|key| {
                (1..=5)
                    .map(|number| store.version(key, number).expect("The version reads"))
                    .collect()
            })
            .collect(),
        ids: keys
            .iter()
            .map(|key| {
                store
                    .sailing_id(key)
                    .expect("The id reads")
                    .is_some_and(|id| {
                        sailing_by_id(store, id).expect("The lookup reads").as_ref() == Some(key)
                    })
            })
            .collect(),
    }
}
