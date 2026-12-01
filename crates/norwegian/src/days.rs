//! A sailing's days, read from Norwegian's events call (D59, D89,
//! `docs/research/norwegian-days.md`), and checked against the sailing they are for.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The events MUST be read in `eventOrder`**, which MUST be unique, and **grouped into days by
//!   `cruisingDay`**, which MUST NOT decrease along that order. Every event of one day MUST carry
//!   the same calendar date, and that date is the day's.
//! - **A port is an `ARRIVAL` and, next to it on the same day, a `DEPARTURE` with the same
//!   `portCode`**, named by their `title`, which MUST be the same and non-empty, with the arrival's
//!   time and the departure's. **The sailing's very first event, on day 1, MAY be a lone
//!   `DEPARTURE`, and its very last a lone `ARRIVAL`**: a port whose other time is absent, never
//!   guessed (D57).
//! - **An `AT_SEA` event is a day at sea, and MUST be its day's only event** (D59). Its time is a
//!   placeholder and MUST NOT be read.
//! - **A `SCENIC` event is scenic cruising** (D59) under its `title`, which MUST be non-empty,
//!   starting at its time, with no end time, since Norwegian lists none.
//! - **Any other event, any other unpaired `ARRIVAL` or `DEPARTURE`, an `ARRIVAL` or `DEPARTURE`
//!   with an empty `portCode`, and a pair whose `portCode`s differ, MUST fail the read** (D9)
//!   rather than be guessed at.
//! - **The events MUST match their sailing**: the first event's date is its departure date, the
//!   last's its return date, the cruising days are exactly 1 to its nights plus 1, day `n` falls
//!   `n - 1` days after the departure, and the events encode ([`encode`]) to its
//!   `sailingEventSequence`. So two sailings that share one `packageId` cannot be given one set of
//!   days.
//!
//! Every error is one sentence for a person, starting with a capital, naming the sailing.

use sailing::{Date, Day, Port, ScenicCruising, Stop, TimeOfDay};
use serde_json::Value;

/// The code an `AT_SEA` event has in a `sailingEventSequence`.
const AT_SEA_CODE: &str = "ATSEA";

/// The longest value from a response that a sentence quotes, in characters.
const MAX_QUOTED_CHARS: usize = 80;

/// One event of an events response, as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Event {
    /// Its `eventOrder`.
    pub(crate) order: i64,
    /// The calendar date of its `date`.
    pub(crate) date: Date,
    /// The time of day of its `date`, a placeholder on an `AT_SEA` event.
    pub(crate) time: TimeOfDay,
    /// Its `cruisingDay`.
    pub(crate) cruising_day: i64,
    /// Its `event`, such as `ARRIVAL`.
    pub(crate) kind: String,
    /// Its `portCode`, empty on an `AT_SEA` event.
    pub(crate) port_code: String,
    /// Its `title`, absent on an `AT_SEA` event.
    pub(crate) title: Option<String>,
}

/// The sailing a set of events is for, as its sailings call gives it.
pub(crate) struct Expected<'a> {
    /// The departure date, its `sailStartDate`'s date.
    pub(crate) departure: Date,
    /// The return date, its `sailEndDate`'s date.
    pub(crate) end: Date,
    /// Its nights, its itinerary's `duration.days`.
    pub(crate) nights: u16,
    /// Its `sailingEventSequence`.
    pub(crate) sequence: &'a str,
}

/// The date and time of a value written `YYYY-MM-DDTHH:MM`, exactly, or `None`.
pub(crate) fn date_time(text: &str) -> Option<(Date, TimeOfDay)> {
    let (date, time) = text.split_once('T')?;
    Some((date.parse().ok()?, time.parse().ok()?))
}

/// `text` cut to [`MAX_QUOTED_CHARS`] characters, with an ellipsis when it was cut.
pub(crate) fn shorten(text: &str) -> String {
    if text.chars().count() <= MAX_QUOTED_CHARS {
        text.to_owned()
    } else {
        let kept: String = text.chars().take(MAX_QUOTED_CHARS).collect();
        format!("{kept}…")
    }
}

