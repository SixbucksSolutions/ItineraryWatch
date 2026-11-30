//! The common sailing record and the adapter interface (E0.3-T01-S02), in D5's terms and no
//! cruise line's (D57).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A [`Sailing`] is one departure on an [`Itinerary`]** (D5), with its days, each a port or a
//!   day at sea. **A sailing MUST be identified by its cruise line, ship and departure date**
//!   (D11), which [`Sailing::key`] gives as a [`SailingKey`].
//! - **A port's times MUST be its local time of day as the line lists them, with no time zone**
//!   ([`TimeOfDay`]). **A time the line does not list MUST be absent, never guessed.**
//! - **Two records with the same fields and the same days, in the same order, MUST compare
//!   equal** (D10), and a different port, time, day or day order makes them unequal. Equality is
//!   structural, so v0.4's history can compare one check's version of a sailing with the last.
//! - **An [`Adapter`] MUST return every sailing of a search, or a [`ReadError::Failed`] with its
//!   D9 reason, never an empty or partial list in its place.** An empty list MAY be returned only
//!   when the line itself said the search has no results (D9).
//! - **An adapter is blocking code over a [`Fetch`]** (D50), which makes exactly one request a
//!   call, with no redirect followed and no retry. This crate holds no cruise line's code and
//!   makes no request itself.
//!
//! The JSON is the same as `report`'s: field names in camelCase, enum values in `snake_case`, an
//! absent time written as `null`, never left out, and an unknown field ignored on read. A
//! [`Date`] is `YYYY-MM-DD` and a [`TimeOfDay`] is `HH:MM`, exactly, and any other string does
//! not deserialise. A [`Day`] is flat, tagged by `kind`:
//!
//! ```json
//! { "date": "2028-01-20", "kind": "port", "name": "Oranjestad, Aruba", "arrival": "08:00", "departure": "23:00" }
//! { "date": "2028-01-18", "kind": "at_sea" }
//! ```

mod adapter;
mod calendar;
mod record;

pub use adapter::{Adapter, Failure, Fetch, FetchError, HttpRequest, HttpResponse, ReadError};
pub use calendar::{Date, ParseError, TimeOfDay};
pub use record::{Day, Itinerary, Port, Sailing, SailingKey, Stop};
pub use report::{CruiseLine, FailureReason};

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{CruiseLine, Date, Day, Itinerary, Port, Sailing, SailingKey, Stop, TimeOfDay};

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
                Day {
                    date: date("2028-01-17"),
                    stop: Stop::Port(Port {
                        name: "Fort Lauderdale, Florida".to_owned(),
                        arrival: None,
                        departure: Some(time("16:00")),
                    }),
                },
                Day {
                    date: date("2028-01-18"),
                    stop: Stop::AtSea,
                },
            ],
        }
    }

    #[test]
    fn a_sailing_is_written_flat_with_null_times() {
        let written = serde_json::to_value(eclipse()).expect("A sailing serialises");
        assert_eq!(
            written,
            json!({
                "cruiseLine": "celebrity",
                "ship": "Celebrity Eclipse",
                "departure": "2028-01-17",
                "itinerary": { "code": "EC12D059", "title": "12 Night Ultimate Southern Caribbean" },
                "days": [
                    { "date": "2028-01-17", "kind": "port", "name": "Fort Lauderdale, Florida",
                      "arrival": null, "departure": "16:00" },
                    { "date": "2028-01-18", "kind": "at_sea" },
                ],
            })
        );
        let read: Sailing = serde_json::from_value(written).expect("It reads back");
        assert_eq!(read, eclipse());
    }

    #[test]
    fn a_port_day_with_missing_times_or_unknown_fields_reads() {
        let day: Day = serde_json::from_value(json!({
            "date": "2028-01-29", "kind": "port", "name": "Fort Lauderdale, Florida",
            "arrival": "07:00", "pier": 25,
        }))
        .expect("A missing departure reads as None");
        assert_eq!(
            day.stop,
            Stop::Port(Port {
                name: "Fort Lauderdale, Florida".to_owned(),
                arrival: Some(time("07:00")),
                departure: None,
            })
        );
    }

    #[test]
    fn a_bad_date_time_or_kind_does_not_read() {
        for day in [
            json!({ "date": "2028-1-18", "kind": "at_sea" }),
            json!({ "date": "2028-01-18", "kind": "port", "name": "X", "arrival": "8:00" }),
            json!({ "date": "2028-01-18", "kind": "tender" }),
            json!({ "date": "2028-01-18" }),
            json!({ "date": "2028-01-18", "kind": "port" }),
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
