//! The events response's checks: that its events match their sailing, that every event is known
//! and paired, and a day with scenic cruising.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Joy's recorded events are, counting from 0: 0 the departure from Miami; 1 and 2 Nassau's pair;
//! 3 a day at sea; 4 and 5 Cabo Rojo's pair; 6 and 7 Oranjestad's; 8 and 9 Willemstad's; 10 a day
//! at sea; 11 and 12 Falmouth's; 13 a day at sea; 14 the arrival in Miami.

use sailing::{FailureReason, ScenicCruising, Stop};
use serde_json::{Value, json};

use crate::common::{
    Ev, JOY_URLS, World, assert_reads_joy, day, failure_of, joy_days, joy_record, port, remove_at,
    sailings_of, sequence_of, set_at, time,
};

/// Checks that reading `world` fails as an unexpected shape after the three requests.
fn shape_fails(world: &World, what: &str) {
    let fake = world.fake();
    let read = fake.read();
    failure_of(&read, FailureReason::UnexpectedShape);
    assert_eq!(
        fake.urls(),
        JOY_URLS,
        "{what}: the three requests were made"
    );
}

/// Joy's sailing with the days `change` makes of the recorded ones, and the rows' sequence the
/// days encode to, so that only what `change` made can fail.
fn joy_changed(change: impl FnOnce(&mut Vec<Vec<Ev>>)) -> World {
    let mut days = joy_days();
    change(&mut days);
    World::joy_with_days(&days)
}

#[test]
fn an_event_that_does_not_match_the_sailing_is_an_unexpected_shape() {
    let changes: [(&str, &str, Value); 12] = [
        (
            "The first date is not the departure's",
            "/events/0/date",
            json!("2028-02-01T16:00"),
        ),
        (
            "The last date is not the return's",
            "/events/14/date",
            json!("2028-02-10T07:00"),
        ),
        (
            "A date in the middle is a day off",
            "/events/6/date",
            json!("2028-02-05T11:00"),
        ),
        (
            "A day's events have two dates",
            "/events/2/date",
            json!("2028-02-02T15:00"),
        ),
        (
            "A cruising day is not a number",
            "/events/5/cruisingDay",
            json!("four"),
        ),
        (
            "A cruising day is missing a number",
            "/events/3/cruisingDay",
            json!(4),
        ),
        (
            "A cruising day goes back",
            "/events/5/cruisingDay",
            json!(3),
        ),
        (
            "The last cruising day is one too many",
            "/events/14/cruisingDay",
            json!(11),
        ),
        (
            "Two events share an order",
            "/events/7/eventOrder",
            json!(7),
        ),
        (
            "An order is not a number",
            "/events/7/eventOrder",
            json!("eight"),
        ),
        ("A date has no time", "/events/7/date", json!("2028-02-04")),
        (
            "A date has a space for its T",
            "/events/7/date",
            json!("2028-02-04 20:00"),
        ),
    ];
    for (what, pointer, value) in changes {
        let mut world = World::joy();
        set_at(&mut world.events, pointer, value);
        shape_fails(&world, what);
    }
}

#[test]
fn an_event_with_a_field_missing_is_an_unexpected_shape() {
    for field in ["eventOrder", "date", "cruisingDay", "event"] {
        let mut world = World::joy();
        remove_at(&mut world.events, &format!("/events/7/{field}"));
        shape_fails(&world, field);
    }
}

#[test]
fn events_of_the_wrong_shape_are_an_unexpected_shape() {
    for pointer in ["/events", "/packageId", "/itineraryCode"] {
        let mut world = World::joy();
        remove_at(&mut world.events, pointer);
        shape_fails(&world, pointer);
    }
    let mut empty = World::joy();
    set_at(&mut empty.events, "/events", json!([]));
    shape_fails(&empty, "An empty list of events");
    let mut not_a_list = World::joy();
    set_at(&mut not_a_list.events, "/events", json!({}));
    shape_fails(&not_a_list, "Events that are not a list");
}

#[test]
fn events_for_another_package_or_itinerary_are_an_unexpected_shape() {
    for (pointer, value) in [
        ("/packageId", json!("27216625")),
        ("/packageId", json!(27_216_625)),
        ("/itineraryCode", json!("JOY9MIANASCBRORJWILFMHMIB")),
        ("/itineraryCode", json!("PEARL12PHLPHISLUBGIANUSJUPOPPHL")),
    ] {
        let mut world = World::joy();
        set_at(&mut world.events, pointer, value);
        shape_fails(&world, pointer);
    }
}

#[test]
fn a_numeric_package_is_read_as_text() {
    let mut world = World::joy();
    set_at(&mut world.events, "/packageId", json!(27_216_624));
    assert_reads_joy(&world.fake(), 3);
}

#[test]
fn events_are_read_in_event_order_whatever_the_order_of_the_list() {
    let mut world = World::joy();
    world.events["events"]
        .as_array_mut()
        .expect("Events")
        .reverse();
    assert_reads_joy(&world.fake(), 3);
}

