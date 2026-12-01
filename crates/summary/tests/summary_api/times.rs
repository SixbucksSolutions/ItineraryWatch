//! D67's times: `h:mm` then `am` or `pm`, with no leading zero and no space, never a `T` or a
//! 24-hour clock, and the dates `YYYY-MM-DD`.

use sailing::{Day, Stop};

use crate::common::{at, day, details, port};

/// The one detail line of a port whose departure goes from not listed to `hour:minute`.
fn departure_line(hour: u8, minute: u8) -> String {
    let lines = details(
        vec![day(21, vec![port("Oranjestad", None, None)])],
        vec![day(21, vec![port("Oranjestad", None, at(hour, minute))])],
    );
    assert_eq!(lines.len(), 1, "One line for {hour}:{minute:02}: {lines:?}");
    lines.into_iter().next().expect("One line")
}

#[test]
fn the_contracts_times_are_written_in_d67s_form() {
    for (hour, minute, written) in [
        (0, 0, "12:00am"),
        (12, 0, "12:00pm"),
        (0, 5, "12:05am"),
        (1, 34, "1:34am"),
        (12, 56, "12:56pm"),
        (22, 0, "10:00pm"),
        (9, 5, "9:05am"),
        (13, 0, "1:00pm"),
        (11, 59, "11:59am"),
        (23, 59, "11:59pm"),
    ] {
        assert_eq!(
            departure_line(hour, minute),
            format!("2028-01-21: Oranjestad: departs {written}, was not listed"),
            "For {hour}:{minute:02}"
        );
    }
}

#[test]
fn every_minute_of_the_day_is_written_in_d67s_form() {
    for hour in 0..24u8 {
        for minute in [0u8, 1, 9, 10, 30, 59] {
            let twelve = match hour {
                0 => 12,
                1..=12 => hour,
                _ => hour - 12,
            };
            let suffix = if hour < 12 { "am" } else { "pm" };
            let expected = format!("{twelve}:{minute:02}{suffix}");
            let line = departure_line(hour, minute);
            assert_eq!(
                line,
                format!("2028-01-21: Oranjestad: departs {expected}, was not listed")
            );
            assert!(!line.contains('T'), "No `T` in {line:?}");
        }
    }
}

#[test]
fn times_in_a_stop_are_in_the_same_form() {
    let lines = details(
        vec![day(21, vec![port("Oranjestad", None, None)])],
        vec![
            day(21, vec![port("Oranjestad", None, None)]),
            day(
                22,
                vec![
                    crate::common::scenic("Panama Canal", at(0, 5), at(12, 56)),
                    port("Colón", at(1, 34), at(22, 0)),
                ],
            ),
        ],
    );
    assert_eq!(
        lines,
        [
            "Day added, 2028-01-22: Panama Canal (scenic cruising), starts 12:05am, ends 12:56pm; \
             Colón, arrives 1:34am, departs 10:00pm"
        ]
    );
}

#[test]
fn a_date_is_year_month_day_with_its_zeros() {
    let on = |month, of_month| sailing::Date::new(2028, month, of_month).expect("A real date");
    let before = vec![
        Day::port(
            on(2, 3),
            sailing::Port {
                name: "Nassau".to_owned(),
                arrival: at(8, 0),
                departure: at(17, 0),
            },
        ),
        Day::at_sea(on(2, 4)),
    ];
    let after = vec![
        Day::port(
            on(2, 3),
            sailing::Port {
                name: "Nassau".to_owned(),
                arrival: at(8, 0),
                departure: at(18, 0),
            },
        ),
        Day::new(on(2, 4), vec![Stop::AtSea]).expect("At sea alone"),
        Day::at_sea(on(2, 5)),
    ];
    let lines = crate::common::details_of(
        &crate::common::eclipse(before),
        &crate::common::eclipse(after),
    );
    assert_eq!(
        lines,
        [
            "2028-02-03: Nassau: departs 6:00pm, was 5:00pm",
            "Day added, 2028-02-05: At sea",
        ]
    );
}
