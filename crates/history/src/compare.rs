//! The comparison (D11, D66): pure, with no I/O and no clock.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use sailing::{Date, Sailing, SailingKey};

use crate::{
    Change, ChangeKind, Check, CheckRecord, CheckResult, Listing, Outcome, SearchId, SearchState,
    Span, Version, Write,
};

/// Compares one check of a search with what is stored, and returns the writes that record it, in
/// the order they MUST be applied, the check last.
///
/// - `latest` holds the latest stored version of each sailing the check read; a sailing with none
///   yet is absent.
/// - `seen` holds the version the search saw at its last successful check of each sailing that
///   [`seen_versions_to_read`] names: those it listed then and reads now, where that version is
///   not the latest. **A sailing is changed for the search only when its record differs, by the
///   `sailing` crate's equality, from the version the search saw** (D75), so a record read back
///   to the one the search saw is no change, and its listing silently moves to the version read.
/// - `check.day` MUST be later than `state.last_success`; [`record_check`](crate::record_check)
///   refuses any other.
///
/// A failed check gives its [`Write::Check`] alone. A read that lists one sailing twice is
/// compared by the first of the two.
///
/// The crate's documentation says what each write is for and why their order and keys make a
/// check cut off halfway safe to finish.
///
/// # Errors
///
/// [`CompareError::SeenVersionMissing`] when a version the comparison needs is in neither `latest`
/// nor `seen`: it never guesses.
pub fn compare(
    search: &SearchId,
    state: &SearchState,
    latest: &BTreeMap<SailingKey, Version>,
    seen: &BTreeMap<SailingKey, Version>,
    check: &Check,
) -> Result<Vec<Write>, CompareError> {
    // The search's id is part of every write's key, which the store adds; the writes themselves
    // do not depend on it.
    let _ = search;
    let sailings = match &check.outcome {
        Outcome::Failed(_) => return Ok(vec![Write::Check(check_record(check))]),
        Outcome::Read(sailings) => sailings,
    };
    let read = by_key(sailings);
    let keys: BTreeSet<&SailingKey> = state.listings.keys().chain(read.keys()).collect();
    let mut writes = Vec::new();
    for key in keys {
        let today = read
            .get(key)
            .map(|sailing| version_for(sailing, latest.get(key), check));
        compare_one(
            &Inputs {
                key,
                stored: state.listings.get(key),
                last_success: state.last_success,
                latest: latest.get(key),
                seen: seen.get(key),
                today: today.as_ref(),
                day: check.day,
            },
            &mut writes,
        )?;
    }
    writes.push(Write::Check(check_record(check)));
    Ok(writes)
}

/// Why [`compare`] could not compare a check. Its text is for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompareError {
    /// The version the search saw of a sailing it lists is not the latest, and is missing from
    /// `seen`, so whether the sailing changed cannot be judged (D75). From a store, it means the
    /// version is not stored, which no write of this crate's removes.
    SeenVersionMissing {
        /// The sailing.
        key: SailingKey,
        /// The version the search saw.
        number: u32,
    },
}

impl fmt::Display for CompareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SeenVersionMissing { key, number } => write!(
                f,
                "Version {number} of {:?}'s {} departing {}, which the search saw, is missing",
                key.cruise_line, key.ship, key.departure
            ),
        }
    }
}

impl std::error::Error for CompareError {}

/// The versions [`compare`] needs in its `seen`: for each sailing the check reads that
/// the search listed at its last successful check, the version it saw then, where that is not the
/// sailing's latest. Empty for a failed check or a baseline.
#[must_use]
pub fn seen_versions_to_read(
    state: &SearchState,
    latest: &BTreeMap<SailingKey, Version>,
    check: &Check,
) -> Vec<(SailingKey, u32)> {
    let Outcome::Read(sailings) = &check.outcome else {
        return Vec::new();
    };
    by_key(sailings)
        .into_keys()
        .filter_map(|key| {
            let stored = state.listings.get(&key);
            let pending = pending_of(stored, state.last_success);
            let seen = committed(stored, pending, state.last_success).listed?;
            let is_latest = latest.get(&key).is_some_and(|v| v.number == seen);
            (!is_latest).then_some((key, seen))
        })
        .collect()
}

