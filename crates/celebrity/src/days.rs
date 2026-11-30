//! A Celebrity sailing's days, read into the common record's [`Day`]s (D5, D59).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The days MUST be the sailing's own `sailings[].itinerary.days`**, never `masterSailing`'s,
//!   since the site says a sailing's ports and times may vary by sail date
//!   (`docs/research/celebrity-days.md`).
//! - **The days MUST be numbered 1, 2, 3 … in list order**, with no gap and no repeat, and day `n`
//!   falls on the sailing's `startDate` plus `n - 1` days. A day's `type` MUST be `PORT`,
//!   `CRUISING` or `MULTI_PORT`, and its `ports` MUST NOT be empty.
//! - **Each `ports[]` entry is one stop, in Celebrity's order.** `CRUISING` at the placeholder port
//!   `ASE` is a day at sea, which MUST be the only entry of a `CRUISING` day with both times null,
//!   and `ASE` MUST NOT become a port. `EMBARK`, `DOCKED`, `TENDERED` and `DEBARK` are a port.
//!   `CRUISING` at any other port, such as `PTY` "Panama Canal (Cruising)", is scenic cruising,
//!   from its arrival time to its departure time.
//! - **A day's entries MUST match its `type`**: a `PORT` day holds exactly one port, a `CRUISING`
//!   day exactly one day at sea or one scenic cruising, and a `MULTI_PORT` day two or more ports
//!   and scenic cruisings, none of them at sea.
//! - **A stop's name is the port's `name`, then `", "` and its `region` when the region is a
//!   non-empty string**, such as "Oranjestad, Aruba"; the name alone when the region is null. The
//!   name MUST NOT be empty.
//! - **A time MUST be `HH:MM:SS` with seconds `00`, read as `HH:MM`, or null, read as absent.**
//! - **Anything else MUST fail the read as `unexpected_shape`**, never be guessed at or skipped.

use sailing::{Date, Day, Port, ScenicCruising, Stop, TimeOfDay};
use serde_json::Value;

use crate::search::shorten;

/// The placeholder port Celebrity lists on a day at sea, named "Cruising".
const AT_SEA: &str = "ASE";

/// The days of the sailing `sailing_id` that departs on `departure`, from its `itinerary.days`.
///
/// # Errors
///
/// A sentence on the first day that is not as described in the module's rules.
pub(crate) fn read_days(
    sailing_id: &str,
    departure: Date,
    days: &[Value],
) -> Result<Vec<Day>, String> {
    let sailing_id = shorten(sailing_id, 40);
    if days.is_empty() {
        return Err(format!("Sailing {sailing_id} lists no days."));
    }
    days.iter()
        .enumerate()
        .map(|(index, day)| {
            let number = index + 1;
            read_day(departure, number, day)
                .map_err(|what| format!("Day {number} of sailing {sailing_id} {what}."))
        })
        .collect()
}

/// The day listed `number`th, from 1, or what about it is not as described, as the end of a
/// sentence without its full stop.
fn read_day(departure: Date, number: usize, day: &Value) -> Result<Day, String> {
    match day.get("number").and_then(Value::as_u64) {
        Some(listed) if listed == number as u64 => {}
        Some(listed) => return Err(format!("is numbered {listed}")),
        None => return Err("has no whole `number`".to_owned()),
    }
    let kind = day
        .get("type")
        .and_then(Value::as_str)
        .ok_or("has no `type` string")?;
    if !matches!(kind, "PORT" | "CRUISING" | "MULTI_PORT") {
        return Err(format!(
            "is of the type `{}`, which is not `PORT`, `CRUISING` or `MULTI_PORT`",
            shorten(kind, 20)
        ));
    }
    let entries = day
        .get("ports")
        .and_then(Value::as_array)
        .filter(|entries| !entries.is_empty())
        .ok_or("has no list of one or more `ports`")?;
    let stops = entries
        .iter()
        .map(read_stop)
        .collect::<Result<Vec<_>, _>>()?;
    let matches_kind = match (kind, stops.as_slice()) {
        ("PORT", [Stop::Port(_)]) | ("CRUISING", [Stop::AtSea | Stop::ScenicCruising(_)]) => true,
        ("MULTI_PORT", stops) => stops.len() >= 2 && !stops.contains(&Stop::AtSea),
        _ => false,
    };
    if !matches_kind {
        return Err(format!(
            "is a `{kind}` day whose {} entries are not {}",
            stops.len(),
            match kind {
                "PORT" => "one port",
                "CRUISING" => "one day at sea or one scenic cruising",
                _ => "two or more ports and scenic cruisings, none at sea",
            }
        ));
    }
    let date = u16::try_from(number - 1)
        .ok()
        .and_then(|days| departure.add_days(days))
        .ok_or("falls after the year 9999")?;
    Day::new(date, stops).map_err(|_| "is not a day the record can hold".to_owned())
}

