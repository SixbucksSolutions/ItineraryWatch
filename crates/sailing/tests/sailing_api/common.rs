//! Builders the test modules share, including D5's example sailing.

use sailing::{CruiseLine, Date, Day, Itinerary, Port, Sailing, Stop, TimeOfDay};

/// A real date; a bad one is a mistake in the test itself.
pub(crate) fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("The test's date is a real date")
}

/// A real time of day; a bad one is a mistake in the test itself.
pub(crate) fn time(hour: u8, minute: u8) -> TimeOfDay {
    TimeOfDay::new(hour, minute).expect("The test's time is a real time")
}

/// A port day with the times given.
pub(crate) fn port_day(
    on: Date,
    name: &str,
    arrival: Option<TimeOfDay>,
    departure: Option<TimeOfDay>,
) -> Day {
    Day {
        date: on,
        stop: Stop::Port(Port {
            name: name.to_owned(),
            arrival,
            departure,
        }),
    }
}

/// A day at sea.
pub(crate) fn sea_day(on: Date) -> Day {
    Day {
        date: on,
        stop: Stop::AtSea,
    }
}

/// A sailing with the given key and no days.
pub(crate) fn bare(cruise_line: CruiseLine, ship: &str, departure: Date) -> Sailing {
    Sailing {
        cruise_line,
        ship: ship.to_owned(),
        departure,
        itinerary: Itinerary {
            code: "CODE".to_owned(),
            title: "A title".to_owned(),
        },
        days: Vec::new(),
    }
}

/// The port of the day at `index`, which the test knows is a port day.
pub(crate) fn port_of(sailing: &mut Sailing, index: usize) -> &mut Port {
    match &mut sailing.days[index].stop {
        Stop::Port(port) => port,
        Stop::AtSea => panic!("Day {index} is a day at sea, and the test expected a port"),
    }
}

/// D5's example: Celebrity Eclipse's 12-night Ultimate Southern Caribbean, departing Fort
/// Lauderdale on 2028-01-17 and back on 2028-01-29, 13 days.
///
/// Only Fort Lauderdale's two times and Oranjestad's "Docked from 8:00 am - 11:00 pm" come from
/// D5. Every other port's times are illustrative, not Celebrity's.
pub(crate) fn eclipse() -> Sailing {
    let january = |day| date(2028, 1, day);
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: "Celebrity Eclipse".to_owned(),
        departure: january(17),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![
            port_day(
                january(17),
                "Fort Lauderdale, Florida",
                None,
                Some(time(16, 0)),
            ),
            sea_day(january(18)),
            sea_day(january(19)),
            port_day(
                january(20),
                "Oranjestad, Aruba",
                Some(time(8, 0)),
                Some(time(23, 0)),
            ),
            // The times from here to St. John's are illustrative, not Celebrity's.
            port_day(
                january(21),
                "Willemstad, Curaçao",
                Some(time(8, 0)),
                Some(time(18, 0)),
            ),
            port_day(
                january(22),
                "Kralendijk, Bonaire",
                Some(time(7, 0)),
                Some(time(17, 0)),
            ),
            sea_day(january(23)),
            port_day(
                january(24),
                "Philipsburg, St. Maarten",
                Some(time(8, 0)),
                Some(time(17, 0)),
            ),
            port_day(
                january(25),
                "Castries, St. Lucia",
                Some(time(8, 0)),
                Some(time(18, 0)),
            ),
            port_day(
                january(26),
                "St. John's, Antigua",
                Some(time(9, 0)),
                Some(time(17, 0)),
            ),
            sea_day(january(27)),
            sea_day(january(28)),
            port_day(
                january(29),
                "Fort Lauderdale, Florida",
                Some(time(7, 0)),
                None,
            ),
        ],
    }
}
