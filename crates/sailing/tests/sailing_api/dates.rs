//! `Date` and `TimeOfDay`: validation, text form and order.

use sailing::{Date, TimeOfDay};

use crate::common::{date, time};

/// Proves `Date::new` accepts real dates, leap days included.
#[test]
fn date_new_accepts_real_dates() {
    let real = [
        (2028, 1, 17),
        (2028, 2, 29),
        (2000, 2, 29),
        (2027, 2, 28),
        (2028, 12, 31),
        (2028, 4, 30),
        (2028, 1, 1),
    ];
    for (year, month, day) in real {
        assert!(
            Date::new(year, month, day).is_some(),
            "{year}-{month}-{day} MUST be accepted"
        );
    }
}

/// Proves `Date::new` refuses dates that are not real.
#[test]
fn date_new_refuses_bad_dates() {
    let bad = [
        (2027, 2, 29),
        (1900, 2, 29),
        (2028, 2, 30),
        (2028, 13, 1),
        (2028, 0, 10),
        (2028, 1, 0),
        (2028, 1, 32),
        (2028, 4, 31),
        (2028, 6, 31),
    ];
    for (year, month, day) in bad {
        assert_eq!(
            Date::new(year, month, day),
            None,
            "{year}-{month}-{day} MUST be refused"
        );
    }
}

/// Proves a date reads back the year, month and day it was built from.
#[test]
fn a_date_reads_back_its_parts() {
    let built = date(2028, 1, 17);
    assert_eq!(built.year(), 2028);
    assert_eq!(built.month(), 1);
    assert_eq!(built.day(), 17);
}

/// Proves a date's text is `YYYY-MM-DD` with two-digit month and day.
#[test]
fn a_date_displays_as_year_month_day() {
    assert_eq!(date(2028, 1, 17).to_string(), "2028-01-17");
    assert_eq!(date(2028, 12, 5).to_string(), "2028-12-05");
}

/// Proves a date's text parses back to the same date.
#[test]
fn a_date_round_trips_through_its_text() {
    for built in [
        date(2028, 1, 17),
        date(2028, 2, 29),
        date(2027, 12, 31),
        date(2030, 7, 4),
    ] {
        assert_eq!(built.to_string().parse::<Date>(), Ok(built));
    }
}

/// Proves `Date`'s `FromStr` refuses text that is not exactly `YYYY-MM-DD`.
#[test]
fn a_date_refuses_text_in_any_other_form() {
    let bad = [
        "2028-1-17",
        "2028-01-7",
        "2028-01-17x",
        " 2028-01-17",
        "2028-01-17 ",
        "2028/01/17",
        "28-01-17",
        "+028-01-17",
        "2028-01",
        "20280117",
        "",
        "2027-02-29",
        "2028-13-01",
        "2028-00-10",
        "2028-01-00",
    ];
    for text in bad {
        assert!(text.parse::<Date>().is_err(), "{text:?} MUST be refused");
    }
}

/// Proves a refused date's error has a sentence for a person.
#[test]
fn a_date_parse_error_has_text() {
    let error = "2028-1-17"
        .parse::<Date>()
        .expect_err("A short month MUST be refused");
    assert_ne!(error.to_string(), "");
}

/// Proves dates order chronologically: by year, then month, then day.
#[test]
fn dates_order_chronologically() {
    assert!(date(2027, 12, 31) < date(2028, 1, 1));
    assert!(date(2028, 1, 31) < date(2028, 2, 1));
    assert!(date(2028, 2, 28) < date(2028, 2, 29));
    assert!(date(2028, 3, 1) > date(2028, 2, 29));
    let mut dates = vec![
        date(2028, 3, 1),
        date(2027, 12, 31),
        date(2028, 1, 17),
        date(2028, 1, 9),
    ];
    dates.sort();
    assert_eq!(
        dates,
        vec![
            date(2027, 12, 31),
            date(2028, 1, 9),
            date(2028, 1, 17),
            date(2028, 3, 1),
        ]
    );
}

/// Proves `TimeOfDay::new` accepts the day's first and last minutes and refuses what is past them.
#[test]
fn time_new_accepts_real_times_and_refuses_bad_ones() {
    for (hour, minute) in [(0, 0), (8, 0), (16, 0), (23, 0), (23, 59), (12, 30)] {
        assert!(
            TimeOfDay::new(hour, minute).is_some(),
            "{hour}:{minute} MUST be accepted"
        );
    }
    for (hour, minute) in [(24, 0), (24, 30), (0, 60), (23, 60), (255, 255)] {
        assert_eq!(
            TimeOfDay::new(hour, minute),
            None,
            "{hour}:{minute} MUST be refused"
        );
    }
}

/// Proves a time reads back the hour and minute it was built from.
#[test]
fn a_time_reads_back_its_parts() {
    let built = time(16, 5);
    assert_eq!(built.hour(), 16);
    assert_eq!(built.minute(), 5);
}

/// Proves a time's text is 24-hour `HH:MM` with two digits each.
#[test]
fn a_time_displays_as_two_digit_hour_and_minute() {
    assert_eq!(time(8, 0).to_string(), "08:00");
    assert_eq!(time(23, 0).to_string(), "23:00");
    assert_eq!(time(0, 5).to_string(), "00:05");
    assert_eq!(time(16, 30).to_string(), "16:30");
}

/// Proves a time's text parses back to the same time.
#[test]
fn a_time_round_trips_through_its_text() {
    for built in [time(0, 0), time(8, 0), time(16, 45), time(23, 59)] {
        assert_eq!(built.to_string().parse::<TimeOfDay>(), Ok(built));
    }
}

/// Proves `TimeOfDay`'s `FromStr` refuses text that is not exactly `HH:MM`.
#[test]
fn a_time_refuses_text_in_any_other_form() {
    let bad = [
        "8:00", "08:00:00", "+8:00", "08:0", "0800", " 08:00", "08:00 ", "24:00", "08:60", "",
        "8:00 am", "ab:cd",
    ];
    for text in bad {
        assert!(
            text.parse::<TimeOfDay>().is_err(),
            "{text:?} MUST be refused"
        );
    }
}

/// Proves a refused time's error has a sentence for a person.
#[test]
fn a_time_parse_error_has_text() {
    let error = "8:00"
        .parse::<TimeOfDay>()
        .expect_err("A one-digit hour MUST be refused");
    assert_ne!(error.to_string(), "");
}

/// Proves times order chronologically: by hour, then minute.
#[test]
fn times_order_chronologically() {
    assert!(time(8, 0) < time(8, 1));
    assert!(time(8, 59) < time(9, 0));
    assert!(time(9, 0) < time(23, 0));
    assert!(time(0, 0) < time(0, 1));
    let mut times = vec![time(23, 0), time(8, 30), time(8, 0), time(16, 0)];
    times.sort();
    assert_eq!(
        times,
        vec![time(8, 0), time(8, 30), time(16, 0), time(23, 0)]
    );
}
