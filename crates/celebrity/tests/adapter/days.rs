//! How a sailing's days are read: the sailing's own list, one stop for each entry, the times, and
//! each shape of day the adapter refuses as an unexpected shape rather than guess. Each variant is
//! built from the recorded response by changing one thing.
//!
//! In the recorded response, cruise 0 is the Eclipse `EC12D059` sailing, whose day 4 (index 3) is
//! Oranjestad, Aruba, a `PORT` day with one `DOCKED` entry; days 2 and 3 are days at sea; and
//! cruise 3 is the `AT11C026` sailing, whose day 7 (index 6) is the `MULTI_PORT` day.

use sailing::{FailureReason, Stop};
use serde_json::{Value, json};

use crate::common::{
    FakeFetch, assert_variant_fails, date, days_mut, eclipse_day_mut, port, read_body,
    recorded_days, remove_at, set_at, time,
};

const ECLIPSE_DAY_4: &str = "/data/cruiseSearch/results/cruises/0/sailings/0/itinerary/days/3";
const PANAMA_DAY_7: &str = "/data/cruiseSearch/results/cruises/3/sailings/0/itinerary/days/6";

/// The first sailing's `n`th day (from 1), as read after a change to the recorded response.
fn eclipse_stops(value: &Value, number: usize) -> Vec<Stop> {
    read_body(value)[0].days[number - 1].stops().to_vec()
}

fn dock(activity: &str, arrival: &str, departure: &str, code: &str, name: &str) -> Value {
    json!({
        "activity": activity, "arrivalTime": arrival, "departureTime": departure,
        "port": { "code": code, "name": name, "region": null }
    })
}

#[test]
fn a_port_with_both_times_null_is_a_port_with_none_and_none() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/arrivalTime"),
        Value::Null,
    );
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/departureTime"),
        Value::Null,
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad, Aruba", None, None)]
    );
}

#[test]
fn a_port_with_one_time_null_keeps_the_other() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/arrivalTime"),
        Value::Null,
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad, Aruba", None, Some("23:00"))]
    );
}

#[test]
fn a_time_is_read_as_hours_and_minutes_when_its_seconds_are_zero() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/arrivalTime"),
        json!("00:00:00"),
    );
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/departureTime"),
        json!("23:59:00"),
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad, Aruba", Some("00:00"), Some("23:59"))]
    );
}

#[test]
fn a_day_at_sea_is_one_stop_at_sea() {
    let value = recorded_days();
    assert_eq!(eclipse_stops(&value, 2), [Stop::AtSea]);
    assert_eq!(eclipse_stops(&value, 3), [Stop::AtSea]);
}

#[test]
fn a_region_of_null_gives_the_name_alone() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/port/region"),
        Value::Null,
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad", Some("08:00"), Some("23:00"))]
    );
}

#[test]
fn an_empty_region_gives_the_name_alone() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/port/region"),
        json!(""),
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad", Some("08:00"), Some("23:00"))]
    );
}

#[test]
fn a_name_and_a_region_are_joined_with_a_comma_and_a_space() {
    let value = recorded_days();
    assert_eq!(
        eclipse_stops(&value, 8),
        [port(
            "Philipsburg, St. Maarten",
            Some("07:00"),
            Some("16:00")
        )]
    );
}

#[test]
fn a_scenic_cruising_alone_on_a_cruising_day_is_one_scenic_cruising() {
    let mut value = recorded_days();
    let panama = value.pointer_mut(PANAMA_DAY_7).expect("The Panama day");
    panama["type"] = json!("CRUISING");
    panama["ports"] = json!([dock(
        "CRUISING",
        "06:00:00",
        "15:00:00",
        "PTY",
        "Panama Canal (Cruising)"
    )]);
    let stops = read_body(&value)[3].days[6].stops().to_vec();
    assert_eq!(stops.len(), 1);
    assert!(matches!(
        &stops[0],
        Stop::ScenicCruising(one)
            if one.name == "Panama Canal (Cruising)"
                && one.start == Some(time("06:00"))
                && one.end == Some(time("15:00"))
    ));
}

#[test]
fn a_scenic_cruising_with_no_times_has_none_and_none() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{PANAMA_DAY_7}/ports/0/arrivalTime"),
        Value::Null,
    );
    set_at(
        &mut value,
        &format!("{PANAMA_DAY_7}/ports/0/departureTime"),
        Value::Null,
    );
    let stops = read_body(&value)[3].days[6].stops().to_vec();
    assert!(matches!(
        &stops[0],
        Stop::ScenicCruising(one) if one.start.is_none() && one.end.is_none()
    ));
}

