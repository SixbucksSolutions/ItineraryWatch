//! Builders the test modules share: searches, days, sailings, versions, listings, changes and
//! checks.

use history::{
    Change, ChangeKind, Check, CheckRecord, CheckResult, Listing, Outcome, SearchId, Span,
    UtcSeconds, Version,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
    ScenicCruising, Stop, TimeOfDay,
};

/// A search's id; a bad one is a mistake in the test itself.
pub(crate) fn search(text: &str) -> SearchId {
    SearchId::new(text).expect("The test's search id is a real id")
}

/// A date; a bad one is a mistake in the test itself.
pub(crate) fn date(year: u16, month: u8, of_month: u8) -> Date {
    Date::new(year, month, of_month).expect("The test's date is a real date")
}

/// A day of December 2026: the UTC day a check is for.
pub(crate) fn day(of_month: u8) -> Date {
    date(2026, 12, of_month)
}

/// A date in January 2028, where every test sailing departs or calls.
pub(crate) fn january(of_month: u8) -> Date {
    date(2028, 1, of_month)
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

/// A Celebrity sailing of `ship` departing on a day of January 2028, with a port with times, a
/// day of scenic cruising, a day at sea and a port with no times.
pub(crate) fn sailing(ship: &str, departs: u8) -> Sailing {
    let on = |offset: u8| january(departs + offset);
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: ship.to_owned(),
        departure: january(departs),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![
            Day::new(
                on(0),
                vec![Stop::Port(Port {
                    name: "Fort Lauderdale, Florida".to_owned(),
                    arrival: None,
                    departure: Some(time(16, 0)),
                })],
            )
            .expect("The test's stops make a day"),
            Day::new(
                on(1),
                vec![Stop::ScenicCruising(ScenicCruising {
                    name: "Sailing the Windward Passage".to_owned(),
                    start: Some(time(9, 30)),
                    end: None,
                })],
            )
            .expect("The test's stops make a day"),
            Day::at_sea(on(2)),
            Day::new(
                on(3),
                vec![Stop::Port(Port {
                    name: "Oranjestad, Aruba".to_owned(),
                    arrival: Some(time(8, 0)),
                    departure: Some(time(23, 0)),
                })],
            )
            .expect("The test's stops make a day"),
        ],
    }
}

/// The sailing with its last day's port given other times: a port's time changed.
pub(crate) fn later_in_oranjestad(mut sailing: Sailing) -> Sailing {
    let on = sailing.days[3].date();
    sailing.days[3] = Day::new(
        on,
        vec![Stop::Port(Port {
            name: "Oranjestad, Aruba".to_owned(),
            arrival: Some(time(8, 0)),
            departure: Some(time(21, 30)),
        })],
    )
    .expect("The test's stops make a day");
    sailing
}

/// The sailing with a title of `length` characters, for a record that is large to store.
pub(crate) fn with_long_title(mut sailing: Sailing, length: usize, filler: char) -> Sailing {
    sailing.itinerary.title = std::iter::repeat_n(filler, length).collect();
    sailing
}

/// The key of a Celebrity sailing of `ship` departing on a day of January 2028.
pub(crate) fn key(ship: &str, departs: u8) -> SailingKey {
    SailingKey {
        cruise_line: CruiseLine::Celebrity,
        ship: ship.to_owned(),
        departure: january(departs),
    }
}

/// A version of the sailing: first read at 10:00 UTC on 2026-12-01, last read on `last`.
pub(crate) fn version(sailing: &Sailing, number: u32, last: u8) -> Version {
    Version {
        number,
        sailing: sailing.clone(),
        first_read: ten_am(1),
        last_read: ten_am(last),
    }
}

/// A span of days of December 2026.
pub(crate) fn span(first: u8, last: u8) -> Span {
    Span {
        first: day(first),
        last: day(last),
    }
}

/// A change as a check on `of_month` reports it.
pub(crate) fn change(
    of_month: u8,
    key: &SailingKey,
    kind: ChangeKind,
    before: Option<u32>,
    after: Option<u32>,
) -> Change {
    Change {
        day: day(of_month),
        key: key.clone(),
        kind,
        before,
        after,
    }
}

/// A listing of the sailing that has `spans`, which it last listed in `listed`.
pub(crate) fn listing(
    key: &SailingKey,
    version_seen: u32,
    spans: Vec<Span>,
    listed: bool,
    last_change: Option<Change>,
) -> Listing {
    Listing {
        key: key.clone(),
        version_seen,
        spans,
        listed,
        last_change,
    }
}

/// The stored check of a read that listed `sailings` sailings, at 10:00 UTC on its day.
pub(crate) fn read_record(of_month: u8, sailings: u32) -> CheckRecord {
    CheckRecord {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: 2,
        elapsed_ms: None,
        result: CheckResult::Read { sailings },
    }
}

/// The stored check of a read that failed with `reason`, at 10:00 UTC on its day.
pub(crate) fn failed_record(of_month: u8, reason: FailureReason, detail: &str) -> CheckRecord {
    CheckRecord {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: 1,
        elapsed_ms: None,
        result: CheckResult::Failed(Failure {
            reason,
            detail: detail.to_owned(),
        }),
    }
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

/// A check of the day whose read failed, at 10:00 UTC, in one request.
pub(crate) fn failed(of_month: u8) -> Check {
    Check {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: 1,
        elapsed_ms: None,
        outcome: Outcome::Failed(Failure {
            reason: FailureReason::Unreachable,
            detail: "Celebrity could not be reached.".to_owned(),
        }),
    }
}
