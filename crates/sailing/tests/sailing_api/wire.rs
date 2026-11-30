//! The sailing record's JSON wire format.

use serde_json::{Value, json};

use sailing::{CruiseLine, Date, Day, DayError, Itinerary, Sailing, TimeOfDay};

use crate::common::{
    canal_day, change_port, date, day_of, eclipse, port_day, scenic_stop, sea_day, time,
};

/// The wire format's example, as the API brief gives it.
fn example() -> Value {
    json!({
        "cruiseLine": "celebrity",
        "ship": "Celebrity Eclipse",
        "departure": "2028-01-17",
        "itinerary": { "code": "EC12D059", "title": "12 Night Ultimate Southern Caribbean" },
        "days": [
            { "date": "2028-01-17", "stops": [
                { "kind": "port", "name": "Fort Lauderdale, Florida", "arrival": null, "departure": "16:00" } ] },
            { "date": "2028-01-18", "stops": [ { "kind": "at_sea" } ] },
            { "date": "2028-01-20", "stops": [
                { "kind": "port", "name": "Oranjestad, Aruba", "arrival": "08:00", "departure": "23:00" } ] }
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

/// Proves a sailing serialises to days of `kind`-tagged stops, `camelCase` fields and `snake_case` values.
#[test]
fn a_sailing_serialises_to_the_wire_format() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    assert_eq!(written, example());
}

/// Proves an absent time is written as `null`, never left out.
#[test]
fn an_absent_time_is_written_as_null() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    let first = &written["days"][0]["stops"][0];
    assert!(first.get("arrival").is_some_and(Value::is_null));
    assert_eq!(first["departure"], json!("16:00"));
}

/// Proves a day at sea is written as its date and one stop of `kind` alone.
#[test]
fn a_sea_day_is_written_as_a_date_and_one_kind() {
    let written = serde_json::to_value(example_sailing()).expect("A sailing serialises");
    assert_eq!(
        written["days"][1],
        json!({ "date": "2028-01-18", "stops": [ { "kind": "at_sea" } ] })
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

/// Proves a port missing its `arrival` reads that time as absent.
#[test]
fn a_missing_arrival_reads_as_none() {
    let sailing: Sailing = serde_json::from_value(example_without("/days/2/stops/0", "arrival"))
        .expect("A port without an arrival deserialises");
    let mut expected = example_sailing();
    change_port(&mut expected, 2, |port| port.arrival = None);
    assert_eq!(sailing, expected);
}

/// Proves a port missing its `departure` reads that time as absent.
#[test]
fn a_missing_departure_reads_as_none() {
    let sailing: Sailing = serde_json::from_value(example_without("/days/0/stops/0", "departure"))
        .expect("A port without a departure deserialises");
    let mut expected = example_sailing();
    change_port(&mut expected, 0, |port| port.departure = None);
    assert_eq!(sailing, expected);
}

/// Proves an unknown field is ignored on the sailing, the itinerary, a day and a stop of each kind.
#[test]
fn an_unknown_field_is_ignored() {
    for pointer in [
        "",
        "/itinerary",
        "/days/0",
        "/days/0/stops/0",
        "/days/1",
        "/days/1/stops/0",
    ] {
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

/// Proves a stop whose `kind` is unknown fails to deserialise.
#[test]
fn an_unknown_kind_fails_to_deserialise() {
    for kind in ["anchored", "Port", "scenicCruising", "atSea", ""] {
        let value = example_with("/days/1/stops/0/kind", json!(kind));
        assert!(
            serde_json::from_value::<Sailing>(value).is_err(),
            "The kind {kind:?} MUST NOT deserialise"
        );
    }
}

/// Proves a stop with no `kind` fails to deserialise.
#[test]
fn a_stop_without_a_kind_fails_to_deserialise() {
    let value = example_without("/days/1/stops/0", "kind");
    assert!(serde_json::from_value::<Sailing>(value).is_err());
}

/// Proves a time that is not in `HH:MM`, or not real, fails to deserialise.
#[test]
fn a_bad_time_fails_to_deserialise() {
    for (pointer, text) in [
        ("/days/0/stops/0/departure", "8:00"),
        ("/days/0/stops/0/departure", "24:00"),
        ("/days/2/stops/0/arrival", "08:00:00"),
        ("/days/2/stops/0/arrival", "08:60"),
        ("/days/2/stops/0/departure", "late"),
    ] {
        let value = example_with(pointer, json!(text));
        assert!(
            serde_json::from_value::<Sailing>(value).is_err(),
            "{text:?} at {pointer} MUST NOT deserialise"
        );
    }
}

/// Proves a port with no name fails to deserialise.
#[test]
fn a_port_without_a_name_fails_to_deserialise() {
    let value = example_without("/days/2/stops/0", "name");
    assert!(serde_json::from_value::<Sailing>(value).is_err());
}

/// D59's canal day as JSON: scenic cruising, then a port.
fn canal_json() -> Value {
    json!({ "date": "2028-01-23", "stops": [
        { "kind": "scenic_cruising", "name": "Panama Canal", "start": "06:00", "end": "15:00" },
        { "kind": "port", "name": "Colón, Panama", "arrival": "17:00", "departure": "21:00" } ] })
}

/// Asserts that `value` fails to deserialise as a sailing, and that the failure is `error`'s.
fn assert_refused_because(value: &Value, error: DayError) {
    let refused = serde_json::from_value::<Sailing>(value.clone())
        .expect_err("The value MUST NOT deserialise");
    assert!(
        refused.to_string().contains(&error.to_string()),
        "{value} MUST be refused with {error:?}, and was refused with: {refused}"
    );
}

/// Proves a several-stop day serialises to its stops, each tagged by `kind`, in the line's order.
#[test]
fn a_several_stop_day_serialises_to_its_stops_in_order() {
    let written = serde_json::to_value(canal_day()).expect("A day serialises");
    assert_eq!(written, canal_json());
}

/// Proves a several-stop day reads from its JSON and survives a round trip through text.
#[test]
fn a_several_stop_day_survives_a_round_trip() {
    let read: Day = serde_json::from_value(canal_json()).expect("The canal day deserialises");
    assert_eq!(read, canal_day());
    let text = serde_json::to_string(&canal_day()).expect("A day serialises");
    let back: Day = serde_json::from_str(&text).expect("A written day deserialises");
    assert_eq!(back, canal_day());
}

/// Proves a sailing holding a several-stop day survives a round trip, and still equals the original.
#[test]
fn a_sailing_with_a_several_stop_day_survives_a_round_trip() {
    let mut original = eclipse();
    original.days[6] = canal_day();
    let text = serde_json::to_string(&original).expect("A sailing serialises");
    let read: Sailing = serde_json::from_str(&text).expect("A written sailing deserialises");
    assert_eq!(read, original);
    assert_ne!(read, eclipse());
}

/// Proves scenic cruising with no times listed writes each time as `null`, never leaving it out.
#[test]
fn scenic_cruising_with_no_times_writes_nulls() {
    let day = day_of(
        date(2028, 1, 23),
        vec![scenic_stop("Panama Canal", None, None)],
    );
    assert_eq!(
        serde_json::to_value(&day).expect("A day serialises"),
        json!({ "date": "2028-01-23", "stops": [
            { "kind": "scenic_cruising", "name": "Panama Canal", "start": null, "end": null } ] })
    );
}

/// Proves scenic cruising missing its `start` and `end` reads both times as absent.
#[test]
fn scenic_cruising_with_missing_times_reads_as_none() {
    let read: Day = serde_json::from_value(json!({ "date": "2028-01-23", "stops": [
        { "kind": "scenic_cruising", "name": "Panama Canal" } ] }))
    .expect("Scenic cruising without times deserialises");
    assert_eq!(
        read,
        day_of(
            date(2028, 1, 23),
            vec![scenic_stop("Panama Canal", None, None)]
        )
    );
}

/// Proves an unknown field is ignored on a scenic cruising stop, the port after it and their day.
#[test]
fn an_unknown_field_beside_scenic_cruising_is_ignored() {
    for pointer in ["/stops/0", "/stops/1", ""] {
        let mut value = canal_json();
        value
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .expect("The pointer names an object in the canal day")
            .insert("somethingNew".to_owned(), json!(true));
        let day: Day = serde_json::from_value(value).unwrap_or_else(|error| {
            panic!("An unknown field at {pointer:?} MUST be ignored: {error}")
        });
        assert_eq!(day, canal_day());
    }
}

/// Proves scenic cruising with no name fails to deserialise.
#[test]
fn scenic_cruising_without_a_name_fails_to_deserialise() {
    let mut value = canal_json();
    value["stops"][0]
        .as_object_mut()
        .expect("The first stop is an object")
        .remove("name");
    assert!(serde_json::from_value::<Day>(value).is_err());
}

/// Proves a day with an empty list of stops fails to deserialise, for `DayError::NoStops`.
#[test]
fn an_empty_list_of_stops_fails_to_deserialise() {
    assert_refused_because(&example_with("/days/0/stops", json!([])), DayError::NoStops);
}

/// Proves a day at sea beside a port, before it or after it, fails to deserialise.
#[test]
fn at_sea_with_a_port_fails_to_deserialise() {
    let oranjestad = example()["days"][2]["stops"][0].clone();
    for stops in [
        json!([ { "kind": "at_sea" }, oranjestad ]),
        json!([ oranjestad, { "kind": "at_sea" } ]),
    ] {
        assert_refused_because(
            &example_with("/days/1/stops", stops),
            DayError::AtSeaNotAlone,
        );
    }
}

/// Proves a day of two days at sea fails to deserialise.
#[test]
fn two_at_sea_fail_to_deserialise() {
    assert_refused_because(
        &example_with(
            "/days/1/stops",
            json!([ { "kind": "at_sea" }, { "kind": "at_sea" } ]),
        ),
        DayError::AtSeaNotAlone,
    );
}

/// Proves a day with no `stops`, such as one in the flat form a day had before D59, fails to deserialise.
#[test]
fn a_day_without_stops_fails_to_deserialise() {
    for day in [
        json!({ "date": "2028-01-18", "kind": "at_sea" }),
        json!({ "date": "2028-01-18" }),
        json!({ "date": "2028-01-18", "stops": { "kind": "at_sea" } }),
    ] {
        let value = example_with("/days/1", day.clone());
        assert!(
            serde_json::from_value::<Sailing>(value).is_err(),
            "{day} MUST NOT deserialise"
        );
    }
}
