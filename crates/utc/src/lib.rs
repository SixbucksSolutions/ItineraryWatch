//! A time as an ISO 8601 UTC string, without a time crate (E0.4-T01-S02). It is the one formatter
//! that the readers, the probe and the checks share, in place of the copy each of them held.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The string MUST be `YYYY-MM-DDTHH:MM:SSZ`, in UTC and in whole seconds**; the fraction of a
//!   second is dropped. It is a machine format, which D67's display format does not govern.
//! - **A time before 1970 MUST be written as `1970-01-01T00:00:00Z`.**

use std::time::{SystemTime, UNIX_EPOCH};

/// The time as `YYYY-MM-DDTHH:MM:SSZ` in UTC, in whole seconds. A time before 1970 is written as
/// 1970-01-01T00:00:00Z.
#[must_use]
pub fn iso8601(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_from_days(seconds / 86_400);
    let of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The proleptic Gregorian date `days` after 1970-01-01, by Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (year_of_era + era * 400 + u64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::iso8601;

    #[test]
    fn known_times_format() {
        assert_eq!(iso8601(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        // 2026-11-29T16:01:01Z, the time v0.1's Celebrity fixture was recorded, with its fraction
        // dropped.
        assert_eq!(
            iso8601(UNIX_EPOCH + Duration::from_millis(1_795_968_061_900)),
            "2026-11-29T16:01:01Z"
        );
        assert_eq!(
            iso8601(UNIX_EPOCH + Duration::from_secs(1_795_968_061)),
            "2026-11-29T16:01:01Z"
        );
        // A leap day.
        assert_eq!(
            iso8601(UNIX_EPOCH + Duration::from_secs(1_709_210_096)),
            "2024-02-29T12:34:56Z"
        );
        // The last second of a year, with its fraction dropped.
        assert_eq!(
            iso8601(UNIX_EPOCH + Duration::from_millis(1_830_297_599_999)),
            "2027-12-31T23:59:59Z"
        );
    }

    #[test]
    fn a_time_before_1970_is_the_epoch() {
        assert_eq!(
            iso8601(UNIX_EPOCH - Duration::from_secs(1)),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            iso8601(UNIX_EPOCH - Duration::from_secs(5)),
            "1970-01-01T00:00:00Z"
        );
    }
}
