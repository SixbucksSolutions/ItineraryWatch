//! Whole-day arithmetic over [`Date`].

use sailing::Date;

/// The number of days from 1970-01-01 to `date`, negative before it (Hinnant's `days_from_civil`).
pub(crate) fn day_number(date: Date) -> i64 {
    let year = i64::from(date.year()) - i64::from(date.month() <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = (i64::from(date.month()) + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(date.day()) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The days from `first` to `last`, both counted: 1 when they are the same day. 0 when `last` is
/// before `first`, which a valid state never gives.
pub(crate) fn days_counted(first: Date, last: Date) -> u32 {
    u32::try_from(day_number(last) - day_number(first) + 1).unwrap_or(0)
}

/// The days after `first` that `last` is: 0 for the same day, and 0 when `last` is before `first`.
pub(crate) fn days_after(first: Date, last: Date) -> u32 {
    u32::try_from(day_number(last) - day_number(first)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{day_number, days_after, days_counted};
    use sailing::Date;

    fn date(text: &str) -> Date {
        text.parse().expect("A test date")
    }

    #[test]
    fn numbers_days_from_the_epoch() {
        assert_eq!(day_number(date("1970-01-01")), 0);
        assert_eq!(day_number(date("1969-12-31")), -1);
        assert_eq!(day_number(date("2000-03-01")), 11_017);
        assert_eq!(day_number(date("2026-12-03")), 20_790);
    }

    #[test]
    fn counts_both_ends_across_months_years_and_leap_days() {
        assert_eq!(days_counted(date("2026-12-03"), date("2026-12-03")), 1);
        assert_eq!(days_counted(date("2026-12-03"), date("2026-12-10")), 8);
        assert_eq!(days_counted(date("2026-12-30"), date("2027-01-02")), 4);
        assert_eq!(days_counted(date("2028-02-28"), date("2028-03-01")), 3);
        assert_eq!(days_counted(date("2027-02-28"), date("2027-03-01")), 2);
        assert_eq!(days_counted(date("2026-12-10"), date("2026-12-03")), 0);
    }

    #[test]
    fn counts_days_after() {
        assert_eq!(days_after(date("2026-12-03"), date("2026-12-10")), 7);
        assert_eq!(days_after(date("2026-12-03"), date("2026-12-03")), 0);
        assert_eq!(days_after(date("2026-12-10"), date("2026-12-03")), 0);
    }
}
