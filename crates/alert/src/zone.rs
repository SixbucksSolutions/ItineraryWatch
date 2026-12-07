//! A time zone from its IANA name, from a database compiled into the binary, and a check's time
//! shown in it (D67, D96 5).

use std::fmt;

use history::UtcSeconds;
use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};

/// A time zone, made from its IANA name, such as `Europe/Berlin`.
///
/// **It never reads the system's zone database**: the IANA database is compiled in (the crate's
/// docs say how), so a Lambda runtime without `/usr/share/zoneinfo` gives the same answers as the
/// laptop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    name: String,
    tz: TimeZone,
}

impl Zone {
    /// The zone an IANA name stands for. A name's case does not matter.
    ///
    /// # Errors
    ///
    /// A [`ZoneError`] for a name the compiled-in database does not hold, so that the caller can
    /// fall back to UTC by passing `None` to [`crate::render`].
    pub fn from_iana(name: &str) -> Result<Self, ZoneError> {
        let tz = jiff::tz::db()
            .get(name)
            .map_err(|_| ZoneError(name.to_owned()))?;
        let name = tz.iana_name().unwrap_or(name).to_owned();
        Ok(Self { name, tz })
    }

    /// The zone's IANA name, in the database's spelling, such as `Europe/Berlin`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// An IANA name that is not in the database. Its text is for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZoneError(String);

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The time zone {:?} is not an IANA name", self.0)
    }
}

impl std::error::Error for ZoneError {}

/// A time shown to a person (D67): `2026-12-03 11:00am CET`, the date, a space, `h:mm` and `am` or
/// `pm` with no leading zero and no space, a space, and the zone's abbreviation at that instant.
///
/// With `zone` `None` the time is UTC, labelled `UTC`: `2026-12-03 10:00am UTC`. **An abbreviation
/// is the one the database gives for the zone at that instant, so a zone with no letters of its own
/// shows its numeric offset**, such as `-03` for `America/Sao_Paulo`, and a zone's abbreviation
/// changes with its daylight time. An instant outside years 1 to 9999 is shown as its seconds since
/// the epoch, labelled, rather than failing.
#[must_use]
pub fn format_time(at: UtcSeconds, zone: Option<&Zone>) -> String {
    let Ok(timestamp) = Timestamp::from_second(at.0) else {
        return format!("{} seconds since the epoch, UTC", at.0);
    };
    let (offset, abbreviation) = match zone {
        Some(zone) => {
            let info = zone.tz.to_offset_info(timestamp);
            (info.offset(), info.abbreviation().to_owned())
        }
        None => (Offset::UTC, "UTC".to_owned()),
    };
    let local = offset.to_datetime(timestamp);
    if local.year() < 1 {
        return format!("{} seconds since the epoch, UTC", at.0);
    }
    let hour = local.hour();
    let (twelve, am_pm) = match hour {
        0 => (12, "am"),
        1..=11 => (hour, "am"),
        12 => (12, "pm"),
        _ => (hour - 12, "pm"),
    };
    format!(
        "{:04}-{:02}-{:02} {twelve}:{:02}{am_pm} {abbreviation}",
        local.year(),
        local.month(),
        local.day(),
        local.minute(),
    )
}

#[cfg(test)]
mod tests {
    use history::UtcSeconds;
    use jiff::Timestamp;

    use super::{Zone, format_time};

    /// A UTC instant from its RFC 3339 text, such as `2027-03-28T01:00:00Z`.
    fn at(text: &str) -> UtcSeconds {
        UtcSeconds(
            text.parse::<Timestamp>()
                .expect("A test instant")
                .as_second(),
        )
    }

    fn zone(name: &str) -> Zone {
        Zone::from_iana(name).expect("A known zone")
    }

    fn shown(name: &str, instant: &str) -> String {
        format_time(at(instant), Some(&zone(name)))
    }

