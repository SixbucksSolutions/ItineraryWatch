//! The store the history is kept in, and [`record_check`], which compares a check and writes it.

use std::collections::BTreeMap;
use std::fmt;

use sailing::{Date, Sailing, SailingKey};

use crate::{
    Change, Check, CheckRecord, CompareError, Listing, Outcome, SailingIdStore, SearchId,
    SearchState, Version, Write, compare, ensure_sailing_id, seen_versions_to_read,
};

/// Where the history is kept: the in-memory [`MemoryStore`](crate::MemoryStore) here, and T02's
/// `DynamoDB` table.
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **[`Store::search_state`], [`Store::latest_versions`], [`Store::version`] and [`Store::check`]
///   MUST be strongly consistent reads** (for `DynamoDB`, `ConsistentRead`). A check finishes one
///   cut off halfway only by reading back that one's writes: a stale `latest_versions` would reuse
///   a version's number and overwrite a stored version, and a stale `search_state` would report a
///   change twice. The history's other reads MAY be eventually consistent.
/// - **A store SHOULD put a [`Write::Version`] on the condition that no version is stored under its
///   number or the one stored holds the same record**, and fail otherwise, so that a version's
///   number is never reused for another record. A repeated write passes the condition: a retry
///   finds the version it wrote latest and equal to its read, and only moves its `last_read`.
/// - The text form of a sailing key in a table key (D75) is the store's, not this crate's.
/// - **[`Store::listing`], [`Store::listings`] and [`Store::latest_check`] are reads for a reader
///   that needs less than [`Store::search_state`] or [`Store::checks`] give** (the API's sailings'
///   routes, E0.8-T01-S02). Each has a default built on those two, which is correct for any store;
///   **a store over a table SHOULD override each with its one item or its narrower read**, as
///   `DynamoDB`'s and [`MemoryStore`](crate::MemoryStore) do. **[`Store::changes_since`] is the
///   same for [`Store::changes`]** (E0.12-T02-S03, D247), **and [`Store::versions_from`] for
///   [`Store::versions`]** (E0.12-T04-S01, D269): each default is correct for any store, and
///   `DynamoDB`'s is the one bounded `Query`.
pub trait Store {
    /// Why a read or a write failed.
    type Error: std::error::Error;

    /// The search's state: the day of its last successful check, and every listing it has.
    ///
    /// The last successful check is the latest check whose result is a read, which MAY be older
    /// than the latest check: a store MUST look past failed checks to find it.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn search_state(&self, search: &SearchId) -> Result<SearchState, Self::Error>;

    /// The search's listing of the sailing `key`, if one is stored: the one `LISTED#` item. It is
    /// the listing as stored, which a check cut off halfway MAY have written.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn listing(&self, search: &SearchId, key: &SailingKey) -> Result<Option<Listing>, Self::Error> {
        Ok(self.listings(search)?.remove(key))
    }

    /// Every listing the search has, by sailing, as stored, without reading its checks.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn listings(&self, search: &SearchId) -> Result<BTreeMap<SailingKey, Listing>, Self::Error> {
        Ok(self.search_state(search)?.listings)
    }

    /// The search's check of the latest day, read or failed, if it has one.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, Self::Error> {
        Ok(self.checks(search)?.pop())
    }

    /// The latest stored version of each of `keys` that has one.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Self::Error>;

    /// One version of the sailing, if it is stored.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, Self::Error>;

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

    /// The search's changes dated `first` or later, by day and then by sailing, as
    /// [`Store::changes`] gives them (E0.12-T02-S03, D247). **A store over a table SHOULD override
    /// it with one `Query` bounded by the day** (`CHANGE#<first>` to the end of the prefix), so
    /// that a reader of the last few days does not read every change the search has ever
    /// reported; the default reads them all and drops the older.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn changes_since(&self, search: &SearchId, first: Date) -> Result<Vec<Change>, Self::Error> {
        let mut changes = self.changes(search)?;
        changes.retain(|change| change.day >= first);
        Ok(changes)
    }

    /// Every version of the sailing, oldest first.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, Self::Error>;

    /// The sailing's versions numbered `first` or higher, oldest first, as [`Store::versions`]
    /// gives them (E0.12-T04-S01, D266, D269). **A store over a table SHOULD override it with one
    /// `Query` bounded by the number** (`V#<first>` to the highest number a key holds), so that a
    /// reader of a sailing's last few versions does not read every version it has ever had; the
    /// default reads them all and drops the older. Its newest is the sailing's latest version, as
    /// [`Store::latest_versions`] gives it, whenever it returns any.
    ///
    /// # Errors
    ///
    /// When the store cannot be read.
    fn versions_from(&self, key: &SailingKey, first: u32) -> Result<Vec<Version>, Self::Error> {
        let mut versions = self.versions(key)?;
        versions.retain(|version| version.number >= first);
        Ok(versions)
    }
}