/// The events of an events response's `events` list, sorted by `eventOrder`, or a sentence on the
/// first that is not as described in this module. `whose` names the sailing, such as "Norwegian
/// Joy's sailing of 2028-01-31".
pub(crate) fn parse_events(list: &[Value], whose: &str) -> Result<Vec<Event>, String> {
    let mut events = Vec::with_capacity(list.len());
    for (index, value) in list.iter().enumerate() {
        let lacks = |what: &str| format!("Event {} of the events of {whose} {what}.", index + 1);
        let order = value
            .get("eventOrder")
            .and_then(Value::as_i64)
            .ok_or_else(|| lacks("has no whole-number eventOrder"))?;
        let (date, time) = value
            .get("date")
            .and_then(Value::as_str)
            .and_then(date_time)
            .ok_or_else(|| lacks("has no date written YYYY-MM-DDTHH:MM"))?;
        let cruising_day = value
            .get("cruisingDay")
            .and_then(Value::as_i64)
            .ok_or_else(|| lacks("has no whole-number cruisingDay"))?;
        let kind = value
            .get("event")
            .and_then(Value::as_str)
            .ok_or_else(|| lacks("has no event type"))?;
        let port_code = value
            .get("portCode")
            .and_then(Value::as_str)
            .ok_or_else(|| lacks("has no portCode"))?;
        let title = match value.get("title") {
            None | Some(Value::Null) => None,
            Some(Value::String(title)) => Some(title.clone()),
            Some(_) => return Err(lacks("has a title that is not text")),
        };
        events.push(Event {
            order,
            date,
            time,
            cruising_day,
            kind: kind.to_owned(),
            port_code: port_code.to_owned(),
            title,
        });
    }
    events.sort_by_key(|event| event.order);
    if let Some(pair) = events
        .windows(2)
        .find(|pair| pair[0].order == pair[1].order)
    {
        return Err(format!(
            "The events of {whose} hold two with the eventOrder {}.",
            pair[0].order
        ));
    }
    Ok(events)
}

/// The sailing's days, from its events sorted by `eventOrder`, checked against the sailing, or a
/// sentence on the first thing that is not as described in this module.
pub(crate) fn read_days(
    events: &[Event],
    expected: &Expected<'_>,
    whose: &str,
) -> Result<Vec<Day>, String> {
    let (Some(first), Some(last)) = (events.first(), events.last()) else {
        return Err(format!("The events of {whose} list no event."));
    };
    if let Some(pair) = events
        .windows(2)
        .find(|pair| pair[1].cruising_day < pair[0].cruising_day)
    {
        return Err(format!(
            "The events of {whose} put cruising day {} after cruising day {}, in eventOrder.",
            pair[1].cruising_day, pair[0].cruising_day
        ));
    }
    let mut days = Vec::new();
    let mut numbers = Vec::new();
    let mut start = 0;
    while start < events.len() {
        let number = events[start].cruising_day;
        let end = events[start..]
            .iter()
            .position(|event| event.cruising_day != number)
            .map_or(events.len(), |offset| start + offset);
        let group = &events[start..end];
        let date = group[0].date;
        if group.iter().any(|event| event.date != date) {
            return Err(format!(
                "Cruising day {number} of {whose} has events on more than one date."
            ));
        }
        let stops = day_stops(group, start == 0, end == events.len(), number, whose)?;
        let day = Day::new(date, stops)
            .map_err(|error| format!("{error}, on cruising day {number} of {whose}."))?;
        days.push(day);
        numbers.push(number);
        start = end;
    }
    check_match(first, last, &days, &numbers, events, expected, whose)?;
    Ok(days)
}

