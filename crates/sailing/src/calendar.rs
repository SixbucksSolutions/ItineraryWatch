//! A sailing's calendar date and a port's local time of day: this crate's own small types, so that
//! no date and time crate is needed.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A calendar date, Gregorian, validated: year 1 to 9999, month 1 to 12, and a day within the
/// month, with leap years.
///
/// It orders chronologically. It is written, read and serialised as `YYYY-MM-DD`, exactly: a
/// four-digit year, and a two-digit month and day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date {
    // The field order is the chronological order, which the derived `Ord` relies on.
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// The date, or `None` when it is not a real date or its year is outside 1 to 9999.
    #[must_use]
    pub const fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year < 1 || year > 9999 || month < 1 || month > 12 {
            return None;
        }
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// The year, 1 to 9999.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The month, 1 to 12.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// The date `days` days later, Gregorian, with leap years, or `None` when it falls after year
    /// 9999. Adding 0 gives the same date.
    #[must_use]
    pub fn add_days(self, days: u16) -> Option<Self> {
        let (mut year, mut month) = (self.year, self.month);
        let mut day = u32::from(self.day) + u32::from(days);
        loop {
            let in_month = u32::from(days_in_month(year, month));
            if day <= in_month {
                break;
            }
            day -= in_month;
            if month == 12 {
                (year, month) = (year + 1, 1);
            } else {
                month += 1;
            }
            if year > 9999 {
                return None;
            }
        }
        Self::new(year, month, u8::try_from(day).ok()?)
    }
}

/// Whether `year` is a Gregorian leap year.
const fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

/// The number of days in `month` of `year`; `month` MUST be 1 to 12.
const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl FromStr for Date {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let not_a_date = || ParseError(format!("The date {text:?} is not written YYYY-MM-DD"));
        let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] = *text.as_bytes() else {
            return Err(not_a_date());
        };
        let (Some(century), Some(year_of_century), Some(month), Some(day)) = (
            two_digits(y1, y2),
            two_digits(y3, y4),
            two_digits(m1, m2),
            two_digits(d1, d2),
        ) else {
            return Err(not_a_date());
        };
        let year = u16::from(century) * 100 + u16::from(year_of_century);
        Self::new(year, month, day)
            .ok_or_else(|| ParseError(format!("The date {text:?} is not a real date")))
    }
}

impl TryFrom<String> for Date {
    type Error = ParseError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Date> for String {
    fn from(date: Date) -> Self {
        date.to_string()
    }
}

/// A local time of day, as the cruise line lists it, with no time zone: hour 0 to 23 and minute 0
/// to 59.
///
/// It orders chronologically. It is written, read and serialised as `HH:MM`, exactly: 24-hour,
/// with two digits each, such as `08:00` and `23:00`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TimeOfDay {
    // The field order is the chronological order, which the derived `Ord` relies on.
    hour: u8,
    minute: u8,
}

impl TimeOfDay {
    /// The time, or `None` when the hour is over 23 or the minute over 59.
    #[must_use]
    pub const fn new(hour: u8, minute: u8) -> Option<Self> {
        if hour > 23 || minute > 59 {
            return None;
        }
        Some(Self { hour, minute })
    }

    /// The hour, 0 to 23.
    #[must_use]
    pub const fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, 0 to 59.
    #[must_use]
    pub const fn minute(self) -> u8 {
        self.minute
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)
    }
}

impl FromStr for TimeOfDay {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let not_a_time = || ParseError(format!("The time {text:?} is not written HH:MM"));
        let [h1, h2, b':', m1, m2] = *text.as_bytes() else {
            return Err(not_a_time());
        };
        let (Some(hour), Some(minute)) = (two_digits(h1, h2), two_digits(m1, m2)) else {
            return Err(not_a_time());
        };
        Self::new(hour, minute)
            .ok_or_else(|| ParseError(format!("The time {text:?} is not a real time of day")))
    }
}

impl TryFrom<String> for TimeOfDay {
    type Error = ParseError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<TimeOfDay> for String {
    fn from(time: TimeOfDay) -> Self {
        time.to_string()
    }
}

/// The number, 0 to 99, that two ASCII decimal digits spell, or `None` when either byte is not
/// one. A sign, a space and a non-ASCII digit are all refused.
fn two_digits(tens: u8, units: u8) -> Option<u8> {
    let digit = |byte: u8| byte.is_ascii_digit().then(|| byte - b'0');
    Some(digit(tens)? * 10 + digit(units)?)
}

/// Why a [`Date`] or a [`TimeOfDay`] did not parse. Its text is for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::{Date, TimeOfDay};

    fn date(text: &str) -> Option<Date> {
        text.parse().ok()
    }

    fn time(text: &str) -> Option<TimeOfDay> {
        text.parse().ok()
    }

    #[test]
    fn a_date_reads_and_writes_as_yyyy_mm_dd() {
        let parsed = date("2028-01-17").expect("A real date");
        assert_eq!((parsed.year(), parsed.month(), parsed.day()), (2028, 1, 17));
        assert_eq!(parsed.to_string(), "2028-01-17");
        assert_eq!(
            Date::new(1, 2, 3).map(|d| d.to_string()).as_deref(),
            Some("0001-02-03")
        );
        assert_eq!(
            date("9999-12-31").map(|d| d.to_string()).as_deref(),
            Some("9999-12-31")
        );
    }

    #[test]
    fn leap_years_are_gregorian() {
        assert!(date("2028-02-29").is_some());
        assert!(date("2000-02-29").is_some());
        assert!(date("2027-02-29").is_none());
        assert!(date("1900-02-29").is_none());
        assert!(date("2100-02-29").is_none());
        assert!(date("2027-02-28").is_some());
    }