/// One `ports[]` entry as a stop, or what about it is not as described, as the end of a sentence
/// without its full stop.
fn read_stop(entry: &Value) -> Result<Stop, String> {
    let activity = entry
        .get("activity")
        .and_then(Value::as_str)
        .ok_or("has an entry with no `activity` string")?;
    let port = entry
        .get("port")
        .filter(|port| port.is_object())
        .ok_or("has an entry with no `port`")?;
    let code = port
        .get("code")
        .and_then(Value::as_str)
        .ok_or("has an entry whose port has no `code` string")?;
    let arrival = read_time(entry, "arrivalTime")?;
    let departure = read_time(entry, "departureTime")?;
    if code == AT_SEA {
        if activity != "CRUISING" {
            return Err(format!(
                "lists the at-sea placeholder `{AT_SEA}` as `{}`, not `CRUISING`",
                shorten(activity, 20)
            ));
        }
        if arrival.is_some() || departure.is_some() {
            return Err(format!(
                "lists the at-sea placeholder `{AT_SEA}` with a time"
            ));
        }
        return Ok(Stop::AtSea);
    }
    match activity {
        "EMBARK" | "DOCKED" | "TENDERED" | "DEBARK" => Ok(Stop::Port(Port {
            name: stop_name(port)?,
            arrival,
            departure,
        })),
        "CRUISING" => Ok(Stop::ScenicCruising(ScenicCruising {
            name: stop_name(port)?,
            start: arrival,
            end: departure,
        })),
        other => Err(format!(
            "has an entry with the activity `{}`, which is not `EMBARK`, `DOCKED`, `TENDERED`, `DEBARK` or `CRUISING`",
            shorten(other, 20)
        )),
    }
}

/// A stop's name: the port's `name`, then `", "` and its `region` when that is a non-empty string.
fn stop_name(port: &Value) -> Result<String, String> {
    let name = port
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or("has an entry whose port has no name")?;
    match port.get("region") {
        Some(Value::Null) => Ok(name.to_owned()),
        Some(Value::String(region)) if region.is_empty() => Ok(name.to_owned()),
        Some(Value::String(region)) => Ok(format!("{name}, {region}")),
        _ => Err("has an entry whose port's `region` is neither a string nor null".to_owned()),
    }
}

/// An entry's time `field`: `HH:MM:SS` with seconds `00` as `HH:MM`, or null as absent.
fn read_time(entry: &Value, field: &str) -> Result<Option<TimeOfDay>, String> {
    match entry.get(field) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => parse_time(text).map(Some).ok_or_else(|| {
            format!(
                "has an entry whose `{field}` \"{}\" is not HH:MM:SS with seconds 00",
                shorten(text, 20)
            )
        }),
        _ => Err(format!(
            "has an entry whose `{field}` is neither a string nor null"
        )),
    }
}

/// `HH:MM:SS` with seconds `00` as the time `HH:MM`, or `None` for any other text.
fn parse_time(text: &str) -> Option<TimeOfDay> {
    let (hours_and_minutes, seconds) = text.split_at_checked(5)?;
    if seconds != ":00" {
        return None;
    }
    hours_and_minutes.parse().ok()
}

#[cfg(test)]
mod tests {
    use sailing::{Date, Port, ScenicCruising, Stop, TimeOfDay};
    use serde_json::{Value, json};

    use super::{parse_time, read_days, stop_name};

    fn date(text: &str) -> Date {
        text.parse().expect("A real date")
    }

    fn time(text: &str) -> TimeOfDay {
        text.parse().expect("A real time")
    }

    fn entry(activity: &str, code: &str, name: &str, times: [Value; 2]) -> Value {
        let [arrival, departure] = times;
        json!({"activity": activity, "arrivalTime": arrival, "departureTime": departure,
               "port": {"code": code, "name": name, "region": null}})
    }

    fn at_sea() -> Value {
        entry("CRUISING", "ASE", "Cruising", [Value::Null, Value::Null])
    }

    fn docked() -> Value {
        json!({"activity": "DOCKED", "arrivalTime": "17:00:00", "departureTime": "21:00:00",
               "port": {"code": "ONX", "name": "Colon", "region": "Panama"}})
    }

    fn canal() -> Value {
        entry(
            "CRUISING",
            "PTY",
            "Panama Canal (Cruising)",
            [json!("06:00:00"), json!("15:00:00")],
        )
    }

    fn day(number: u64, kind: &str, ports: &[Value]) -> Value {
        json!({"number": number, "type": kind, "ports": ports})
    }