#[test]
fn events_that_do_not_encode_to_the_sailings_sequence_are_an_unexpected_shape() {
    for sequence in [
        "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIX",
        "MIANASNASATSEACBRCBRORJORJWILWILATSEAFMHFMHATSEAMIA",
        "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA2",
        "MIANAS2ATSEACBR2ORJ2WIL2ATSEA2FMH2ATSEAMIA",
        "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2MIA",
        "",
    ] {
        let mut world = World::joy();
        for row in world.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("Rows")
        {
            row["sailingEventSequence"] = json!(sequence);
        }
        shape_fails(&world, sequence);
    }
}

#[test]
fn joys_events_encode_to_the_recorded_sequence() {
    let world = World::joy();
    assert_eq!(
        sequence_of(&world.events),
        "MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA",
        "The contract's encoding of Joy's 15 events"
    );
}

#[test]
fn an_unknown_event_is_an_unexpected_shape() {
    for kind in ["PORT", "LAND_TOUR", "TENDER", "OVERNIGHT", ""] {
        // As the only event of the day.
        let alone = joy_changed(|days| {
            days[1] = vec![Ev::Other(kind, "NAS", "Nassau, Bahamas", "07:00")];
        });
        shape_fails(&alone, kind);
        // Between a port's pair.
        let between = joy_changed(|days| {
            days[3] = vec![
                Ev::Arr("CBR", "Cabo Rojo, Dominican Republic", "09:00"),
                Ev::Other(kind, "CBR", "Cabo Rojo, Dominican Republic", "10:00"),
                Ev::Dep("CBR", "Cabo Rojo, Dominican Republic", "16:00"),
            ];
        });
        shape_fails(&between, kind);
    }
}

#[test]
fn an_unpaired_arrival_or_departure_is_an_unexpected_shape() {
    let cases: [(&str, Vec<Ev>, usize); 9] = [
        (
            "An arrival alone on a middle day",
            vec![Ev::Arr("NAS", "Nassau, Bahamas", "07:00")],
            1,
        ),
        (
            "A departure alone on a middle day",
            vec![Ev::Dep("NAS", "Nassau, Bahamas", "15:00")],
            1,
        ),
        (
            "A pair of two ports",
            vec![
                Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
                Ev::Dep("CBR", "Nassau, Bahamas", "15:00"),
            ],
            1,
        ),
        (
            "A pair of two titles",
            vec![
                Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
                Ev::Dep("NAS", "Nassau", "15:00"),
            ],
            1,
        ),
        (
            "A pair in the wrong order",
            vec![
                Ev::Dep("NAS", "Nassau, Bahamas", "15:00"),
                Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
            ],
            1,
        ),
        (
            "A pair with no title",
            vec![Ev::Arr("NAS", "", "07:00"), Ev::Dep("NAS", "", "15:00")],
            1,
        ),
        (
            "A pair that is not adjacent",
            vec![
                Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
                Ev::Scenic("PCN", "Panama Canal", "10:00"),
                Ev::Dep("NAS", "Nassau, Bahamas", "15:00"),
            ],
            1,
        ),
        (
            "A first day that is a lone arrival",
            vec![Ev::Arr("MIA", "Miami, Florida", "16:00")],
            0,
        ),
        (
            "A last day that is a lone departure",
            vec![Ev::Dep("MIA", "Miami, Florida", "07:00")],
            9,
        ),
    ];
    for (what, events, index) in cases {
        let world = joy_changed(|days| days[index] = events);
        shape_fails(&world, what);
    }
}

#[test]
fn a_day_at_sea_is_the_days_only_event() {
    let beside_a_port = joy_changed(|days| {
        days[1] = vec![
            Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
            Ev::Dep("NAS", "Nassau, Bahamas", "15:00"),
            Ev::Sea,
        ];
    });
    shape_fails(&beside_a_port, "A day at sea after a port");
    let before_a_port = joy_changed(|days| {
        days[1] = vec![
            Ev::Sea,
            Ev::Arr("NAS", "Nassau, Bahamas", "07:00"),
            Ev::Dep("NAS", "Nassau, Bahamas", "15:00"),
        ];
    });
    shape_fails(&before_a_port, "A day at sea before a port");
    let twice = joy_changed(|days| days[2] = vec![Ev::Sea, Ev::Sea]);
    shape_fails(&twice, "Two days at sea in one day");
    let beside_scenic = joy_changed(|days| {
        days[2] = vec![Ev::Sea, Ev::Scenic("PCN", "Panama Canal", "06:00")];
    });
    shape_fails(&beside_scenic, "A day at sea beside scenic cruising");
}

/// Joy's record with the day `index` (counted from 0) changed to these stops.
fn joy_record_with(index: usize, stops: Vec<Stop>) -> sailing::Sailing {
    let mut record = joy_record();
    let on = record.days[index].date().to_string();
    record.days[index] = day(&on, stops);
    record
}