/// The stops of one day's events, in `eventOrder`. `opens` says the day's first event is the
/// sailing's first, and `closes` that its last is the sailing's last.
fn day_stops(
    group: &[Event],
    opens: bool,
    closes: bool,
    number: i64,
    whose: &str,
) -> Result<Vec<Stop>, String> {
    let on_day = |what: String| format!("Cruising day {number} of {whose} {what}.");
    let mut stops = Vec::new();
    let mut index = 0;
    while index < group.len() {
        let event = &group[index];
        if matches!(event.kind.as_str(), "ARRIVAL" | "DEPARTURE") && event.port_code.is_empty() {
            return Err(on_day(format!(
                "has an {} with no port code, which cannot be checked against the sailing",
                event.kind
            )));
        }
        match event.kind.as_str() {
            "AT_SEA" => {
                if group.len() != 1 {
                    return Err(on_day(
                        "has an AT_SEA event beside another event".to_owned(),
                    ));
                }
                stops.push(Stop::AtSea);
            }
            "SCENIC" => {
                let name = named(event)
                    .ok_or_else(|| on_day("has a SCENIC event with no title".to_owned()))?;
                stops.push(Stop::ScenicCruising(ScenicCruising {
                    name,
                    start: Some(event.time),
                    end: None,
                }));
            }
            "ARRIVAL" => {
                if let Some(next) = group.get(index + 1).filter(|next| next.kind == "DEPARTURE") {
                    if next.port_code != event.port_code {
                        return Err(on_day(format!(
                            "has an ARRIVAL at {} followed by a DEPARTURE from {}",
                            port_code(event),
                            port_code(next)
                        )));
                    }
                    let name = named(event)
                        .filter(|name| next.title.as_deref() == Some(name.as_str()))
                        .ok_or_else(|| {
                            on_day(format!(
                                "has an ARRIVAL and a DEPARTURE at {} whose titles are empty or differ",
                                port_code(event)
                            ))
                        })?;
                    stops.push(Stop::Port(Port {
                        name,
                        arrival: Some(event.time),
                        departure: Some(next.time),
                    }));
                    index += 2;
                    continue;
                }
                if !(closes && index + 1 == group.len()) {
                    return Err(on_day(format!(
                        "has an ARRIVAL at {} with no DEPARTURE beside it",
                        port_code(event)
                    )));
                }
                stops.push(Stop::Port(port(event, true).map_err(on_day)?));
            }
            "DEPARTURE" => {
                if !(opens && index == 0 && number == 1) {
                    return Err(on_day(format!(
                        "has a DEPARTURE from {} with no ARRIVAL before it",
                        port_code(event)
                    )));
                }
                stops.push(Stop::Port(port(event, false).map_err(on_day)?));
            }
            other => {
                return Err(on_day(format!(
                    "has a {} event, which this adapter does not read",
                    shorten(other)
                )));
            }
        }
        index += 1;
    }
    Ok(stops)
}

/// A lone event's port: an arrival with no departure, or a departure with no arrival; or, when it
/// has no title, the end of a sentence that says so.
fn port(event: &Event, arrives: bool) -> Result<Port, String> {
    let Some(name) = named(event) else {
        return Err(format!(
            "has {} at {} with no title",
            if arrives { "an ARRIVAL" } else { "a DEPARTURE" },
            port_code(event)
        ));
    };
    let (arrival, departure) = if arrives {
        (Some(event.time), None)
    } else {
        (None, Some(event.time))
    };
    Ok(Port {
        name,
        arrival,
        departure,
    })
}

/// The event's title, when it has a non-empty one.
fn named(event: &Event) -> Option<String> {
    event.title.clone().filter(|title| !title.is_empty())
}

/// The event's `portCode` for a sentence, or "no port code" when it is empty.
fn port_code(event: &Event) -> String {
    if event.port_code.is_empty() {
        "no port code".to_owned()
    } else {
        shorten(&event.port_code)
    }
}