#[test]
fn the_embark_docked_tendered_and_debark_activities_are_ports() {
    let mut value = recorded_days();
    for (day, activity) in [(3, "DOCKED"), (4, "TENDERED"), (5, "DEBARK"), (7, "EMBARK")] {
        set_at(
            &mut value,
            &format!(
                "/data/cruiseSearch/results/cruises/0/sailings/0/itinerary/days/{day}/ports/0/activity"
            ),
            json!(activity),
        );
    }
    let read = &read_body(&value)[0];
    for day in [4, 5, 6, 8] {
        assert!(
            matches!(read.days[day - 1].stops(), [Stop::Port(_)]),
            "Day {day} is a port"
        );
    }
}

#[test]
fn the_days_are_the_sailings_own_not_the_master_sailings() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        &format!("{ECLIPSE_DAY_4}/ports/0/arrivalTime"),
        json!("09:30:00"),
    );
    let master =
        "/data/cruiseSearch/results/cruises/0/masterSailing/itinerary/days/3/ports/0/arrivalTime";
    assert_eq!(
        value.pointer(master).and_then(Value::as_str),
        Some("08:00:00"),
        "Only the sailing's copy changed"
    );
    assert_eq!(
        eclipse_stops(&value, 4),
        [port("Oranjestad, Aruba", Some("09:30"), Some("23:00"))]
    );
}

#[test]
fn a_change_to_the_master_sailings_days_changes_no_record() {
    let mut value = recorded_days();
    let master = "/data/cruiseSearch/results/cruises/0/masterSailing/itinerary/days";
    set_at(
        &mut value,
        master,
        json!([{ "number": 7, "type": "NONSENSE", "ports": [] }]),
    );
    assert_eq!(read_body(&value), read_body(&recorded_days()));
}

#[test]
fn a_gap_in_the_day_numbers_is_an_unexpected_shape() {
    let failure = assert_variant_fails(
        |value| {
            days_mut(value, 0).remove(3);
        },
        FailureReason::UnexpectedShape,
    );
    assert_ne!(failure.detail, "");
}