    #[test]
    fn shows_a_time_in_the_zone_with_its_abbreviation() {
        assert_eq!(
            shown("Europe/Berlin", "2026-12-03T10:00:00Z"),
            "2026-12-03 11:00am CET"
        );
        assert_eq!(
            shown("Asia/Tokyo", "2026-12-03T10:00:00Z"),
            "2026-12-03 7:00pm JST"
        );
        // A zone west of UTC with daylight time: standard in December, daylight in July.
        assert_eq!(
            shown("America/Halifax", "2026-12-03T10:00:00Z"),
            "2026-12-03 6:00am AST"
        );
        assert_eq!(
            shown("America/Halifax", "2026-07-03T10:00:00Z"),
            "2026-07-03 7:00am ADT"
        );
        // A zone west of UTC with none: the same abbreviation and offset all year.
        assert_eq!(
            shown("America/Phoenix", "2026-12-03T10:00:00Z"),
            "2026-12-03 3:00am MST"
        );
        assert_eq!(
            shown("America/Phoenix", "2026-07-03T10:00:00Z"),
            "2026-07-03 3:00am MST"
        );
        assert_eq!(
            shown("Asia/Kolkata", "2026-12-03T10:00:00Z"),
            "2026-12-03 3:30pm IST"
        );
        assert_eq!(
            shown("Pacific/Auckland", "2026-12-03T10:00:00Z"),
            "2026-12-03 11:00pm NZDT"
        );
    }

    #[test]
    fn shows_utc_labelled_when_there_is_no_zone() {
        assert_eq!(
            format_time(at("2026-12-03T10:00:00Z"), None),
            "2026-12-03 10:00am UTC"
        );
        assert_eq!(
            format_time(at("2031-11-07T12:56:00Z"), None),
            "2031-11-07 12:56pm UTC"
        );
        assert_eq!(
            format_time(at("2029-04-27T01:34:00Z"), None),
            "2029-04-27 1:34am UTC"
        );
        assert_eq!(
            shown("UTC", "2026-12-03T10:00:00Z"),
            "2026-12-03 10:00am UTC"
        );
    }

    #[test]
    fn shows_midnight_and_noon_on_the_twelve_hour_clock_with_no_leading_zero() {
        assert_eq!(
            format_time(at("2026-12-03T00:00:00Z"), None),
            "2026-12-03 12:00am UTC"
        );
        assert_eq!(
            format_time(at("2026-12-03T00:05:00Z"), None),
            "2026-12-03 12:05am UTC"
        );
        assert_eq!(
            format_time(at("2026-12-03T12:00:00Z"), None),
            "2026-12-03 12:00pm UTC"
        );
        assert_eq!(
            format_time(at("2026-12-03T13:09:00Z"), None),
            "2026-12-03 1:09pm UTC"
        );
        assert_eq!(
            format_time(at("2026-12-03T23:59:59Z"), None),
            "2026-12-03 11:59pm UTC"
        );
        // The local date moves with the zone.
        assert_eq!(
            shown("Europe/Berlin", "2026-12-03T23:00:00Z"),
            "2026-12-04 12:00am CET"
        );
    }

    #[test]
    fn crosses_berlin_spring_forward_on_2027_03_28() {
        assert_eq!(
            shown("Europe/Berlin", "2027-03-28T00:59:59Z"),
            "2027-03-28 1:59am CET"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-03-28T01:00:00Z"),
            "2027-03-28 3:00am CEST"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-03-27T10:00:00Z"),
            "2027-03-27 11:00am CET"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-03-29T10:00:00Z"),
            "2027-03-29 12:00pm CEST"
        );
    }

    #[test]
    fn crosses_berlin_fall_back_on_2027_10_31() {
        assert_eq!(
            shown("Europe/Berlin", "2027-10-31T00:59:59Z"),
            "2027-10-31 2:59am CEST"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-10-31T01:00:00Z"),
            "2027-10-31 2:00am CET"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-10-30T10:00:00Z"),
            "2027-10-30 12:00pm CEST"
        );
        assert_eq!(
            shown("Europe/Berlin", "2027-11-01T10:00:00Z"),
            "2027-11-01 11:00am CET"
        );
    }