    #[test]
    fn a_date_outside_its_month_or_year_range_is_refused() {
        for text in [
            "0000-01-01",
            "2028-00-01",
            "2028-13-01",
            "2028-01-00",
            "2028-01-32",
            "2028-04-31",
            "2028-06-31",
            "2028-09-31",
            "2028-11-31",
        ] {
            assert!(date(text).is_none(), "{text} MUST NOT parse");
        }
        assert!(date("2028-12-31").is_some());
        assert_eq!(Date::new(0, 1, 1), None);
        assert_eq!(Date::new(10_000, 1, 1), None);
    }

    #[test]
    fn a_date_in_any_other_form_is_refused() {
        for text in [
            "",
            "2028-1-17",
            "2028-01-7",
            "28-01-17",
            "02028-01-17",
            "+2028-01-17",
            "-2028-01-17",
            "2028/01/17",
            "2028-01-17 ",
            " 2028-01-17",
            "2028-01-17T00:00",
            "2028-01-+7",
            "2028-0a-17",
            "2028\u{2013}01-17",
            "2028-01-1\u{0667}",
            "20280117",
        ] {
            assert!(date(text).is_none(), "{text:?} MUST NOT parse");
        }
    }

    #[test]
    fn dates_order_chronologically() {
        let order = [
            "2027-12-31",
            "2028-01-01",
            "2028-01-17",
            "2028-02-01",
            "2029-01-01",
        ];
        let dates: Vec<Date> = order.iter().filter_map(|text| date(text)).collect();
        assert_eq!(dates.len(), order.len());
        assert!(dates.is_sorted_by(|a, b| a < b));
    }

    fn later(text: &str, days: u16) -> Option<String> {
        date(text)
            .expect("A real date")
            .add_days(days)
            .map(|later| later.to_string())
    }

    #[test]
    fn adding_days_crosses_month_and_year_ends() {
        for (from, days, to) in [
            ("2028-01-17", 0, "2028-01-17"),
            ("2028-01-17", 12, "2028-01-29"),
            ("2028-01-31", 1, "2028-02-01"),
            ("2028-04-30", 1, "2028-05-01"),
            ("2028-06-30", 1, "2028-07-01"),
            ("2028-12-31", 1, "2029-01-01"),
            ("2027-12-25", 10, "2028-01-04"),
            ("2028-01-01", 365, "2028-12-31"),
            ("2028-01-01", 366, "2029-01-01"),
            ("2028-01-31", 31, "2028-03-02"),
            ("0001-01-01", u16::MAX, "0180-06-06"),
            ("2028-01-17", u16::MAX, "2207-06-23"),
            ("9999-12-30", 1, "9999-12-31"),
        ] {
            assert_eq!(later(from, days).as_deref(), Some(to), "{from} + {days}");
        }
    }

    #[test]
    fn adding_days_keeps_gregorian_leap_years() {
        for (from, days, to) in [
            ("2028-02-28", 1, "2028-02-29"),
            ("2028-02-28", 2, "2028-03-01"),
            ("2028-02-29", 1, "2028-03-01"),
            ("2027-02-28", 1, "2027-03-01"),
            ("2000-02-28", 1, "2000-02-29"),
            ("1900-02-28", 1, "1900-03-01"),
            ("2100-02-28", 1, "2100-03-01"),
            ("2027-02-01", 28, "2027-03-01"),
            ("2028-02-01", 28, "2028-02-29"),
        ] {
            assert_eq!(later(from, days).as_deref(), Some(to), "{from} + {days}");
        }
    }

    #[test]
    fn adding_days_past_year_9999_is_none() {
        assert_eq!(later("9999-12-31", 1), None);
        assert_eq!(later("9999-12-31", 0).as_deref(), Some("9999-12-31"));
        assert_eq!(later("9900-01-01", u16::MAX), None);
    }

    #[test]
    fn a_time_reads_and_writes_as_hh_mm() {
        let parsed = time("08:05").expect("A real time");
        assert_eq!((parsed.hour(), parsed.minute()), (8, 5));
        assert_eq!(parsed.to_string(), "08:05");
        assert_eq!(
            time("00:00").map(|t| t.to_string()).as_deref(),
            Some("00:00")
        );
        assert_eq!(
            time("23:59").map(|t| t.to_string()).as_deref(),
            Some("23:59")
        );
        assert!(TimeOfDay::new(8, 0) < TimeOfDay::new(23, 0));
    }

    #[test]
    fn a_time_out_of_range_or_in_another_form_is_refused() {
        for text in [
            "24:00",
            "23:60",
            "8:00",
            "08:0",
            "08:00:00",
            "+8:00",
            "-1:00",
            "08.00",
            "0800",
            "",
            " 08:00",
            "08:00 ",
            "8:00 am",
            "\u{0660}8:00",
        ] {
            assert!(time(text).is_none(), "{text:?} MUST NOT parse");
        }
        assert_eq!(TimeOfDay::new(24, 0), None);
        assert_eq!(TimeOfDay::new(0, 60), None);
    }

    #[test]
    fn a_parse_error_names_what_was_wrong() {
        let error = "2027-02-29".parse::<Date>().expect_err("Not a leap year");
        assert_eq!(
            error.to_string(),
            "The date \"2027-02-29\" is not a real date"
        );
        let error = "8:00".parse::<TimeOfDay>().expect_err("One hour digit");
        assert_eq!(error.to_string(), "The time \"8:00\" is not written HH:MM");
    }
}
