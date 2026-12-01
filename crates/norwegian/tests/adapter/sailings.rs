//! The sailings response's checks: its shape, a sailing's nights, the search's months, the order
//! of the sailings, and the same sailing twice.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use sailing::{FailureReason, Stop};
use serde_json::json;

use crate::common::{
    JOY_CODE, JOY_EVENTS_URL, JOY_PACKAGE, JOY_SAILINGS_URL, Reply, SEARCH_URL, World,
    assert_fails, assert_reads_joy, events_body, failure_of, itinerary_n, joy_days, joy_record,
    plus, remove_at, row, sailings_body, sailings_of, search_of, sequence_of, set_at,
    standard_days,
};

/// The events URL of a sailing of Joy's itinerary.
fn events_url(package: &str) -> String {
    format!("https://www.ncl.com/api/vacations/events/{JOY_CODE}/package/{package}")
}

/// A second sailing of Joy's itinerary, 9 nights from `start`: its rows (one for each room) and
/// its events.
fn second_sailing(
    sail_id: &str,
    package: &str,
    start: &str,
) -> (Vec<serde_json::Value>, serde_json::Value) {
    let events = events_body(JOY_CODE, package, start, &standard_days(9));
    let sequence = sequence_of(&events);
    let end = plus(start, 9);
    let rows = ["INSIDE", "BALCONY"]
        .iter()
        .map(|room| row(sail_id, package, start, &end, &sequence, room))
        .collect();
    (rows, events)
}

#[test]
fn a_sailing_outside_the_months_is_dropped_with_no_events_call() {
    let mut world = World::joy();
    let (rows, _) = second_sailing("63722", "27216625", "2028-02-10");
    world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows")
        .extend(rows);
    let fake = world.fake();
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record()],
        "The January sailing is read"
    );
    assert_eq!(
        read.dropped_outside_months, 1,
        "One distinct sailing is dropped, though it has two rows"
    );
    assert_eq!(
        fake.urls(),
        [SEARCH_URL, JOY_SAILINGS_URL, JOY_EVENTS_URL],
        "No events call for the February sailing"
    );
}

#[test]
fn a_sailing_departing_in_another_year_or_month_is_dropped() {
    for start in ["2027-01-31", "2028-02-01", "2028-12-31", "2029-01-15"] {
        let mut world = World::joy();
        let (rows, _) = second_sailing("63722", "27216625", start);
        world.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("Rows")
            .extend(rows);
        let fake = world.fake();
        let read = fake.read();
        assert_eq!(
            sailings_of(&read),
            [joy_record()],
            "{start} is not in January 2028"
        );
        assert_eq!(read.dropped_outside_months, 1, "{start} is counted");
        assert_eq!(fake.count(), 3, "No events call for {start}");
    }
}

#[test]
fn an_itinerary_left_with_no_sailing_in_the_months_is_an_unexpected_shape() {
    let mut world = World::joy();
    let (rows, _) = second_sailing("63722", "27216625", "2028-02-10");
    world.sailings = sailings_body(JOY_CODE, &rows);
    let fake = world.fake();
    assert_fails(&fake, FailureReason::UnexpectedShape, 2);
    assert_eq!(
        fake.urls(),
        [SEARCH_URL, JOY_SAILINGS_URL],
        "No events call"
    );
}

