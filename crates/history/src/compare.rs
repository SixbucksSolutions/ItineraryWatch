//! The comparison (D11, D66): pure, with no I/O and no clock.

use std::collections::{BTreeMap, BTreeSet};

use sailing::{Date, Sailing, SailingKey};

use crate::{
    Change, ChangeKind, Check, CheckRecord, CheckResult, Listing, Outcome, SearchId, SearchState,
    Span, Version, Write,
};

/// Compares one check of a search with what is stored, and returns the writes that record it, in
/// the order they MUST be applied, the check last.
///
/// `latest` holds the latest stored version of each sailing the check read; a sailing with none
/// yet is absent. `check.day` MUST be later than `state.last_success`;
/// [`record_check`](crate::record_check) refuses any other.
///
/// A failed check gives its [`Write::Check`] alone. A read that lists one sailing twice is
/// compared by the first of the two.
///
/// The crate's documentation says what each write is for and why their order and keys make a
/// check cut off halfway safe to finish.
#[must_use]
pub fn compare(
    search: &SearchId,
    state: &SearchState,
    latest: &BTreeMap<SailingKey, Version>,
    check: &Check,
) -> Vec<Write> {
    // The search's id is part of every write's key, which the store adds; the writes themselves
    // do not depend on it.
    let _ = search;
    let sailings = match &check.outcome {
        Outcome::Failed(failure) => {
            return vec![Write::Check(record(
                check,
                CheckResult::Failed(failure.clone()),
            ))];
        }
        Outcome::Read(sailings) => sailings,
    };
    let mut read: BTreeMap<SailingKey, &Sailing> = BTreeMap::new();
    for sailing in sailings {
        read.entry(sailing.key()).or_insert(sailing);
    }
    let keys: BTreeSet<&SailingKey> = state.listings.keys().chain(read.keys()).collect();
    let mut writes = Vec::new();
    for key in keys {
        let today = read
            .get(key)
            .map(|sailing| version_for(sailing, latest.get(key), check));
        compare_one(
            key,
            state.listings.get(key),
            state.last_success,
            today.as_ref(),
            check.day,
            &mut writes,
        );
    }
    let count = u32::try_from(read.len()).unwrap_or(u32::MAX);
    writes.push(Write::Check(record(
        check,
        CheckResult::Read { sailings: count },
    )));
    writes
}

/// The stored check for `check`, with `result`.
fn record(check: &Check, result: CheckResult) -> CheckRecord {
    CheckRecord {
        day: check.day,
        read_at: check.read_at,
        requests: check.requests,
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

/// The change from `before` to `after`, the versions the search saw at its last successful check
/// and sees now, each `None` when the sailing is not listed.
fn change_kind(before: Option<u32>, after: Option<u32>) -> Option<ChangeKind> {
    match (before, after) {
        (None, Some(_)) => Some(ChangeKind::New),
        (Some(_), None) => Some(ChangeKind::Removed),
        (Some(was), Some(now)) if was != now => Some(ChangeKind::Changed),
        _ => None,
    }
}

/// Appends one sailing's writes, in the crate's rule 3 order: its version, the retraction of a
/// pending change, its listing, and its change.
fn compare_one(
    key: &SailingKey,
    stored: Option<&Listing>,
    last_success: Option<Date>,
    today: Option<&Version>,
    day: Date,
    writes: &mut Vec<Write>,
) {
    let pending = stored
        .and_then(|listing| listing.last_change.as_ref())
        .filter(|change| last_success.is_none_or(|last| change.day > last));
    let was = committed(stored, pending, last_success);
    let now = today.map(|version| version.number);
    // A baseline reports nothing (D66).
    let change = last_success
        .and(change_kind(was.listed, now))
        .map(|kind| Change {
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
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sailing::{CruiseLine, Date, Day, Itinerary, Port, Sailing, SailingKey};

    use super::compare;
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
            &check("2026-12-03", vec![v2.sailing.clone()]),
        );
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
            &check("2026-12-02", vec![]),
        );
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
            &check("2026-12-01", vec![one.clone(), one]),
        );
        assert!(matches!(
            writes.last(),
            Some(Write::Check(CheckRecord {
                result: CheckResult::Read { sailings: 1 },
                ..
            }))
        ));
    }
}