/// The check that the events are the sailing's: its dates, its days and its sequence.
fn check_match(
    first: &Event,
    last: &Event,
    days: &[Day],
    numbers: &[i64],
    events: &[Event],
    expected: &Expected<'_>,
    whose: &str,
) -> Result<(), String> {
    if first.date != expected.departure {
        return Err(format!(
            "The events of {whose} start on {}, not on its departure date.",
            first.date
        ));
    }
    if last.date != expected.end {
        return Err(format!(
            "The events of {whose} end on {}, and it returns on {}.",
            last.date, expected.end
        ));
    }
    let count = i64::from(expected.nights) + 1;
    if !numbers.iter().copied().eq(1..=count) {
        return Err(format!(
            "The events of {whose} do not run cruising days 1 to {count}, one each, for its {} nights.",
            expected.nights
        ));
    }
    for (offset, day) in (0..=expected.nights).zip(days) {
        if expected.departure.add_days(offset) != Some(day.date()) {
            return Err(format!(
                "Cruising day {} of {whose} is on {}, not {offset} days after its departure.",
                offset + 1,
                day.date()
            ));
        }
    }
    let encoded = encode(events);
    if encoded != expected.sequence {
        return Err(format!(
            "The events of {whose} encode to {}, not its sailingEventSequence {}.",
            shorten(&encoded),
            shorten(expected.sequence)
        ));
    }
    Ok(())
}

