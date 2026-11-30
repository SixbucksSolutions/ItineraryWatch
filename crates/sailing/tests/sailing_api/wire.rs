//! The sailing record's JSON wire format.

use serde_json::{Value, json};

use sailing::{CruiseLine, Date, Itinerary, Sailing, TimeOfDay};

use crate::common::{date, eclipse, port_day, sea_day, time};

/// The wire format's example, as the API brief gives it.
fn example() -> Value {
    json!({
        "cruiseLine": "celebrity",
        "ship": "Celebrity Eclipse",
        "departure": "2028-01-17",
        "itinerary": { "code": "EC12D059", "title": "12 Night Ultimate Southern Caribbean" },
        "days": [
            { "date": "2028-01-17", "kind": "port", "name": "Fort Lauderdale, Florida", "arrival": null, "departure": "16:00" },
            { "date": "2028-01-18", "kind": "at_sea" },
            { "date": "2028-01-20", "kind": "port", "name": "Oranjestad, Aruba", "arrival": "08:00", "departure": "23:00" }
        ]
    })
}

/// The sailing the example stands for.
fn example_sailing() -> Sailing {
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: "Celebrity Eclipse".to_owned(),
        departure: date(2028, 1, 17),
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![
            port_day(
                date(2028, 1, 17),
                "Fort Lauderdale, Florida",
                None,
                Some(time(16, 0)),
            ),
            sea_day(date(2028, 1, 18)),
            port_day(
                date(2028, 1, 20),
                "Oranjestad, Aruba",
                Some(time(8, 0)),
                Some(time(23, 0)),
            ),
        ],
    }
}

/// The example with the value at `pointer` replaced.
fn example_with(pointer: &str, new: Value) -> Value {
    let mut value = example();
    *value
        .pointer_mut(pointer)
        .expect("The pointer names a value in the example") = new;
    value
}

/// The example with `key` removed from the object at `pointer`.
fn example_without(pointer: &str, key: &str) -> Value {
    let mut value = example();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .expect("The pointer names an object in the example")
        .remove(key)
        .expect("The object holds the key");
    value
}

/// The example with `key` added, set to `new`, to the object at `pointer`.
fn example_plus(pointer: &str, key: &str, new: Value) -> Value {
    let mut value = example();
    value
        .pointer_mut(pointer)
        .and_then(Value::as_object_mut)
        .expect("The pointer names an object in the example")
        .insert(key.to_owned(), new);
    value
}

/// Proves the brief's example JSON deserialises to the expected sailing.
#[test]
fn the_example_json_reads_as_the_expected_sailing() {
    let sailing: Sailing = serde_json::from_value(example()).expect("The example deserialises");
    assert_eq!(sailing, example_sailing());
}

/// Proves the same example, read from text, gives the expected sailing.
#[test]
fn the_example_text_reads_as_the_expected_sailing() {
    let sailing: Sailing =
        serde_json::from_str(&example().to_string()).expect("The example text deserialises");
    assert_eq!(sailing, example_sailing());
}

/// Proves a sailing serialises to `kind`-tagged flat days, `camelCase` fields and `snake_case` values.
#[test]
fn a_sailing_serialises_to_the_wire_format() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    assert_eq!(written, example());
}

/// Proves an absent time is written as `null`, never left out.
#[test]
fn an_absent_time_is_written_as_null() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    let first = &written["days"][0];
    assert!(first.get("arrival").is_some_and(Value::is_null));
    assert_eq!(first["departure"], json!("16:00"));
}

/// Proves a day at sea is written as its date and `kind` alone.
#[test]
fn a_sea_day_is_written_as_a_date_and_a_kind() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    assert_eq!(
        written["days"][1],
        json!({ "date": "2028-01-18", "kind": "at_sea" })
    );
}

/// Proves the cruise line is written in snake case.
#[test]
fn the_cruise_line_is_written_in_snake_case() {
    let mut sailing = example_sailing();
    sailing.cruise_line = CruiseLine::Norwegian;
    let written = serde_json::to_value(&sailing).expect("A sailing serialises");
    assert_eq!(written["cruiseLine"], json!("norwegian"));
}

/// Proves D5's whole example sailing survives writing and reading unchanged.
#[test]
fn the_d5_sailing_survives_a_round_trip() {
    let original = eclipse();
    let text = serde_json::to_string(&original).expect("A sailing serialises");
    let read: Sailing = serde_json::from_str(&text).expect("A written sailing deserialises");
    assert_eq!(read, original);
}

