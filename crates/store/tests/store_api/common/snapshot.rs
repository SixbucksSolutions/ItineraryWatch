//! A snapshot of everything a store holds about some searches and sailings, read through every
//! read method of `history::Store`, so that two stores can be compared value for value.

use std::collections::BTreeMap;

use history::{Change, CheckRecord, SearchId, SearchState, Store, Version};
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
}

/// The snapshot of `store`: each read method, for `searches`, `keys` and `days`.
///
/// # Panics
///
/// When a read fails.
pub(crate) fn snapshot<S: Store>(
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
    }
}
