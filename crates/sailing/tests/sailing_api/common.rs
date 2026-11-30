//! Builders the test modules share, including D5's example sailing.

use sailing::{CruiseLine, Date, Day, Itinerary, Port, Sailing, ScenicCruising, Stop, TimeOfDay};

/// A real date; a bad one is a mistake in the test itself.
pub(crate) fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("The test's date is a real date")
}

/// A real time of day; a bad one is a mistake in the test itself.
pub(crate) fn time(hour: u8, minute: u8) -> TimeOfDay {
    TimeOfDay::new(hour, minute).expect("The test's time is a real time")
}

/// A port with the times given.
pub(crate) fn port(name: &str, arrival: Option<TimeOfDay>, departure: Option<TimeOfDay>) -> Port {
    Port {
        name: name.to_owned(),
        arrival,
        departure,
    }
}

/// A port stop with the times given.
pub(crate) fn port_stop(
    name: &str,
    arrival: Option<TimeOfDay>,
    departure: Option<TimeOfDay>,
) -> Stop {
    Stop::Port(port(name, arrival, departure))
}

/// A scenic cruising stop with the times given.
pub(crate) fn scenic_stop(name: &str, start: Option<TimeOfDay>, end: Option<TimeOfDay>) -> Stop {
    Stop::ScenicCruising(ScenicCruising {
        name: name.to_owned(),
        start,
        end,
    })
}

/// A day whose one stop is a port with the times given.
pub(crate) fn port_day(
    on: Date,
    name: &str,
    arrival: Option<TimeOfDay>,
    departure: Option<TimeOfDay>,
) -> Day {
    Day::port(on, port(name, arrival, departure))
}

/// A day at sea.
pub(crate) fn sea_day(on: Date) -> Day {
    Day::at_sea(on)
}

/// A day of several stops; a refused list is a mistake in the test itself.
pub(crate) fn day_of(on: Date, stops: Vec<Stop>) -> Day {
    Day::new(on, stops).expect("The test's stops make a day")
}

/// D59's example day on itinerary `AT11C026`: the Panama Canal, cruising from 06:00 to 15:00,
/// then Colón, docked from 17:00 to 21:00. The date is illustrative.
pub(crate) fn canal_day() -> Day {
    day_of(
        date(2028, 1, 23),
        vec![
            scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0))),
            port_stop("Colón, Panama", Some(time(17, 0)), Some(time(21, 0))),
        ],
    )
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

/// The port of the day at `index`, which the test knows is a day of one port.
pub(crate) fn port_of(sailing: &Sailing, index: usize) -> &Port {
    match sailing.days[index].stops() {
        [Stop::Port(port)] => port,
        stops => panic!("Day {index} is {stops:?}, and the test expected one port"),
    }
}

/// Changes the port of the day at `index`, which the test knows is a day of one port, by
/// building the day again: a day's stops cannot be changed in place.
pub(crate) fn change_port(sailing: &mut Sailing, index: usize, change: impl FnOnce(&mut Port)) {
    let mut changed = port_of(sailing, index).clone();
    change(&mut changed);
    let on = sailing.days[index].date();
    sailing.days[index] = Day::port(on, changed);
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
