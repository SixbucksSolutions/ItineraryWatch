//! The common sailing record and the adapter interface (E0.3-T01-S02, E0.3-T01-S03), in D5's
//! terms and no cruise line's (D57, D59).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A [`Sailing`] is one departure on an [`Itinerary`]** (D5), with its days. **A sailing MUST
//!   be identified by its cruise line, ship and departure date** (D11), which [`Sailing::key`]
//!   gives as a [`SailingKey`].
//! - **Each [`Day`] MUST hold an ordered list of one or more stops, in the order the line lists
//!   them** (D59). A [`Stop`] is a [`Port`], [`ScenicCruising`] such as a canal transit or a
//!   glacier, or a day at sea. **A day at sea MUST be the day's only stop.** [`Day::new`] and
//!   deserialisation both refuse any other list, with a [`DayError`].
//! - **A port's and a scenic cruising's times MUST be the local time of day as the line lists
//!   them, with no time zone** ([`TimeOfDay`]). **A time the line does not list MUST be absent,
//!   never guessed.** A [`Date`] is advanced by whole days with [`Date::add_days`], so that an
//!   adapter can date a line's numbered days from the departure date.
//! - **Two records with the same fields and the same days, each with the same stops in the same
//!   order, MUST compare equal** (D10, D59), and a changed stop or time, a stop or day added or
//!   removed, or a change in their order makes them unequal. Equality is structural, so v0.4's
//!   history can compare one check's version of a sailing with the last.
//! - **An [`Adapter`] MUST return every sailing of a search, or a [`ReadError::Failed`] with its
//!   D9 reason, never an empty or partial list in its place.** An empty list MAY be returned only
//!   when the line itself said the search has no results (D9).
//! - **An adapter is blocking code over a [`Fetch`]** (D50), which makes exactly one request a
//!   call, with no redirect followed and no retry. This crate holds no cruise line's code and
//!   makes no request itself.
//!
//! The JSON is the same as `report`'s: field names in camelCase, enum values in `snake_case`, an
//! absent time written as `null`, never left out, a missing time read as absent, and an unknown
//! field ignored on read. A [`Date`] is `YYYY-MM-DD` and a [`TimeOfDay`] is `HH:MM`, exactly, and
//! any other string does not deserialise. A [`Day`] is its date and its `stops`, each tagged by
//! `kind`:
//!
//! ```json
//! { "date": "2028-01-23", "stops": [
//!     { "kind": "scenic_cruising", "name": "Panama Canal", "start": "06:00", "end": "15:00" },
//!     { "kind": "port", "name": "Colón, Panama", "arrival": "17:00", "departure": "21:00" } ] }
//! { "date": "2028-01-18", "stops": [ { "kind": "at_sea" } ] }
//! ```

mod adapter;
mod calendar;
mod record;