/// Why [`record_check`] stored nothing, or did not finish.
#[derive(Debug)]
pub enum RecordError<E> {
    /// The search already has a check for the day. Found before the comparison, nothing was
    /// written; found by [`Store::put_check_if_absent`], the check's other writes were stored, as
    /// a check cut off halfway's are, though that cannot happen while two checks never overlap.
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
    /// The store's history is inconsistent: it lacks a version a listing names, so the check
    /// cannot be compared. Nothing was written.
    Inconsistent(CompareError),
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
            Self::Inconsistent(error) => write!(f, "The store's history is inconsistent: {error}"),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for RecordError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::Inconsistent(error) => Some(error),
            Self::AlreadyChecked { .. } | Self::NotAfterLastSuccess { .. } => None,
        }
    }
}

/// Records one check of a search: reads its state, the latest versions of the sailings it read and
/// the versions the search saw where they are not the latest, compares with [`compare`], **makes
/// the id of each sailing a read lists that has none** ([`ensure_sailing_id`], E0.8-T06-S01, D143),
/// and writes in order, the check last and only if none exists for its day. Returns the changes it
/// reported, which are none for a baseline or a failed check.
///
/// **The ids come before every other write**, so that a listed sailing never lacks an id: an id
/// that cannot be read or made is [`RecordError::Store`], and the check's versions, listings,
/// changes and check are not written, as after any other store error, so that the next check
/// makes it. Making an id is safe to repeat, as every write before the check MUST be.
///
/// # Errors
///
/// [`RecordError::AlreadyChecked`] when the search has a check for the day, and
/// [`RecordError::NotAfterLastSuccess`] when the day is not after its last successful check, each
/// found before anything is written; [`RecordError::AlreadyChecked`] also when the conditional
/// write of the check finds one, after the other writes; [`RecordError::Inconsistent`] when the
/// store lacks a version the comparison needs, before anything is written; [`RecordError::Store`]
/// when a read or a write fails, a sailing's id among them.
pub fn record_check<S: SailingIdStore>(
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
    let mut seen = BTreeMap::new();
    for (key, number) in seen_versions_to_read(&state, &latest, check) {
        if let Some(version) = store.version(&key, number).map_err(RecordError::Store)? {
            seen.insert(key, version);
        }
    }
    let mut changes = Vec::new();
    let writes =
        compare(search, &state, &latest, &seen, check).map_err(RecordError::Inconsistent)?;
    for key in &keys {
        ensure_sailing_id(store, key).map_err(RecordError::Store)?;
    }
    for write in writes {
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
        Change, ChangeKind, Check, CheckRecord, MemoryError, MemoryStore, Outcome, SailingIds,
        SearchId, SearchState, UtcSeconds, Version, sailing_by_id,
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
            elapsed_ms: None,
            outcome: Outcome::Read(reads()[index].clone()),
        }
    }

    fn failed(on: Date) -> Check {
        Check {
            day: on,
            read_at: UtcSeconds(99),
            requests: 1,
            elapsed_ms: None,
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
        /// For each sailing, whether it has an id that its lookup gives back. The ids are random,
        /// so two runs compare by this, never by the ids themselves.
        ids: Vec<bool>,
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
            ids: keys()
                .iter()
                .map(|key| {
                    store
                        .sailing_id(key)
                        .expect("Readable")
                        .is_some_and(|sailing| {
                            sailing_by_id(store, sailing).expect("Readable").as_ref() == Some(key)
                        })
                })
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
                    // A retry finds the ids the first attempt made, so it takes fewer writes than a
                    // whole check, and a cut after all of them cuts nothing: its check is stored,
                    // and the outcome MUST be that of a second attempt not cut at all.
                    if got.checks.iter().any(|check| check.day == day_of(index, 1)) {
                        let uncut = outcome(
                            index,
                            &[
                                (read(index, day_of(index, 0)), Some(first)),
                                (read(index, day_of(index, 1)), None),
                                (read(index, day_of(index, 2)), None),
                            ],
                        );
                        assert_eq!(
                            got, uncut,
                            "Check {index} cut after {first}, then not cut by {second} writes"
                        );
                        continue;
                    }
                    assert_eq!(
                        got, expected,
                        "Check {index} cut after {first}, then {second} writes"
                    );
                }
            }
        }
    }

    fn check_of(on: Date, sailings: Vec<Sailing>) -> Check {
        Check {
            day: on,
            read_at: UtcSeconds(500),
            requests: 1,
            elapsed_ms: None,
            outcome: Outcome::Read(sailings),
        }
    }

    /// A store with the baseline (A and B) and, cut off after `cut` writes, a check on day 11 that
    /// reads A changed; and how many writes that check takes whole.
    fn changed_then_cut_off(cut: usize) -> (MemoryStore, usize) {
        let mut store = MemoryStore::new();
        record_check(&mut store, &id(), &read(0, day(1))).expect("Stored");
        let changed = check_of(day(11), vec![sailing(1, "A2"), sailing(2, "B1")]);
        let mut whole = store.clone();
        let before = whole.writes();
        record_check(&mut whole, &id(), &changed).expect("Stored");
        store.cut_off_after(cut);
        assert!(matches!(
            record_check(&mut store, &id(), &changed),
            Err(RecordError::Store(MemoryError::CutOff))
        ));
        store.reconnect();
        (store, whole.writes() - before)
    }

    #[test]
    fn a_same_day_retry_reading_another_record_reports_one_change_from_the_seen_version() {
        let total = changed_then_cut_off(0).1;
        for cut in 0..total {
            let (mut store, _) = changed_then_cut_off(cut);
            let again = check_of(day(11), vec![sailing(1, "A3"), sailing(2, "B1")]);
            let reported = record_check(&mut store, &id(), &again).expect("Stored");
            // A2 is version 2 once the cut-off check stored it, its first write; A3 comes after.
            let a3 = if cut == 0 { 2 } else { 3 };
            let expected = vec![Change {
                day: day(11),
                key: sailing(1, "").key(),
                kind: ChangeKind::Changed,
                before: Some(1),
                after: Some(a3),
            }];
            assert_eq!(reported, expected, "Cut after {cut}");
            assert_eq!(store.changes(&id()).expect("Readable"), expected);
            let versions = store.versions(&sailing(1, "").key()).expect("Readable");
            let numbers: Vec<u32> = versions.iter().map(|version| version.number).collect();
            assert_eq!(numbers, (1..=a3).collect::<Vec<u32>>(), "Cut after {cut}");
            assert_eq!(versions.last().map(|v| &v.sailing), Some(&sailing(1, "A3")));
            let state = store.search_state(&id()).expect("Readable");
            assert_eq!(state.listings[&sailing(1, "").key()].version_seen, a3);
        }
    }

    #[test]
    fn a_later_day_retry_turns_a_pending_change_into_a_removal() {
        let total = changed_then_cut_off(0).1;
        for cut in 0..total {
            let (mut store, _) = changed_then_cut_off(cut);
            let later = check_of(day(12), vec![sailing(2, "B1")]);
            let reported = record_check(&mut store, &id(), &later).expect("Stored");
            let expected = vec![Change {
                day: day(12),
                key: sailing(1, "").key(),
                kind: ChangeKind::Removed,
                before: Some(1),
                after: None,
            }];
            assert_eq!(reported, expected, "Cut after {cut}");
            assert_eq!(store.changes(&id()).expect("Readable"), expected);
            let state = store.search_state(&id()).expect("Readable");
            let listing = &state.listings[&sailing(1, "").key()];
            assert!(!listing.listed);
            assert_eq!(listing.version_seen, 1, "Cut after {cut}");
            assert_eq!(listing.last_listed(), Some(day(1)));
        }
    }

    #[test]
    fn every_sailing_a_check_lists_gets_one_id_that_never_changes() {
        let mut store = MemoryStore::new();
        record_check(&mut store, &id(), &read(0, day(1))).expect("Stored");
        let first = snapshot(&store).ids;
        assert_eq!(
            first,
            [true, true, false],
            "A and B are listed, C is not yet"
        );
        let a = store.sailing_id(&keys()[0]).expect("Readable");
        let b = store.sailing_id(&keys()[1]).expect("Readable");
        assert_ne!(a, b);
        // A changed, B removed and C new: A keeps its id, B keeps its own, and C gets one.
        record_check(&mut store, &id(), &read(1, day(11))).expect("Stored");
        assert_eq!(snapshot(&store).ids, [true, true, true]);
        assert_eq!(store.sailing_id(&keys()[0]).expect("Readable"), a);
        assert_eq!(store.sailing_id(&keys()[1]).expect("Readable"), b);
        // A failed check makes no id and writes nothing else but its check.
        let writes = store.writes();
        record_check(&mut store, &id(), &failed(day(12))).expect("Stored");
        assert_eq!(store.writes(), writes + 1);
    }

    #[test]
    fn a_check_whose_id_cannot_be_made_writes_nothing_after_it() {
        let mut store = MemoryStore::new();
        // The first sailing's id item is refused and then not found: an id that cannot be settled.
        store.race_next_sailing_id(crate::IdRace::Vanish);
        assert!(matches!(
            record_check(&mut store, &id(), &read(0, day(1))),
            Err(RecordError::Store(MemoryError::SailingIdUnsettled))
        ));
        let after = snapshot(&store);
        assert_eq!(after.checks, Vec::new());
        assert_eq!(after.versions, vec![Vec::new(); 3]);
        assert!(after.state.listings.is_empty());
        // The next check makes the ids and the rest.
        record_check(&mut store, &id(), &read(0, day(1))).expect("Stored");
        assert_eq!(snapshot(&store).ids, [true, true, false]);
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
