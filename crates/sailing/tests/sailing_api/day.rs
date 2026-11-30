//! A day's stops (D59): built through `Day::new` and its two constructors, checked, and compared.

use sailing::{Day, DayError, Stop};

use crate::common::{canal_day, date, day_of, port, port_stop, scenic_stop, time};

/// The scenic cruising stop of D59's canal day.
fn canal() -> Stop {
    scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0)))
}

/// The port stop of D59's canal day.
fn colon() -> Stop {
    port_stop("Colón, Panama", Some(time(17, 0)), Some(time(21, 0)))
}

/// Proves a day of scenic cruising then a port is built with its date and its stops in that order.
#[test]
fn a_several_stop_day_keeps_its_date_and_its_stops_in_order() {
    let day =
        Day::new(date(2028, 1, 23), vec![canal(), colon()]).expect("The two stops make a day");
    assert_eq!(day.date(), date(2028, 1, 23));
    assert_eq!(day.stops(), [canal(), colon()]);
}

/// Proves two separately built several-stop days with the same stops are equal (D10).
#[test]
fn two_separately_built_several_stop_days_are_equal() {
    assert_eq!(canal_day(), canal_day());
    let day = canal_day();
    assert_eq!(day.clone(), day);
}

/// Proves `Day::new` refuses an empty list of stops.
#[test]
fn day_new_refuses_an_empty_list() {
    assert_eq!(
        Day::new(date(2028, 1, 23), Vec::new()),
        Err(DayError::NoStops)
    );
}

/// Proves `Day::new` refuses a day at sea beside a port, before it or after it.
#[test]
fn day_new_refuses_at_sea_with_a_port() {
    for stops in [vec![Stop::AtSea, colon()], vec![colon(), Stop::AtSea]] {
        assert_eq!(
            Day::new(date(2028, 1, 23), stops.clone()),
            Err(DayError::AtSeaNotAlone),
            "{stops:?} MUST be refused"
        );
    }
}

/// Proves `Day::new` refuses a day at sea beside scenic cruising.
#[test]
fn day_new_refuses_at_sea_with_scenic_cruising() {
    assert_eq!(
        Day::new(date(2028, 1, 23), vec![canal(), Stop::AtSea]),
        Err(DayError::AtSeaNotAlone)
    );
}

/// Proves `Day::new` refuses two days at sea in one day.
#[test]
fn day_new_refuses_two_at_sea() {
    assert_eq!(
        Day::new(date(2028, 1, 23), vec![Stop::AtSea, Stop::AtSea]),
        Err(DayError::AtSeaNotAlone)
    );
}

/// Proves `Day::new` with a day at sea alone builds the same day as `Day::at_sea`.
#[test]
fn day_new_with_at_sea_alone_equals_day_at_sea() {
    let on = date(2028, 1, 18);
    assert_eq!(Day::new(on, vec![Stop::AtSea]), Ok(Day::at_sea(on)));
    assert_eq!(Day::at_sea(on).stops(), [Stop::AtSea]);
}

/// Proves `Day::new` with one port builds the same day as `Day::port`.
#[test]
fn day_new_with_one_port_equals_day_port() {
    let on = date(2028, 1, 20);
    let oranjestad = port("Oranjestad, Aruba", Some(time(8, 0)), Some(time(23, 0)));
    assert_eq!(
        Day::new(on, vec![Stop::Port(oranjestad.clone())]),
        Ok(Day::port(on, oranjestad.clone()))
    );
    assert_eq!(
        Day::port(on, oranjestad.clone()).stops(),
        [Stop::Port(oranjestad)]
    );
}

/// Proves scenic cruising alone, or two ports, make a day: only a day at sea MUST be alone.
#[test]
fn day_new_accepts_scenic_cruising_alone_and_two_ports() {
    let on = date(2028, 1, 23);
    assert!(Day::new(on, vec![canal()]).is_ok());
    let two_ports = vec![colon(), port_stop("Cristóbal, Panama", None, None)];
    assert_eq!(
        Day::new(on, two_ports.clone()).map(|day| day.stops().to_vec()),
        Ok(two_ports)
    );
}

/// Proves reordered stops make two days unequal (D59).
#[test]
fn reordered_stops_make_days_unequal() {
    let reordered = day_of(date(2028, 1, 23), vec![colon(), canal()]);
    assert_ne!(reordered, canal_day());
}

/// Proves a removed stop makes two days unequal (D59).
#[test]
fn a_removed_stop_makes_days_unequal() {
    let removed = day_of(date(2028, 1, 23), vec![canal()]);
    assert_ne!(removed, canal_day());
}

/// Proves an added stop makes two days unequal (D59).
#[test]
fn an_added_stop_makes_days_unequal() {
    let added = day_of(
        date(2028, 1, 23),
        vec![canal(), colon(), scenic_stop("Gatun Lake", None, None)],
    );
    assert_ne!(added, canal_day());
}

/// Proves a changed scenic cruising time, or one that becomes absent, makes two days unequal.
#[test]
fn a_changed_scenic_cruising_time_makes_days_unequal() {
    for changed in [
        scenic_stop("Panama Canal", Some(time(7, 0)), Some(time(15, 0))),
        scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(16, 0))),
        scenic_stop("Panama Canal", None, Some(time(15, 0))),
        scenic_stop("Panama Canal", Some(time(6, 0)), None),
        scenic_stop("Gatun Lake", Some(time(6, 0)), Some(time(15, 0))),
    ] {
        let day = day_of(date(2028, 1, 23), vec![changed.clone(), colon()]);
        assert_ne!(day, canal_day(), "{changed:?} MUST make the day unequal");
    }
}

/// Proves scenic cruising and a port with the same name and times are different stops.
#[test]
fn scenic_cruising_is_not_a_port_of_the_same_name_and_times() {
    assert_ne!(
        scenic_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0))),
        port_stop("Panama Canal", Some(time(6, 0)), Some(time(15, 0)))
    );
}

/// Proves a changed date makes two days with the same stops unequal.
#[test]
fn a_changed_date_makes_days_unequal() {
    let moved = day_of(date(2028, 1, 24), canal_day().stops().to_vec());
    assert_ne!(moved, canal_day());
}

/// Proves days order by their date first, whatever their stops.
#[test]
fn days_order_by_date_first() {
    assert!(Day::at_sea(date(2028, 1, 22)) < canal_day());
    assert!(canal_day() < Day::at_sea(date(2028, 1, 24)));
}

/// Proves each `DayError` has its own text for a person, starting with a capital, and is an error.
#[test]
fn a_day_error_has_a_text_for_a_person() {
    let texts: Vec<String> = [DayError::NoStops, DayError::AtSeaNotAlone]
        .iter()
        .map(ToString::to_string)
        .collect();
    for text in &texts {
        assert!(
            text.starts_with(|first: char| first.is_ascii_uppercase()),
            "{text:?} MUST start with a capital"
        );
    }
    assert_ne!(texts[0], texts[1]);
    let error: Box<dyn std::error::Error> = Box::new(DayError::NoStops);
    assert_eq!(error.to_string(), texts[0]);
}