pub use adapter::{Adapter, Failure, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
pub use calendar::{Date, ParseError, TimeOfDay};
pub use record::{Day, DayError, Itinerary, Port, Sailing, SailingKey, ScenicCruising, Stop};
pub use report::{CruiseLine, FailureReason};

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        CruiseLine, Date, Day, DayError, Itinerary, Port, Sailing, SailingKey, ScenicCruising,
        Stop, TimeOfDay,
    };

    fn date(text: &str) -> Date {
        text.parse().expect("A real date")
    }

    fn time(text: &str) -> TimeOfDay {
        text.parse().expect("A real time")
    }

    fn eclipse() -> Sailing {
        Sailing {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
            departure: date("2028-01-17"),
            itinerary: Itinerary {
                code: "EC12D059".to_owned(),
                title: "12 Night Ultimate Southern Caribbean".to_owned(),
            },
            days: vec![
                Day::port(
                    date("2028-01-17"),
                    Port {
                        name: "Fort Lauderdale, Florida".to_owned(),
                        arrival: None,
                        departure: Some(time("16:00")),
                    },
                ),
                Day::at_sea(date("2028-01-18")),
            ],
        }
    }

    fn canal() -> Stop {
        Stop::ScenicCruising(ScenicCruising {
            name: "Panama Canal".to_owned(),
            start: Some(time("06:00")),
            end: Some(time("15:00")),
        })
    }

    #[test]
    fn a_sailing_is_written_with_stops_and_null_times() {
        let written = serde_json::to_value(eclipse()).expect("A sailing serialises");
        assert_eq!(
            written,
            json!({
                "cruiseLine": "celebrity",
                "ship": "Celebrity Eclipse",
                "departure": "2028-01-17",
                "itinerary": { "code": "EC12D059", "title": "12 Night Ultimate Southern Caribbean" },
                "days": [
                    { "date": "2028-01-17", "stops": [
                        { "kind": "port", "name": "Fort Lauderdale, Florida",
                          "arrival": null, "departure": "16:00" } ] },
                    { "date": "2028-01-18", "stops": [ { "kind": "at_sea" } ] },
                ],
            })
        );
        let read: Sailing = serde_json::from_value(written).expect("It reads back");
        assert_eq!(read, eclipse());
    }

    #[test]
    fn a_stop_with_missing_times_or_unknown_fields_reads() {
        let day: Day = serde_json::from_value(json!({
            "date": "2028-01-23", "berth": 4, "stops": [
                { "kind": "scenic_cruising", "name": "Panama Canal", "start": "06:00" },
                { "kind": "port", "name": "Colón, Panama", "arrival": "17:00", "pier": 25 },
            ],
        }))
        .expect("A missing end or departure reads as None");
        assert_eq!(day.date(), date("2028-01-23"));
        assert_eq!(
            day.stops(),
            [
                Stop::ScenicCruising(ScenicCruising {
                    name: "Panama Canal".to_owned(),
                    start: Some(time("06:00")),
                    end: None,
                }),
                Stop::Port(Port {
                    name: "Colón, Panama".to_owned(),
                    arrival: Some(time("17:00")),
                    departure: None,
                }),
            ]
        );
    }

    #[test]
    fn day_new_checks_its_stops() {
        let on = date("2028-01-23");
        assert_eq!(Day::new(on, Vec::new()), Err(DayError::NoStops));
        assert_eq!(
            Day::new(on, vec![canal(), Stop::AtSea]),
            Err(DayError::AtSeaNotAlone)
        );
        assert_eq!(
            Day::new(on, vec![Stop::AtSea, Stop::AtSea]),
            Err(DayError::AtSeaNotAlone)
        );
        assert_eq!(Day::new(on, vec![Stop::AtSea]), Ok(Day::at_sea(on)));
        let day = Day::new(on, vec![canal()]).expect("One scenic cruising is a day");
        assert_eq!(day.stops(), [canal()]);
    }

    #[test]
    fn a_bad_date_time_kind_or_list_does_not_read() {
        for day in [
            json!({ "date": "2028-1-18", "stops": [ { "kind": "at_sea" } ] }),
            json!({ "date": "2028-01-18", "stops": [
                { "kind": "port", "name": "X", "arrival": "8:00" } ] }),
            json!({ "date": "2028-01-18", "stops": [ { "kind": "tender" } ] }),
            json!({ "date": "2028-01-18", "stops": [ {} ] }),
            json!({ "date": "2028-01-18", "stops": [ { "kind": "port" } ] }),
            json!({ "date": "2028-01-18", "stops": [] }),
            json!({ "date": "2028-01-18", "stops": [ { "kind": "at_sea" }, { "kind": "at_sea" } ] }),
            json!({ "date": "2028-01-18", "kind": "at_sea" }),
            json!({ "date": "2028-01-18" }),
        ] {
            assert!(
                serde_json::from_value::<Day>(day.clone()).is_err(),
                "{day} MUST NOT read"
            );
        }
    }

    #[test]
    fn the_key_is_line_ship_and_departure() {
        assert_eq!(
            eclipse().key(),
            SailingKey {
                cruise_line: CruiseLine::Celebrity,
                ship: "Celebrity Eclipse".to_owned(),
                departure: date("2028-01-17"),
            }
        );
    }

    #[test]
    fn sailings_order_by_line_ship_then_departure() {
        let mut later = eclipse();
        later.departure = date("2028-01-29");
        let mut other_ship = eclipse();
        other_ship.ship = "Celebrity Apex".to_owned();
        other_ship.departure = date("2028-12-01");
        let mut norwegian = eclipse();
        norwegian.cruise_line = CruiseLine::Norwegian;
        norwegian.ship = "Arcadia".to_owned();
        let mut sailings = vec![
            norwegian.clone(),
            later.clone(),
            eclipse(),
            other_ship.clone(),
        ];
        sailings.sort();
        assert_eq!(sailings, vec![other_ship, eclipse(), later, norwegian]);
    }
}