/// The sailings read, by key, each the first read under its key.
fn by_key(sailings: &[Sailing]) -> BTreeMap<SailingKey, &Sailing> {
    let mut read: BTreeMap<SailingKey, &Sailing> = BTreeMap::new();
    for sailing in sailings {
        read.entry(sailing.key()).or_insert(sailing);
    }
    read
}

/// The listing's pending change: one dated after the last successful check, which a check cut off
/// halfway wrote.
fn pending_of(stored: Option<&Listing>, last_success: Option<Date>) -> Option<&Change> {
    stored
        .and_then(|listing| listing.last_change.as_ref())
        .filter(|change| last_success.is_none_or(|last| change.day > last))
}

/// The check as [`compare`] writes it, and so as [`record_check`](crate::record_check) stores
/// it: its day, `read_at`, requests and `elapsed_ms`, and its result, a read counting its
/// sailings by key, as the comparison does, or the failure.
#[must_use]
pub fn check_record(check: &Check) -> CheckRecord {
    let result = match &check.outcome {
        Outcome::Read(sailings) => CheckResult::Read {
            sailings: u32::try_from(by_key(sailings).len()).unwrap_or(u32::MAX),
        },
        Outcome::Failed(failure) => CheckResult::Failed(failure.clone()),
    };
    CheckRecord {
        day: check.day,
        read_at: check.read_at,
        requests: check.requests,
        elapsed_ms: check.elapsed_ms,
        result,
    }
}

/// The version `sailing` is read as: the latest, with its `last_read` moved, when the record is
/// the same, or else a new one, numbered one more.
fn version_for(sailing: &Sailing, latest: Option<&Version>, check: &Check) -> Version {
    match latest {
        Some(version) if version.sailing == *sailing => Version {
            last_read: version.last_read.max(check.read_at),
            ..version.clone()
        },
        _ => Version {
            number: latest.map_or(1, |version| version.number + 1),
            sailing: sailing.clone(),
            first_read: check.read_at,
            last_read: check.read_at,
        },
    }
}

/// A listing as the search's last successful check left it (the crate's rule 1).
struct Committed {
    /// Its spans, each on or before the last successful check's day.
    spans: Vec<Span>,
    /// The version it was listed with at that check, if it was listed.
    listed: Option<u32>,
    /// The version it last saw.
    version_seen: Option<u32>,
}

/// Recovers the committed listing from the stored one, which a check cut off halfway MAY have
/// written, given the pending change, if any.
fn committed(
    stored: Option<&Listing>,
    pending: Option<&Change>,
    last_success: Option<Date>,
) -> Committed {
    let (Some(stored), Some(last_success)) = (stored, last_success) else {
        return Committed {
            spans: Vec::new(),
            listed: None,
            version_seen: None,
        };
    };
    let spans: Vec<Span> = stored
        .spans
        .iter()
        .filter(|span| span.first <= last_success)
        .map(|span| Span {
            first: span.first,
            last: span.last.min(last_success),
        })
        .collect();
    let version_seen = match pending {
        Some(change) => change.before.or(Some(stored.version_seen)),
        None => Some(stored.version_seen),
    };
    let listed = spans
        .last()
        .is_some_and(|span| span.last == last_success)
        .then_some(version_seen)
        .flatten();
    Committed {
        spans,
        listed,
        version_seen,
    }
}

/// What [`compare_one`] compares for one sailing.
struct Inputs<'a> {
    /// The sailing.
    key: &'a SailingKey,
    /// The search's listing of it, as stored.
    stored: Option<&'a Listing>,
    /// The day of the search's last successful check.
    last_success: Option<Date>,
    /// The sailing's latest version before this check.
    latest: Option<&'a Version>,
    /// The version the search saw at its last successful check, when it is not the latest.
    seen: Option<&'a Version>,
    /// The version this check reads, if it lists the sailing.
    today: Option<&'a Version>,
    /// The check's day.
    day: Date,
}