    #[test]
    fn times_are_hh_mm_ss_with_zero_seconds() {
        assert_eq!(parse_time("08:00:00"), Some(time("08:00")));
        assert_eq!(parse_time("23:59:00"), Some(time("23:59")));
        for text in [
            "08:00",
            "08:00:30",
            "8:00:00",
            "24:00:00",
            "08:60:00",
            "08:00:00 ",
            "",
            "08-00-00",
            "08:00:0",
            "é8:00:00",
        ] {
            assert_eq!(parse_time(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_name_takes_its_region_when_there_is_one() {
        let named = |port: Value| stop_name(&port);
        assert_eq!(
            named(json!({"name": "Oranjestad", "region": "Aruba"})),
            Ok("Oranjestad, Aruba".to_owned())
        );
        assert_eq!(
            named(json!({"name": "Panama Canal (Cruising)", "region": null})),
            Ok("Panama Canal (Cruising)".to_owned())
        );
        assert_eq!(
            named(json!({"name": "Colon", "region": ""})),
            Ok("Colon".to_owned())
        );
        for port in [
            json!({"name": "", "region": "Aruba"}),
            json!({"region": "Aruba"}),
            json!({"name": 4, "region": null}),
            json!({"name": "Colon"}),
            json!({"name": "Colon", "region": 4}),
        ] {
            assert!(named(port.clone()).is_err(), "{port}");
        }
    }

    #[test]
    fn days_are_dated_from_the_departure_with_their_stops() {
        let days = [
            day(1, "CRUISING", &[at_sea()]),
            day(2, "MULTI_PORT", &[canal(), docked()]),
            day(3, "PORT", &[docked()]),
            day(4, "CRUISING", &[canal()]),
        ];
        let read = read_days("AT11C026_2028-01-03", date("2028-01-31"), &days)
            .expect("The days are as Celebrity lists them");
        let dates: Vec<String> = read.iter().map(|day| day.date().to_string()).collect();
        assert_eq!(
            dates,
            ["2028-01-31", "2028-02-01", "2028-02-02", "2028-02-03"]
        );
        let colon = Stop::Port(Port {
            name: "Colon, Panama".to_owned(),
            arrival: Some(time("17:00")),
            departure: Some(time("21:00")),
        });
        let canal = Stop::ScenicCruising(ScenicCruising {
            name: "Panama Canal (Cruising)".to_owned(),
            start: Some(time("06:00")),
            end: Some(time("15:00")),
        });
        assert_eq!(read[0].stops(), [Stop::AtSea]);
        assert_eq!(read[1].stops(), [canal.clone(), colon.clone()]);
        assert_eq!(read[2].stops(), [colon]);
        assert_eq!(read[3].stops(), [canal]);
    }

    #[test]
    fn a_day_that_does_not_match_its_type_or_number_fails() {
        let timed_sea = entry(
            "CRUISING",
            "ASE",
            "Cruising",
            [json!("08:00:00"), Value::Null],
        );
        let docked_sea = entry("DOCKED", "ASE", "Cruising", [Value::Null, Value::Null]);
        let unknown = entry("ANCHORED", "XXX", "Somewhere", [Value::Null, Value::Null]);
        for days in [
            vec![],
            vec![day(2, "PORT", &[docked()])],
            vec![day(1, "PORT", &[docked()]), day(1, "PORT", &[docked()])],
            vec![day(1, "PORT", &[docked()]), day(3, "PORT", &[docked()])],
            vec![json!({"type": "PORT", "ports": [docked()]})],
            vec![day(1, "SEA", &[at_sea()])],
            vec![day(1, "PORT", &[])],
            vec![day(1, "PORT", &[at_sea()])],
            vec![day(1, "PORT", &[canal()])],
            vec![day(1, "PORT", &[docked(), docked()])],
            vec![day(1, "CRUISING", &[docked()])],
            vec![day(1, "CRUISING", &[at_sea(), at_sea()])],
            vec![day(1, "CRUISING", &[canal(), canal()])],
            vec![day(1, "CRUISING", &[timed_sea])],
            vec![day(1, "CRUISING", &[docked_sea])],
            vec![day(1, "MULTI_PORT", &[docked()])],
            vec![day(1, "MULTI_PORT", &[canal(), at_sea()])],
            vec![day(1, "PORT", &[unknown])],
        ] {
            let read = read_days("X_2028-01-03", date("2028-01-03"), &days);
            let detail = read.expect_err(&format!("{days:?} MUST NOT read"));
            assert!(
                detail.starts_with("Day ") || detail.starts_with("Sailing "),
                "{detail}"
            );
            assert!(detail.ends_with('.'), "{detail}");
        }
    }

    #[test]
    fn a_day_after_the_year_9999_fails() {
        let days = [day(1, "PORT", &[docked()]), day(2, "PORT", &[docked()])];
        assert!(read_days("X", date("9999-12-31"), &days).is_err());
        assert!(read_days("X", date("9999-12-30"), &days).is_ok());
    }
}