/// Proves JSON to a sailing and back to JSON loses nothing.
#[test]
fn json_to_sailing_to_json_is_lossless() {
    let sailing: Sailing = serde_json::from_value(example()).expect("The example deserialises");
    let written = serde_json::to_value(&sailing).expect("A sailing serialises");
    assert_eq!(written, example());
}

/// Proves a date and a time are each written as their string.
#[test]
fn a_date_and_a_time_are_written_as_strings() {
    assert_eq!(
        serde_json::to_value(date(2028, 1, 17)).expect("A date serialises"),
        json!("2028-01-17")
    );
    assert_eq!(
        serde_json::to_value(time(8, 0)).expect("A time serialises"),
        json!("08:00")
    );
    assert_eq!(
        serde_json::from_value::<Date>(json!("2028-02-29")).expect("A date deserialises"),
        date(2028, 2, 29)
    );
    assert_eq!(
        serde_json::from_value::<TimeOfDay>(json!("23:59")).expect("A time deserialises"),
        time(23, 59)
    );
}

/// Proves a port day missing its `arrival` reads that time as absent.
#[test]
fn a_missing_arrival_reads_as_none() {
    let sailing: Sailing = serde_json::from_value(example_without("/days/2", "arrival"))
        .expect("A port day without an arrival deserialises");
    let mut expected = example_sailing();
    crate::common::port_of(&mut expected, 2).arrival = None;
    assert_eq!(sailing, expected);
}

/// Proves a port day missing its `departure` reads that time as absent.
#[test]
fn a_missing_departure_reads_as_none() {
    let sailing: Sailing = serde_json::from_value(example_without("/days/0", "departure"))
        .expect("A port day without a departure deserialises");
    let mut expected = example_sailing();
    crate::common::port_of(&mut expected, 0).departure = None;
    assert_eq!(sailing, expected);
}

/// Proves an unknown field is ignored on the sailing, the itinerary and a day.
#[test]
fn an_unknown_field_is_ignored() {
    for pointer in ["", "/itinerary", "/days/0", "/days/1"] {
        let value = example_plus(pointer, "somethingNew", json!(true));
        let sailing: Sailing = serde_json::from_value(value).unwrap_or_else(|error| {
            panic!("An unknown field at {pointer:?} MUST be ignored: {error}")
        });
        assert_eq!(sailing, example_sailing());
    }
}

/// Proves a date that is not real, or not in `YYYY-MM-DD`, fails to deserialise.
#[test]
fn a_bad_date_string_fails_to_deserialise() {
    for (pointer, text) in [
        ("/departure", "2028-02-30"),
        ("/departure", "2028-1-17"),
        ("/days/0/date", "2027-02-29"),
        ("/days/1/date", "tomorrow"),
        ("/days/2/date", ""),
    ] {
        let value = example_with(pointer, json!(text));
        assert!(
            serde_json::from_value::<Sailing>(value).is_err(),
            "{text:?} at {pointer} MUST NOT deserialise"
        );
    }
}

/// Proves a day whose `kind` is unknown fails to deserialise.
#[test]
fn an_unknown_kind_fails_to_deserialise() {
    let value = example_with("/days/1/kind", json!("anchored"));
    assert!(serde_json::from_value::<Sailing>(value).is_err());
}

/// Proves a day with no `kind` fails to deserialise.
#[test]
fn a_day_without_a_kind_fails_to_deserialise() {
    let value = example_without("/days/1", "kind");
    assert!(serde_json::from_value::<Sailing>(value).is_err());
}

/// Proves a time that is not in `HH:MM`, or not real, fails to deserialise.
#[test]
fn a_bad_time_fails_to_deserialise() {
    for (pointer, text) in [
        ("/days/0/departure", "8:00"),
        ("/days/0/departure", "24:00"),
        ("/days/2/arrival", "08:00:00"),
        ("/days/2/arrival", "08:60"),
        ("/days/2/departure", "late"),
    ] {
        let value = example_with(pointer, json!(text));
        assert!(
            serde_json::from_value::<Sailing>(value).is_err(),
            "{text:?} at {pointer} MUST NOT deserialise"
        );
    }
}

/// Proves a port day with no name fails to deserialise.
#[test]
fn a_port_day_without_a_name_fails_to_deserialise() {
    let value = example_without("/days/2", "name");
    assert!(serde_json::from_value::<Sailing>(value).is_err());
}