    #[test]
    fn crosses_sydney_daylight_time_in_the_southern_summer() {
        // Ends on 2027-04-04 at 3:00am AEDT, which becomes 2:00am AEST.
        assert_eq!(
            shown("Australia/Sydney", "2027-04-03T15:59:59Z"),
            "2027-04-04 2:59am AEDT"
        );
        assert_eq!(
            shown("Australia/Sydney", "2027-04-03T16:00:00Z"),
            "2027-04-04 2:00am AEST"
        );
        // Starts on 2027-10-03 at 2:00am AEST, which becomes 3:00am AEDT.
        assert_eq!(
            shown("Australia/Sydney", "2027-10-02T15:59:59Z"),
            "2027-10-03 1:59am AEST"
        );
        assert_eq!(
            shown("Australia/Sydney", "2027-10-02T16:00:00Z"),
            "2027-10-03 3:00am AEDT"
        );
        // December is summer there, and July is winter.
        assert_eq!(
            shown("Australia/Sydney", "2026-12-03T10:00:00Z"),
            "2026-12-03 9:00pm AEDT"
        );
        assert_eq!(
            shown("Australia/Sydney", "2027-07-03T10:00:00Z"),
            "2027-07-03 8:00pm AEST"
        );
    }

    #[test]
    fn a_zone_with_no_letters_of_its_own_shows_its_numeric_offset() {
        // The bundled database gives these zones the numeric abbreviations IANA gives them.
        assert_eq!(
            shown("America/Sao_Paulo", "2026-12-03T10:00:00Z"),
            "2026-12-03 7:00am -03"
        );
        assert_eq!(
            shown("Asia/Dubai", "2026-12-03T10:00:00Z"),
            "2026-12-03 2:00pm +04"
        );
    }

    #[test]
    fn makes_a_zone_from_an_iana_name_in_any_case_and_refuses_an_unknown_one() {
        assert_eq!(zone("Europe/Berlin").name(), "Europe/Berlin");
        assert_eq!(zone("europe/berlin").name(), "Europe/Berlin");
        for name in [
            "",
            "Europe/Atlantis",
            "Berlin",
            "CET+1",
            "../etc/passwd",
            "/usr/share/zoneinfo/UTC",
        ] {
            let error = Zone::from_iana(name).expect_err("An unknown name");
            assert!(error.to_string().starts_with("The time zone "), "{error}");
        }
    }

    #[test]
    fn shows_an_instant_outside_the_calendar_as_seconds() {
        assert_eq!(
            format_time(UtcSeconds(i64::MAX), None),
            "9223372036854775807 seconds since the epoch, UTC"
        );
        // Years before 1 are in jiff's range, and are not shown as a date either.
        let earliest = Timestamp::MIN.as_second();
        assert_eq!(
            format_time(UtcSeconds(earliest), None),
            format!("{earliest} seconds since the epoch, UTC")
        );
        assert_eq!(
            format_time(at("0001-01-01T00:00:00Z"), None),
            "0001-01-01 12:00am UTC"
        );
    }

    /// **The time zones MUST NOT depend on the system's zone database.** `jiff` reads
    /// `/usr/share/zoneinfo` and `TZDIR` only through the features named here, so the manifests
    /// MUST NOT turn one on (the rustdoc's "The system's time zone database is not used").
    #[test]
    fn the_manifests_keep_the_system_zone_database_out() {
        let workspace = include_str!("../../Cargo.toml");
        let own = include_str!("../Cargo.toml");
        let line = workspace
            .lines()
            .find(|line| line.starts_with("jiff = "))
            .expect("The workspace's jiff line");
        assert!(line.contains("default-features = false"), "{line}");
        assert!(line.contains(r#""tzdb-bundle-always""#), "{line}");
        for forbidden in [
            "tz-system",
            "tzdb-zoneinfo",
            "tzdb-concatenated",
            "tzdb-bundle-platform",
        ] {
            assert!(!line.contains(forbidden), "{line}");
        }
        let own_line = own
            .lines()
            .find(|line| line.starts_with("jiff"))
            .expect("The crate's jiff line");
        assert_eq!(own_line, "jiff.workspace = true");
    }

    /// **The database `jiff` uses is the bundled one**, whatever turned on `jiff`'s features: a
    /// feature that another crate of the build turns on, which the manifests' test cannot see,
    /// makes `jiff` prefer the system's `/usr/share/zoneinfo`, where it exists, and fails this.
    #[test]
    fn the_database_in_use_is_the_bundled_one() {
        assert_eq!(
            format!("{:?}", jiff::tz::db()),
            "TimeZoneDatabase(Bundled(available))"
        );
    }
}