#[test]
fn a_repeated_day_number_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/number"), json!(3)),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn days_that_do_not_start_at_1_are_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            days_mut(value, 0).remove(0);
        },
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| {
            for (index, one) in days_mut(value, 0).iter_mut().enumerate() {
                one["number"] = json!(index + 2);
            }
        },
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| {
            for (index, one) in days_mut(value, 0).iter_mut().enumerate() {
                one["number"] = json!(index);
            }
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn days_out_of_order_are_an_unexpected_shape() {
    assert_variant_fails(
        |value| days_mut(value, 0).swap(3, 4),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_number_that_is_not_a_number_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/number"), json!("4")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_sailing_with_no_days_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| days_mut(value, 0).clear(),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_bad_time_is_an_unexpected_shape() {
    for bad in [
        json!("08:00:30"),
        json!("8:00"),
        json!("08:00"),
        json!("25:00:00"),
        json!("08:60:00"),
        json!("08:00:60"),
        json!("0800"),
        json!("noon"),
        json!(""),
        json!(800),
        json!(true),
        json!(["08:00:00"]),
    ] {
        for field in ["arrivalTime", "departureTime"] {
            let pointer = format!("{ECLIPSE_DAY_4}/ports/0/{field}");
            assert_variant_fails(
                |value| set_at(value, &pointer, bad.clone()),
                FailureReason::UnexpectedShape,
            );
        }
    }
}

#[test]
fn a_bad_time_on_a_scenic_cruising_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            set_at(
                value,
                &format!("{PANAMA_DAY_7}/ports/0/arrivalTime"),
                json!("6:00:00"),
            );
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_at_sea_with_a_time_is_an_unexpected_shape() {
    for field in ["arrivalTime", "departureTime"] {
        assert_variant_fails(
            |value| {
                eclipse_day_mut(value, 1)["ports"][0][field] = json!("08:00:00");
            },
            FailureReason::UnexpectedShape,
        );
    }
}

#[test]
fn a_day_at_sea_beside_another_entry_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let extra = dock("DOCKED", "08:00:00", "17:00:00", "AUA", "Oranjestad");
            let sea = eclipse_day_mut(value, 1);
            sea["ports"].as_array_mut().expect("Ports").push(extra);
            sea["type"] = json!("MULTI_PORT");
        },
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| {
            let extra = dock("DOCKED", "08:00:00", "17:00:00", "AUA", "Oranjestad");
            eclipse_day_mut(value, 1)["ports"]
                .as_array_mut()
                .expect("Ports")
                .push(extra);
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_at_sea_twice_in_one_day_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let sea = eclipse_day_mut(value, 1);
            let again = sea["ports"][0].clone();
            sea["ports"].as_array_mut().expect("Ports").push(again);
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_at_sea_beside_a_port_in_a_multi_port_day_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let panama = value.pointer_mut(PANAMA_DAY_7).expect("The Panama day");
            panama["ports"][0]["port"]["code"] = json!("ASE");
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_at_sea_on_a_port_day_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| eclipse_day_mut(value, 1)["type"] = json!("PORT"),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_at_sea_that_is_not_the_cruising_activity_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| eclipse_day_mut(value, 1)["ports"][0]["activity"] = json!("DOCKED"),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn an_unknown_day_type_is_an_unexpected_shape() {
    for kind in ["TRANSIT", "port", "", "ANCHORED"] {
        assert_variant_fails(
            |value| set_at(value, &format!("{ECLIPSE_DAY_4}/type"), json!(kind)),
            FailureReason::UnexpectedShape,
        );
    }
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/type"), Value::Null),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn an_unknown_activity_is_an_unexpected_shape() {
    for activity in ["ANCHORED", "docked", "", "OVERNIGHT"] {
        assert_variant_fails(
            |value| {
                set_at(
                    value,
                    &format!("{ECLIPSE_DAY_4}/ports/0/activity"),
                    json!(activity),
                );
            },
            FailureReason::UnexpectedShape,
        );
    }
}

#[test]
fn an_empty_ports_list_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/ports"), json!([])),
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| set_at(value, &format!("{PANAMA_DAY_7}/ports"), json!([])),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_port_day_with_two_entries_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let again = value
                .pointer(&format!("{ECLIPSE_DAY_4}/ports/0"))
                .expect("A port")
                .clone();
            value
                .pointer_mut(&format!("{ECLIPSE_DAY_4}/ports"))
                .and_then(Value::as_array_mut)
                .expect("Ports")
                .push(again);
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_multi_port_day_with_one_entry_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| remove_at(value, &format!("{PANAMA_DAY_7}/ports/1")),
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/type"), json!("MULTI_PORT")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_cruising_day_that_holds_a_port_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{ECLIPSE_DAY_4}/type"), json!("CRUISING")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_cruising_day_with_two_entries_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{PANAMA_DAY_7}/type"), json!("CRUISING")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_port_day_holding_a_scenic_cruising_and_a_port_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| set_at(value, &format!("{PANAMA_DAY_7}/type"), json!("PORT")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn an_empty_or_missing_stop_name_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            set_at(
                value,
                &format!("{ECLIPSE_DAY_4}/ports/0/port/name"),
                json!(""),
            );
        },
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| remove_at(value, &format!("{ECLIPSE_DAY_4}/ports/0/port/name")),
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| {
            set_at(
                value,
                &format!("{PANAMA_DAY_7}/ports/0/port/name"),
                json!(""),
            );
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_port_with_no_port_object_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| remove_at(value, &format!("{ECLIPSE_DAY_4}/ports/0/port")),
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_day_problem_in_a_later_cruise_fails_the_whole_read() {
    let failure = assert_variant_fails(
        |value| {
            set_at(
                value,
                &format!("{PANAMA_DAY_7}/ports/1/activity"),
                json!("ANCHORED"),
            );
        },
        FailureReason::UnexpectedShape,
    );
    assert_ne!(failure.detail, "");
}

#[test]
fn the_day_dates_follow_the_start_date_of_the_sailing() {
    let mut value = recorded_days();
    set_at(
        &mut value,
        "/data/cruiseSearch/results/cruises/0/sailings/0/startDate",
        json!("2028-01-30"),
    );
    let read = &read_body(&value)[0];
    assert_eq!(read.departure, date("2028-01-30"));
    assert_eq!(read.days[0].date(), date("2028-01-30"));
    assert_eq!(read.days[1].date(), date("2028-01-31"));
    assert_eq!(read.days[2].date(), date("2028-02-01"));
    assert_eq!(read.days[12].date(), date("2028-02-11"));
}

#[test]
fn the_same_response_read_again_gives_the_same_records() {
    let fetch = FakeFetch::serving(&recorded_days());
    let first = crate::common::read_terrys_search(&fetch).expect("The search reads");
    let second = crate::common::read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(first, second);
}
