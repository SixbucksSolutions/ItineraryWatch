//! Builders and readers the test modules share: sailings, checks, searches and a digest of what a
//! store holds.

use std::collections::BTreeMap;

use history::{
    Change, ChangeKind, Check, CheckRecord, Listing, MemoryStore, Outcome, SearchId, Span, Store,
    UtcSeconds, Version, record_check,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
    ScenicCruising, Stop, TimeOfDay,
};

/// A search's id; a bad one is a mistake in the test itself.
pub(crate) fn search(text: &str) -> SearchId {
    SearchId::new(text).expect("The test's search id is a real id")
}

/// A day of December 2026: the UTC day a check is for.
pub(crate) fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("The test's day is a real date")
}

/// A real time of day; a bad one is a mistake in the test itself.
pub(crate) fn time(hour: u8, minute: u8) -> TimeOfDay {
    TimeOfDay::new(hour, minute).expect("The test's time is a real time")
}

/// 10:00 UTC on a day of December 2026, as whole seconds since the epoch.
pub(crate) fn ten_am(of_month: u8) -> UtcSeconds {
    // 2026-12-01 00:00 UTC.
    const FIRST: i64 = 1_796_083_200;
    UtcSeconds(FIRST + (i64::from(of_month) - 1) * 86_400 + 36_000)
}

/// A port stop with the times given.
pub(crate) fn port_stop(
    name: &str,
    arrival: Option<TimeOfDay>,
    departure: Option<TimeOfDay>,
) -> Stop {
    Stop::Port(Port {
        name: name.to_owned(),
        arrival,
        departure,
    })
}

/// A scenic cruising stop with the times given.
pub(crate) fn scenic_stop(name: &str, start: Option<TimeOfDay>, end: Option<TimeOfDay>) -> Stop {
    Stop::ScenicCruising(ScenicCruising {
        name: name.to_owned(),
        start,
        end,
    })
}

/// A day of the given stops; a refused list is a mistake in the test itself.
pub(crate) fn day_of(on: Date, stops: Vec<Stop>) -> Day {
    Day::new(on, stops).expect("The test's stops make a day")
}

/// A date in January 2028, where every test sailing departs or calls.
pub(crate) fn january(of_month: u8) -> Date {
    Date::new(2028, 1, of_month).expect("The test's date is a real date")
}

/// A Celebrity sailing of `ship` departing on a day of January 2028, with three days: its home
/// port, a day at sea, and Oranjestad docked from 8:00 to 23:00.
pub(crate) fn sailing(ship: &str, departs: u8) -> Sailing {
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: ship.to_owned(),
        departure: january(departs),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![
            day_of(
                january(departs),
                vec![port_stop(
                    "Fort Lauderdale, Florida",
                    None,
                    Some(time(16, 0)),
                )],
            ),
            Day::at_sea(january(departs + 1)),
            day_of(
                january(departs + 2),
                vec![port_stop(
                    "Oranjestad, Aruba",
                    Some(time(8, 0)),
                    Some(time(23, 0)),
                )],
            ),
        ],
    }
}

/// The first test sailing, `Eclipse` on 2028-01-10.
pub(crate) fn x() -> Sailing {
    sailing("Celebrity Eclipse", 10)
}

/// The second test sailing, `Apex` on 2028-01-12.
pub(crate) fn y() -> Sailing {
    sailing("Celebrity Apex", 12)
}

/// The third test sailing, `Edge` on 2028-01-14.
pub(crate) fn z() -> Sailing {
    sailing("Celebrity Edge", 14)
}

/// The fourth test sailing, `Beyond` on 2028-01-16.
pub(crate) fn w() -> Sailing {
    sailing("Celebrity Beyond", 16)
}

/// The key of every test sailing.
pub(crate) fn all_keys() -> Vec<SailingKey> {
    vec![x().key(), y().key(), z().key(), w().key()]
}

/// The sailing with its day at `index` replaced.
pub(crate) fn with_day(mut sailing: Sailing, index: usize, replacement: Day) -> Sailing {
    sailing.days[index] = replacement;
    sailing
}

/// The sailing with its Oranjestad day (the third) given other times: a port's time changed.
pub(crate) fn later_in_oranjestad(sailing: Sailing) -> Sailing {
    let on = sailing.days[2].date();
    let replacement = day_of(
        on,
        vec![port_stop(
            "Oranjestad, Aruba",
            Some(time(8, 0)),
            Some(time(21, 30)),
        )],
    );
    with_day(sailing, 2, replacement)
}