/// The scenic cruising `Panama Canal` that starts at `start` and has no end.
fn canal(start: &str) -> Stop {
    Stop::ScenicCruising(ScenicCruising {
        name: "Panama Canal".to_owned(),
        start: Some(time(start)),
        end: None,
    })
}

/// Cabo Rojo's stop, as the recorded sailing has it.
fn cabo_rojo() -> Stop {
    port(
        "Cabo Rojo, Dominican Republic",
        Some("09:00"),
        Some("16:00"),
    )
}

#[test]
fn a_scenic_day_is_scenic_cruising_with_its_start_and_no_end_then_the_port() {
    let world = joy_changed(|days| {
        days[3] = vec![
            Ev::Scenic("PCN", "Panama Canal", "06:00"),
            Ev::Arr("CBR", "Cabo Rojo, Dominican Republic", "09:00"),
            Ev::Dep("CBR", "Cabo Rojo, Dominican Republic", "16:00"),
        ];
    });
    let fake = world.fake();
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record_with(3, vec![canal("06:00"), cabo_rojo()])],
        "The scenic cruising first, in the order the events list them"
    );
    assert_eq!(fake.count(), 3, "The three requests");
}

#[test]
fn scenic_cruising_after_a_port_comes_after_it() {
    let world = joy_changed(|days| {
        days[3] = vec![
            Ev::Arr("CBR", "Cabo Rojo, Dominican Republic", "09:00"),
            Ev::Dep("CBR", "Cabo Rojo, Dominican Republic", "16:00"),
            Ev::Scenic("PCN", "Panama Canal", "17:30"),
        ];
    });
    let read = world.fake().read();
    assert_eq!(
        sailings_of(&read),
        [joy_record_with(3, vec![cabo_rojo(), canal("17:30")])],
        "The port, then the scenic cruising"
    );
}

#[test]
fn scenic_cruising_can_be_a_days_only_stop() {
    let world = joy_changed(|days| days[2] = vec![Ev::Scenic("PCN", "Panama Canal", "06:00")]);
    let read = world.fake().read();
    assert_eq!(
        sailings_of(&read),
        [joy_record_with(2, vec![canal("06:00")])],
        "A day of scenic cruising alone"
    );
}

#[test]
fn scenic_cruising_with_no_title_is_an_unexpected_shape() {
    let mut world = joy_changed(|days| days[2] = vec![Ev::Scenic("PCN", "Panama Canal", "06:00")]);
    // The days are Miami (0), Nassau's pair (1, 2), then the scenic event (3).
    remove_at(&mut world.events, "/events/3/title");
    shape_fails(&world, "Scenic cruising with no title");
}

#[test]
fn a_scenic_event_the_sequence_does_not_hold_is_an_unexpected_shape() {
    let mut world = joy_changed(|days| days[2] = vec![Ev::Scenic("PCN", "Panama Canal", "06:00")]);
    // The rows keep the recorded sequence, which has no `PCN` and has a day at sea in its place.
    let recorded = World::joy().sailings;
    world.sailings = recorded;
    shape_fails(&world, "A sequence that does not hold the scenic event");
}

#[test]
fn scenic_cruising_with_no_port_code_adds_nothing_to_the_sequence() {
    let world = joy_changed(|days| {
        days[2] = vec![
            Ev::Scenic("", "Panama Canal", "06:00"),
            Ev::Scenic("", "Panama Canal", "10:00"),
        ];
    });
    assert_eq!(
        sequence_of(&world.events),
        "MIANAS2CBR2ORJ2WIL2ATSEAFMH2ATSEAMIA",
        "Two scenic events with no code neither make a run nor split one"
    );
    let read = world.fake().read();
    assert_eq!(
        sailings_of(&read),
        [joy_record_with(2, vec![canal("06:00"), canal("10:00")])],
        "Both scenic stops, in order"
    );
}

#[test]
fn an_arrival_or_departure_with_no_port_code_is_an_unexpected_shape() {
    let pair = joy_changed(|days| {
        days[1] = vec![
            Ev::Arr("", "Nassau, Bahamas", "07:00"),
            Ev::Dep("", "Nassau, Bahamas", "15:00"),
        ];
    });
    shape_fails(&pair, "A pair with no port code");
    let first = joy_changed(|days| days[0] = vec![Ev::Dep("", "Miami, Florida", "16:00")]);
    shape_fails(&first, "A first departure with no port code");
}

#[test]
fn an_overnight_is_an_unexpected_shape() {
    // An overnight is an arrival on one day and its departure on the next. It is not a pair of one
    // day, so each of its events is unpaired.
    let world = joy_changed(|days| {
        days[1] = vec![Ev::Arr("NAS", "Nassau, Bahamas", "07:00")];
        days[2] = vec![Ev::Dep("NAS", "Nassau, Bahamas", "15:00")];
    });
    shape_fails(&world, "An overnight");
}