/// The events, in `eventOrder`, run-length encoded as a `sailingEventSequence`: each event's code
/// (`ATSEA` for `AT_SEA`, else its `portCode`), a run of equal codes written once and followed by
/// its length when it is more than 1. An empty `portCode`, which only a `SCENIC` event MAY have,
/// adds nothing, so it neither starts a run nor splits one.
pub(crate) fn encode(events: &[Event]) -> String {
    let codes: Vec<&str> = events
        .iter()
        .map(|event| {
            if event.kind == "AT_SEA" {
                AT_SEA_CODE
            } else {
                event.port_code.as_str()
            }
        })
        .filter(|code| !code.is_empty())
        .collect();
    let mut encoded = String::new();
    for run in codes.chunk_by(|a, b| a == b) {
        encoded.push_str(run[0]);
        if run.len() > 1 {
            encoded.push_str(&run.len().to_string());
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use sailing::{Date, Stop};
    use serde_json::{Value, json};

    use super::{Event, Expected, date_time, encode, parse_events, read_days};

    const WHOSE: &str = "Norwegian Joy's sailing of 2028-01-31";

    fn joy_events() -> Vec<Value> {
        let body: Value = serde_json::from_str(include_str!(
            "../../../fixtures/norwegian/recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json"
        ))
        .expect("The fixture is JSON");
        body["events"].as_array().expect("A list of events").clone()
    }

    fn date(text: &str) -> Date {
        text.parse().expect("A real date")
    }

    fn joy() -> Expected<'static> {
        Expected {
            departure: date("2028-01-31"),
            end: date("2028-02-09"),
            nights: 9,
            sequence: "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA",
        }
    }

    fn event(order: i64, at: &str, day: i64, kind: &str, code: &str, title: &str) -> Event {
        let (date, time) = date_time(at).expect("A date and time");
        Event {
            order,
            date,
            time,
            cruising_day: day,
            kind: kind.to_owned(),
            port_code: code.to_owned(),
            title: (!title.is_empty()).then(|| title.to_owned()),
        }
    }

    #[test]
    fn joys_events_encode_to_its_sequence() {
        let events = parse_events(&joy_events(), WHOSE).expect("Joy's events read");
        assert_eq!(events.len(), 15);
        assert_eq!(encode(&events), "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA");
    }

    #[test]
    fn runs_of_three_and_lone_codes_encode() {
        let events = [
            event(1, "2028-01-15T17:00", 1, "DEPARTURE", "PHL", "Philadelphia"),
            event(2, "2028-01-16T00:00", 2, "AT_SEA", "", ""),
            event(3, "2028-01-17T00:00", 3, "AT_SEA", "", ""),
            event(4, "2028-01-18T00:00", 4, "AT_SEA", "", ""),
            event(5, "2028-01-19T08:00", 5, "ARRIVAL", "PHI", "Philipsburg"),
        ];
        assert_eq!(encode(&events), "PHLATSEA3PHI");
    }

    #[test]
    fn joys_events_read_into_its_ten_days() {
        let events = parse_events(&joy_events(), WHOSE).expect("Joy's events read");
        let days = read_days(&events, &joy(), WHOSE).expect("Joy's days read");
        assert_eq!(days.len(), 10);
        let summary: Vec<String> = days
            .iter()
            .map(|day| match day.stops() {
                [Stop::AtSea] => format!("{} at sea", day.date()),
                [Stop::Port(port)] => format!(
                    "{} {} {} {}",
                    day.date(),
                    port.name,
                    port.arrival.map_or("none".to_owned(), |t| t.to_string()),
                    port.departure.map_or("none".to_owned(), |t| t.to_string())
                ),
                other => panic!("An unexpected day: {other:?}"),
            })
            .collect();
        assert_eq!(
            summary,
            [
                "2028-01-31 Miami, Florida none 16:00",
                "2028-02-01 Nassau, Bahamas 07:00 15:00",
                "2028-02-02 at sea",
                "2028-02-03 Cabo Rojo, Dominican Republic 09:00 16:00",
                "2028-02-04 Oranjestad, Aruba 11:00 20:00",
                "2028-02-05 Willemstad, Curaçao 07:00 19:00",
                "2028-02-06 at sea",
                "2028-02-07 Falmouth, Jamaica 07:00 15:00",
                "2028-02-08 at sea",
                "2028-02-09 Miami, Florida 07:00 none",
            ]
        );
    }

    #[test]
    fn another_sequence_or_dates_do_not_match() {
        let events = parse_events(&joy_events(), WHOSE).expect("Joy's events read");
        let mut other = joy();
        other.sequence = "MIANAS2ATSEA";
        let error = read_days(&events, &other, WHOSE).expect_err("Another sequence");
        assert!(
            error.starts_with("The events of Norwegian Joy's"),
            "{error}"
        );
        let mut other = joy();
        other.departure = date("2028-01-30");
        assert!(read_days(&events, &other, WHOSE).is_err());
        let mut other = joy();
        other.nights = 10;
        assert!(read_days(&events, &other, WHOSE).is_err());
    }

    #[test]
    fn an_unknown_or_unpaired_event_fails() {
        let mut list = joy_events();
        list[4]["event"] = json!("PORT");
        let events = parse_events(&list, WHOSE).expect("The events read");
        let error = read_days(&events, &joy(), WHOSE).expect_err("PORT is not read");
        assert!(error.contains("PORT event"), "{error}");
        let mut list = joy_events();
        list[2]["event"] = json!("ARRIVAL");
        let events = parse_events(&list, WHOSE).expect("The events read");
        assert!(read_days(&events, &joy(), WHOSE).is_err());
    }

    #[test]
    fn a_scenic_event_is_scenic_cruising_beside_a_port() {
        let events = [
            event(
                1,
                "2028-01-31T16:00",
                1,
                "DEPARTURE",
                "MIA",
                "Miami, Florida",
            ),
            event(2, "2028-02-01T06:00", 2, "SCENIC", "", "Panama Canal"),
            event(3, "2028-02-01T17:00", 2, "ARRIVAL", "COL", "Colón, Panama"),
            event(
                4,
                "2028-02-01T21:00",
                2,
                "DEPARTURE",
                "COL",
                "Colón, Panama",
            ),
            event(5, "2028-02-02T07:00", 3, "ARRIVAL", "MIA", "Miami, Florida"),
        ];
        let expected = Expected {
            departure: date("2028-01-31"),
            end: date("2028-02-02"),
            nights: 2,
            sequence: "MIACOL2MIA",
        };
        let days = read_days(&events, &expected, WHOSE).expect("The days read");
        assert_eq!(days[1].stops().len(), 2);
        assert!(
            matches!(&days[1].stops()[0], Stop::ScenicCruising(scenic) if scenic.name == "Panama Canal" && scenic.end.is_none())
        );
    }
}
