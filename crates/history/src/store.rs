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

#[cfg(test)]
mod tests {
    use sailing::{
        CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
    };

    use super::{RecordError, Store, record_check};
    use crate::{
        Change, ChangeKind, Check, CheckRecord, MemoryError, MemoryStore, Outcome, SearchId,
        SearchState, UtcSeconds, Version,
    };

    fn sailing(departure: u8, port: &str) -> Sailing {
        let departure = Date::new(2028, 1, departure).expect("A real date");
        Sailing {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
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

    /// Three reads: the baseline; A changed, B removed and C new; B listed again and C changed.
    fn reads() -> Vec<Vec<Sailing>> {
        vec![
            vec![sailing(1, "A1"), sailing(2, "B1")],
            vec![sailing(1, "A2"), sailing(3, "C1")],
            vec![sailing(1, "A2"), sailing(2, "B1"), sailing(3, "C2")],
        ]
    }

    fn keys() -> Vec<SailingKey> {
        vec![
            sailing(1, "").key(),
            sailing(2, "").key(),
            sailing(3, "").key(),
        ]
    }

    fn day(day: u8) -> Date {
        Date::new(2026, 12, day).expect("A real date")
    }

    /// Read `index`, checked on `on`. Every attempt at one read has the same `read_at`, so that a
    /// finished check stores exactly what an uninterrupted one does.
    fn read(index: usize, on: Date) -> Check {
        Check {
            day: on,
            read_at: UtcSeconds(i64::try_from(index).expect("Small") * 1000),
            requests: 1,
            outcome: Outcome::Read(reads()[index].clone()),
        }
    }

    fn failed(on: Date) -> Check {
        Check {
            day: on,
            read_at: UtcSeconds(99),
            requests: 1,
            outcome: Outcome::Failed(Failure {
                reason: FailureReason::Unreachable,
                detail: "The site could not be reached".to_owned(),
            }),
        }
    }

    fn id() -> SearchId {
        SearchId::new("search").expect("A real id")
    }

    #[derive(Debug, PartialEq)]
    struct Snapshot {
        checks: Vec<CheckRecord>,
        changes: Vec<Change>,
        state: SearchState,
        versions: Vec<Vec<Version>>,
    }

    fn snapshot(store: &MemoryStore) -> Snapshot {
        Snapshot {
            checks: store.checks(&id()).expect("Readable"),
            changes: store.changes(&id()).expect("Readable"),
            state: store.search_state(&id()).expect("Readable"),
            versions: keys()
                .iter()
                .map(|key| store.versions(key).expect("Readable"))
                .collect(),
        }
    }

    /// The day check `index` is made on, `attempt` days after its first.
    fn day_of(index: usize, attempt: u8) -> Date {
        day(1 + 10 * u8::try_from(index).expect("Small") + attempt)
    }

    /// Records every read in order, each on its first day but `index`, made by `steps` instead.
    fn run(store: &mut MemoryStore, index: usize, steps: &[(Check, Option<usize>)]) {
        for each in 0..reads().len() {
            if each != index {
                record_check(store, &id(), &read(each, day_of(each, 0))).expect("Stored");
                continue;
            }
            for (check, cut) in steps {
                if let Some(writes) = cut {
                    store.cut_off_after(*writes);
                }
                let outcome = record_check(store, &id(), check);
                store.reconnect();
                match (cut, outcome) {
                    (Some(_), Err(RecordError::Store(MemoryError::CutOff)) | Ok(_))
                    | (None, Ok(_)) => {}
                    (_, other) => panic!("Unexpected outcome {other:?}"),
                }
            }
        }
    }

    /// The writes check `index` takes when nothing cuts it off.
    fn writes_of(index: usize) -> usize {
        let mut store = MemoryStore::new();
        for each in 0..index {
            record_check(&mut store, &id(), &read(each, day_of(each, 0))).expect("Stored");
        }
        let before = store.writes();
        record_check(&mut store, &id(), &read(index, day_of(index, 0))).expect("Stored");
        store.writes() - before
    }

    /// The store after every read, check `index` made by `steps`.
    fn outcome(index: usize, steps: &[(Check, Option<usize>)]) -> Snapshot {
        let mut store = MemoryStore::new();
        run(&mut store, index, steps);
        snapshot(&store)
    }

    #[test]
    fn the_reference_reports_each_change_once() {
        let changes = outcome(usize::MAX, &[]).changes;
        let kinds: Vec<(Date, ChangeKind)> = changes.iter().map(|c| (c.day, c.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                (day(11), ChangeKind::Changed),
                (day(11), ChangeKind::Removed),
                (day(11), ChangeKind::New),
                (day(21), ChangeKind::New),
                (day(21), ChangeKind::Changed),
            ]
        );
    }

    #[test]
    fn a_check_cut_off_anywhere_is_finished_the_same_day() {
        for index in 0..reads().len() {
            let expected = outcome(index, &[(read(index, day_of(index, 0)), None)]);
            for cut in 0..writes_of(index) {
                let got = outcome(
                    index,
                    &[
                        (read(index, day_of(index, 0)), Some(cut)),
                        (read(index, day_of(index, 0)), None),
                    ],
                );
                assert_eq!(got, expected, "Check {index} cut after {cut} writes");
            }
        }
    }

    #[test]
    fn a_check_cut_off_anywhere_is_finished_on_a_later_day() {
        for index in 0..reads().len() {
            let expected = outcome(index, &[(read(index, day_of(index, 1)), None)]);
            for cut in 0..writes_of(index) {
                let got = outcome(
                    index,
                    &[
                        (read(index, day_of(index, 0)), Some(cut)),
                        (read(index, day_of(index, 1)), None),
                    ],
                );
                assert_eq!(got, expected, "Check {index} cut after {cut} writes");
            }
        }
    }

    #[test]
    fn a_failed_check_after_a_cut_off_one_leaves_it_to_the_next() {
        for index in 0..reads().len() {
            let expected = outcome(
                index,
                &[
                    (failed(day_of(index, 0)), None),
                    (read(index, day_of(index, 1)), None),
                ],
            );
            for cut in 0..writes_of(index) {
                let got = outcome(
                    index,
                    &[
                        (read(index, day_of(index, 0)), Some(cut)),
                        (failed(day_of(index, 0)), None),
                        (read(index, day_of(index, 1)), None),
                    ],
                );
                assert_eq!(got, expected, "Check {index} cut after {cut} writes");
            }
        }
    }

    #[test]
    fn a_check_cut_off_twice_is_finished_by_the_third() {
        for index in 0..reads().len() {
            let expected = outcome(index, &[(read(index, day_of(index, 2)), None)]);
            for first in 0..writes_of(index) {
                for second in 0..writes_of(index) {
                    let got = outcome(
                        index,
                        &[
                            (read(index, day_of(index, 0)), Some(first)),
                            (read(index, day_of(index, 1)), Some(second)),
                            (read(index, day_of(index, 2)), None),
                        ],
                    );
                    assert_eq!(
                        got, expected,
                        "Check {index} cut after {first}, then {second} writes"
                    );
                }
            }
        }
    }

    #[test]
    fn a_day_checked_or_before_the_last_success_is_refused_unwritten() {
        let mut store = MemoryStore::new();
        record_check(&mut store, &id(), &read(0, day(5))).expect("Stored");
        let writes = store.writes();
        assert!(matches!(
            record_check(&mut store, &id(), &read(1, day(5))),
            Err(RecordError::AlreadyChecked { day: on }) if on == day(5)
        ));
        assert!(matches!(
            record_check(&mut store, &id(), &read(1, day(4))),
            Err(RecordError::NotAfterLastSuccess { .. })
        ));
        assert_eq!(store.writes(), writes);
    }
}