#[test]
fn a_sailings_response_with_no_rows_is_an_unexpected_shape() {
    let mut world = World::joy();
    world.sailings = sailings_body(JOY_CODE, &[]);
    assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_sailings_response_for_another_itinerary_is_an_unexpected_shape() {
    for code in [
        "JOY9MIANASCBRORJWILFMHMIB",
        "PEARL12PHLPHISLUBGIANUSJUPOPPHL",
        "",
    ] {
        let mut world = World::joy();
        set_at(&mut world.sailings, "/itineraryCode", json!(code));
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
    }
    let mut world = World::joy();
    remove_at(&mut world.sailings, "/itineraryCode");
    assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_sailings_response_of_the_wrong_shape_is_an_unexpected_shape() {
    for pointer in [
        "/pricingStateRooms",
        "/pricingStateRooms/0/sailId",
        "/pricingStateRooms/0/packageId",
        "/pricingStateRooms/0/sailStartDate",
        "/pricingStateRooms/0/sailEndDate",
        "/pricingStateRooms/0/sailingEventSequence",
    ] {
        let mut world = World::joy();
        remove_at(&mut world.sailings, pointer);
        let fake = world.fake();
        let read = fake.read();
        failure_of(&read, FailureReason::UnexpectedShape);
        assert_eq!(fake.count(), 2, "{pointer}: no events call");
    }
    let mut world = World::joy();
    set_at(&mut world.sailings, "/pricingStateRooms", json!({}));
    assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_date_that_is_not_a_date_is_an_unexpected_shape() {
    for (field, value) in [
        ("sailStartDate", "not a date"),
        ("sailStartDate", "2028-13-31T00:00"),
        ("sailStartDate", "2028-02-30T00:00"),
        ("sailEndDate", "tomorrow"),
        ("sailEndDate", ""),
    ] {
        let mut world = World::joy();
        for row in world.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("Rows")
        {
            row[field] = json!(value);
        }
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
    }
}

#[test]
fn rows_of_one_sail_id_that_disagree_are_an_unexpected_shape() {
    for (field, value) in [
        ("packageId", json!("27216625")),
        ("sailStartDate", json!("2028-01-30T00:00")),
        ("sailEndDate", json!("2028-02-10T00:00")),
        (
            "sailingEventSequence",
            json!("MIANAS2ATSEACBR2ORJ2WIL2ATSEAFMH2ATSEAMIA2"),
        ),
    ] {
        let mut world = World::joy();
        world.sailings["pricingStateRooms"][3][field] = value;
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
    }
}

#[test]
fn a_numeric_sail_id_and_package_read_as_text() {
    let mut world = World::joy();
    for row in world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows")
    {
        row["sailId"] = json!(63721);
        row["packageId"] = json!(27_216_624);
    }
    assert_reads_joy(&world.fake(), 3);
}

#[test]
fn a_sailing_dropped_outside_the_months_is_not_checked_for_nights() {
    let mut world = World::joy();
    let (mut rows, _) = second_sailing("63722", "27216625", "2028-02-10");
    for row in &mut rows {
        row["sailEndDate"] = json!("2028-02-25T00:00");
    }
    world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows")
        .extend(rows);
    let fake = world.fake();
    let read = fake.read();
    assert_eq!(
        sailings_of(&read),
        [joy_record()],
        "A sailing that is not the search's does not fail it"
    );
    assert_eq!(
        read.dropped_outside_months, 1,
        "The February sailing is dropped"
    );
}

#[test]
fn a_sailing_date_with_a_time_of_day_is_an_unexpected_shape() {
    for (key, value) in [
        ("sailStartDate", "2028-01-31T12:00"),
        ("sailEndDate", "2028-02-09T07:00"),
        ("sailStartDate", "2028-01-31"),
    ] {
        let mut world = World::joy();
        for row in world.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("Rows")
        {
            row[key] = json!(value);
        }
        let fake = world.fake();
        let read = assert_fails(&fake, FailureReason::UnexpectedShape, 2);
        assert!(
            failure_of(&read, FailureReason::UnexpectedShape)
                .detail
                .contains("T00:00"),
            "{key} {value}: the detail names the placeholder"
        );
    }
}

#[test]
fn nights_that_do_not_match_the_dates_are_an_unexpected_shape_before_the_events_call() {
    for end in ["2028-02-08", "2028-02-10", "2028-01-31", "2028-01-01"] {
        let mut world = World::joy();
        for row in world.sailings["pricingStateRooms"]
            .as_array_mut()
            .expect("Rows")
        {
            row["sailEndDate"] = json!(format!("{end}T00:00"));
        }
        let fake = world.fake();
        assert_fails(&fake, FailureReason::UnexpectedShape, 2);
        assert_eq!(
            fake.urls(),
            [SEARCH_URL, JOY_SAILINGS_URL],
            "{end}: no events call"
        );
    }
}

#[test]
fn the_sailings_are_read_in_the_order_each_sail_id_first_appears() {
    // The later sailing's rows come first, and the rows of the two interleave.
    let mut world = World::joy_with_days(&joy_days());
    let (later, later_events) = second_sailing("63700", "27216600", "2028-01-12");
    let joy_rows = world.sailings["pricingStateRooms"]
        .as_array()
        .expect("Rows")
        .clone();
    let mut rows = vec![joy_rows[0].clone(), later[0].clone()];
    rows.extend(joy_rows[1..3].iter().cloned());
    rows.push(later[1].clone());
    world.sailings = sailings_body(JOY_CODE, &rows);
    let fake = world.fake();
    fake.route(&events_url("27216600"), Reply::json(&later_events));
    let read = fake.read();
    let departures: Vec<String> = sailings_of(&read)
        .iter()
        .map(|sailing| sailing.departure.to_string())
        .collect();
    assert_eq!(
        departures,
        ["2028-01-31", "2028-01-12"],
        "The records are in the order the sail ids first appear, not in date order"
    );
    assert_eq!(
        fake.urls(),
        [
            SEARCH_URL.to_owned(),
            JOY_SAILINGS_URL.to_owned(),
            events_url(JOY_PACKAGE),
            events_url("27216600")
        ],
        "One events call for each sailing, in that order"
    );
    let plain = &sailings_of(&read)[1];
    assert_eq!(plain.days.len(), 10, "The plain cruise has 10 days");
    assert_eq!(
        plain.days[1].stops(),
        [Stop::AtSea],
        "Its second day is at sea"
    );
}

#[test]
fn two_sailings_of_one_itinerary_are_both_read_and_a_new_sail_id_is_a_new_sailing() {
    let mut world = World::joy();
    let (rows, second) = second_sailing("63722", "27216625", "2028-01-12");
    world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows")
        .extend(rows);
    let fake = world.fake();
    fake.route(&events_url("27216625"), Reply::json(&second));
    let read = fake.read();
    assert_eq!(
        sailings_of(&read).len(),
        2,
        "Both sailings: {:?}",
        read.result
    );
    assert_eq!(read.dropped_outside_months, 0, "None dropped");
}

#[test]
fn the_same_ship_and_departure_twice_is_an_unexpected_shape() {
    // Two itineraries on Norwegian Joy departing on the same day.
    let mut copy = search_of(&[JOY_CODE])["itineraries"][0].clone();
    copy["code"] = json!("JOY9COPYMIANASCBRORJWILFMHMIA");
    copy["packageId"] = json!("27216699");
    let mut search = search_of(&[JOY_CODE]);
    search["itineraries"]
        .as_array_mut()
        .expect("A list")
        .push(copy);
    search["total"] = json!(2);
    let world = World::joy();
    let fake = world.fake();
    fake.route(SEARCH_URL, Reply::json(&search));
    let copy_code = "JOY9COPYMIANASCBRORJWILFMHMIA";
    let events = events_body(copy_code, "27216699", "2028-01-31", &joy_days());
    let rows: Vec<serde_json::Value> = ["INSIDE", "BALCONY"]
        .iter()
        .map(|room| {
            row(
                "63799",
                "27216699",
                "2028-01-31",
                "2028-02-09",
                &sequence_of(&events),
                room,
            )
        })
        .collect();
    fake.route(
        &format!("https://www.ncl.com/api/vacations/sailings/{copy_code}?dates=Jan-2028"),
        Reply::json(&sailings_body(copy_code, &rows)),
    );
    fake.route(
        &format!("https://www.ncl.com/api/vacations/events/{copy_code}/package/27216699"),
        Reply::json(&events),
    );
    let read = fake.read();
    failure_of(&read, FailureReason::UnexpectedShape);
    assert_eq!(
        fake.count(),
        4,
        "The duplicate is caught before its events call, after 4 requests"
    );
}

#[test]
fn the_same_departure_on_another_ship_is_another_sailing() {
    let mut other = itinerary_n(0);
    other["code"] = json!("TEST00");
    let sailings = sailings_body(
        "TEST00",
        &[row(
            "81",
            "7000",
            "2028-01-31",
            "2028-02-09",
            &sequence_of(&events_body(
                "TEST00",
                "7000",
                "2028-01-31",
                &standard_days(9),
            )),
            "INSIDE",
        )],
    );
    let mut search = search_of(&[JOY_CODE]);
    search["itineraries"]
        .as_array_mut()
        .expect("A list")
        .push(other);
    search["total"] = json!(2);
    let fake = World::joy().fake();
    fake.route(SEARCH_URL, Reply::json(&search));
    fake.route(
        "https://www.ncl.com/api/vacations/sailings/TEST00?dates=Jan-2028",
        Reply::json(&sailings),
    );
    fake.route(
        "https://www.ncl.com/api/vacations/events/TEST00/package/7000",
        Reply::json(&events_body(
            "TEST00",
            "7000",
            "2028-01-31",
            &standard_days(9),
        )),
    );
    let read = fake.read();
    let sailings = sailings_of(&read);
    assert_eq!(sailings.len(), 2, "Both ships' sailings: {:?}", read.result);
    assert_eq!(sailings[1].ship, "Norwegian Test 0", "The second ship");
}