impl Inputs<'_> {
    /// The change from the version the search saw at its last successful check, `before`, to the
    /// one it reads now, each `None` when the sailing is not listed. A listed sailing is changed
    /// only when its record differs from the one the search saw (D75).
    fn change_kind(&self, before: Option<u32>) -> Result<Option<ChangeKind>, CompareError> {
        Ok(match (before, self.today) {
            (None, Some(_)) => Some(ChangeKind::New),
            (Some(_), None) => Some(ChangeKind::Removed),
            (Some(was), Some(now)) if was != now.number => {
                let record = [self.latest, self.seen]
                    .into_iter()
                    .flatten()
                    .find(|version| version.number == was)
                    .map(|version| &version.sailing)
                    .ok_or_else(|| CompareError::SeenVersionMissing {
                        key: self.key.clone(),
                        number: was,
                    })?;
                (*record != now.sailing).then_some(ChangeKind::Changed)
            }
            _ => None,
        })
    }
}

/// Appends one sailing's writes, in the crate's rule 3 order: its version, the retraction of a
/// pending change, its listing, and its change.
fn compare_one(inputs: &Inputs<'_>, writes: &mut Vec<Write>) -> Result<(), CompareError> {
    let &Inputs {
        key,
        stored,
        last_success,
        today,
        day,
        ..
    } = inputs;
    let pending = pending_of(stored, last_success);
    let was = committed(stored, pending, last_success);
    let now = today.map(|version| version.number);
    // A baseline reports nothing (D66), so it needs no seen version.
    let kind = match last_success {
        Some(_) => inputs.change_kind(was.listed)?,
        None => None,
    };
    let change = kind.map(|kind| Change {
        day,
        key: key.clone(),
        kind,
        before: was.listed,
        after: now,
    });

    if let Some(version) = today {
        writes.push(Write::Version(version.clone()));
    }
    if let Some(pending) = pending
        && (pending.day != day || change.is_none())
    {
        writes.push(Write::RetractChange {
            day: pending.day,
            key: key.clone(),
        });
    }

    let mut spans = was.spans;
    match (now, was.listed) {
        (Some(_), Some(_)) => {
            if let Some(span) = spans.last_mut() {
                span.last = day;
            }
        }
        (Some(_), None) => spans.push(Span {
            first: day,
            last: day,
        }),
        (None, _) => {}
    }
    match (now.or(was.version_seen), spans.is_empty()) {
        (Some(version_seen), false) => {
            let listing = Listing {
                key: key.clone(),
                version_seen,
                spans,
                listed: now.is_some(),
                // A change already committed is kept, so that a listing with nothing new is not
                // written again; it is not pending, so it is never finished again.
                last_change: change.clone().or_else(|| {
                    pending
                        .is_none()
                        .then(|| stored.and_then(|listing| listing.last_change.clone()))
                        .flatten()
                }),
            };
            if stored != Some(&listing) {
                writes.push(Write::Listing(listing));
            }
        }
        _ => {
            if stored.is_some() {
                writes.push(Write::RetractListing(key.clone()));
            }
        }
    }

    if let Some(change) = change {
        writes.push(Write::Change(change));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sailing::{
        CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
    };

    use super::{check_record, compare};
    use crate::{
        Change, ChangeKind, Check, CheckRecord, CheckResult, Listing, Outcome, SearchId,
        SearchState, Span, UtcSeconds, Version, Write,
    };

    fn date(text: &str) -> Date {
        text.parse().expect("A real date")
    }

    fn sailing(departure: &str, port: &str) -> Sailing {
        Sailing {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
            departure: date(departure),
            itinerary: Itinerary {
                code: "EC12D059".to_owned(),
                title: "12 Night Ultimate Southern Caribbean".to_owned(),
            },
            days: vec![Day::port(
                date(departure),
                Port {
                    name: port.to_owned(),
                    arrival: None,
                    departure: None,
                },
            )],
        }
    }

    fn check(day: &str, sailings: Vec<Sailing>) -> Check {
        Check {
            day: date(day),
            read_at: UtcSeconds(1),
            requests: 1,
            elapsed_ms: None,
            outcome: Outcome::Read(sailings),
        }
    }

    fn id() -> SearchId {
        SearchId::new("s").expect("A real id")
    }

    fn key() -> SailingKey {
        sailing("2028-01-17", "A").key()
    }

    #[test]
    fn a_pending_change_from_an_earlier_day_moves_to_this_one() {
        // A check on 2026-12-02 wrote version 2 and the listing, and was cut off.
        let v2 = Version {
            number: 2,
            sailing: sailing("2028-01-17", "B"),
            first_read: UtcSeconds(1),
            last_read: UtcSeconds(1),
        };
        let pending = Change {
            day: date("2026-12-02"),
            key: key(),
            kind: ChangeKind::Changed,
            before: Some(1),
            after: Some(2),
        };
        let state = SearchState {
            last_success: Some(date("2026-12-01")),
            listings: BTreeMap::from([(
                key(),
                Listing {
                    key: key(),
                    version_seen: 2,
                    spans: vec![Span {
                        first: date("2026-11-30"),
                        last: date("2026-12-02"),
                    }],
                    listed: true,
                    last_change: Some(pending),
                },
            )]),
        };
        let latest = BTreeMap::from([(key(), v2.clone())]);
        let writes = compare(
            &id(),
            &state,
            &latest,
            &BTreeMap::from([(
                key(),
                Version {
                    number: 1,
                    sailing: sailing("2028-01-17", "A"),
                    first_read: UtcSeconds(0),
                    last_read: UtcSeconds(0),
                },
            )]),
            &check("2026-12-03", vec![v2.sailing.clone()]),
        )
        .expect("Compared");
        let change = Change {
            day: date("2026-12-03"),
            key: key(),
            kind: ChangeKind::Changed,
            before: Some(1),
            after: Some(2),
        };
        assert_eq!(
            writes,
            vec![
                Write::Version(v2),
                Write::RetractChange {
                    day: date("2026-12-02"),
                    key: key(),
                },
                Write::Listing(Listing {
                    key: key(),
                    version_seen: 2,
                    spans: vec![Span {
                        first: date("2026-11-30"),
                        last: date("2026-12-03"),
                    }],
                    listed: true,
                    last_change: Some(change.clone()),
                }),
                Write::Change(change),
                Write::Check(CheckRecord {
                    day: date("2026-12-03"),
                    read_at: UtcSeconds(1),
                    requests: 1,
                    elapsed_ms: None,
                    result: CheckResult::Read { sailings: 1 },
                }),
            ]
        );
    }

    #[test]
    fn a_half_written_baseline_leaves_no_listing_behind() {
        // A baseline wrote a listing of a sailing, was cut off, and the next read lists none.
        let state = SearchState {
            last_success: None,
            listings: BTreeMap::from([(
                key(),
                Listing {
                    key: key(),
                    version_seen: 1,
                    spans: vec![Span {
                        first: date("2026-12-01"),
                        last: date("2026-12-01"),
                    }],
                    listed: true,
                    last_change: None,
                },
            )]),
        };
        let writes = compare(
            &id(),
            &state,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &check("2026-12-02", vec![]),
        )
        .expect("Compared");
        assert_eq!(writes[0], Write::RetractListing(key()));
        assert_eq!(writes.len(), 2);
    }

    #[test]
    fn a_read_listing_one_sailing_twice_counts_it_once() {
        let one = sailing("2028-01-17", "A");
        let writes = compare(
            &id(),
            &SearchState::default(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &check("2026-12-01", vec![one.clone(), one]),
        )
        .expect("Compared");
        assert!(matches!(
            writes.last(),
            Some(Write::Check(CheckRecord {
                result: CheckResult::Read { sailings: 1 },
                ..
            }))
        ));
    }

    #[test]
    fn check_record_is_the_check_compare_writes() {
        let one = sailing("2028-01-17", "A");
        let other = sailing("2028-01-18", "A");
        let failed = Check {
            outcome: Outcome::Failed(Failure {
                reason: FailureReason::Unreachable,
                detail: "The site could not be reached".to_owned(),
            }),
            ..check("2026-12-01", vec![])
        };
        for each in [
            check("2026-12-01", vec![]),
            check("2026-12-01", vec![one.clone(), other, one]),
            failed,
        ] {
            let writes = compare(
                &id(),
                &SearchState::default(),
                &BTreeMap::new(),
                &BTreeMap::new(),
                &each,
            )
            .expect("Compared");
            assert_eq!(writes.last(), Some(&Write::Check(check_record(&each))));
        }
    }
}