/// A check of the day that read `sailings` at 10:00 UTC, in one request.
pub(crate) fn read(of_month: u8, sailings: Vec<Sailing>) -> Check {
    Check {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: 1,
        elapsed_ms: None,
        outcome: Outcome::Read(sailings),
    }
}

/// The failure of a read that could not reach the line.
pub(crate) fn unreachable_failure() -> Failure {
    Failure {
        reason: FailureReason::Unreachable,
        detail: "Celebrity could not be reached.".to_owned(),
    }
}

/// A check of the day whose read failed, at 10:00 UTC, in one request.
pub(crate) fn failed(of_month: u8) -> Check {
    Check {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: 1,
        elapsed_ms: None,
        outcome: Outcome::Failed(unreachable_failure()),
    }
}

/// A span of two days of December 2026.
pub(crate) fn span(first: u8, last: u8) -> Span {
    Span {
        first: day(first),
        last: day(last),
    }
}

/// Records the check, which the test knows is accepted, and returns the changes it reported.
pub(crate) fn record(store: &mut MemoryStore, search: &SearchId, check: &Check) -> Vec<Change> {
    record_check(store, search, check).expect("The test's check is recorded")
}

/// A store that has recorded each check, in order, for the one search.
pub(crate) fn store_after(search: &SearchId, checks: &[Check]) -> MemoryStore {
    let mut store = MemoryStore::new();
    for check in checks {
        record(&mut store, search, check);
    }
    store
}

/// A change as a check on `of_month` reports it.
pub(crate) fn change(
    of_month: u8,
    sailing: &Sailing,
    kind: ChangeKind,
    before: Option<u32>,
    after: Option<u32>,
) -> Change {
    Change {
        day: day(of_month),
        key: sailing.key(),
        kind,
        before,
        after,
    }
}

/// The search's listing of a sailing, which the test knows is stored.
pub(crate) fn listing(store: &MemoryStore, search: &SearchId, sailing: &Sailing) -> Listing {
    store
        .search_state(search)
        .expect("The state reads")
        .listings
        .get(&sailing.key())
        .cloned()
        .expect("The search has a listing of the sailing")
}

/// Every stored version of a sailing, oldest first.
pub(crate) fn versions(store: &MemoryStore, sailing: &Sailing) -> Vec<Version> {
    store.versions(&sailing.key()).expect("The versions read")
}

/// The search's stored checks, oldest day first.
pub(crate) fn checks(store: &MemoryStore, search: &SearchId) -> Vec<CheckRecord> {
    store.checks(search).expect("The checks read")
}

/// The search's stored changes.
pub(crate) fn changes(store: &MemoryStore, search: &SearchId) -> Vec<Change> {
    store.changes(search).expect("The changes read")
}

/// Everything a store holds about one search and every test sailing, for comparing two stores.
#[derive(Debug, PartialEq)]
pub(crate) struct Digest {
    checks: Vec<CheckRecord>,
    changes: Vec<Change>,
    listings: BTreeMap<SailingKey, Listing>,
    versions: Vec<Vec<Version>>,
}

impl Digest {
    /// The listings the digest holds.
    pub(crate) fn listings(&self) -> &BTreeMap<SailingKey, Listing> {
        &self.listings
    }

    /// The versions the digest holds, one list per test sailing.
    pub(crate) fn versions(&self) -> &[Vec<Version>] {
        &self.versions
    }

    /// The changes the digest holds.
    pub(crate) fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The same digest with every version's times zeroed, for comparing two stores whose checks
    /// read the same records at different times.
    pub(crate) fn without_read_times(mut self) -> Self {
        for version in self.versions.iter_mut().flatten() {
            version.first_read = UtcSeconds(0);
            version.last_read = UtcSeconds(0);
        }
        self
    }
}

/// What the store holds about the search and every test sailing.
pub(crate) fn digest(store: &MemoryStore, search: &SearchId) -> Digest {
    Digest {
        checks: checks(store, search),
        changes: changes(store, search),
        listings: store
            .search_state(search)
            .expect("The state reads")
            .listings,
        versions: all_keys()
            .iter()
            .map(|key| store.versions(key).expect("The versions read"))
            .collect(),
    }
}
