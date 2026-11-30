//! The two checks on each sailing that D61 first left out: its own itinerary code is its cruise's,
//! and its cruise's nights equal its days less one. Each variant is built from the recorded
//! response by changing one thing.
//!
//! In the recorded response, cruise 0 is the Eclipse `EC12D059` sailing of 2028-01-17, 12 nights
//! and 13 days, and cruise 3 is the Ascent `AT11C026` sailing of 2028-01-03, 11 nights and 12 days,
//! whose day 7 holds two stops.

use sailing::FailureReason;
use serde_json::json;

use crate::common::{
    FakeFetch, assert_fails_after, assert_variant_fails, days_mut, page_of, read_body,
    recorded_days, sailing_mut, set_nights_and_days,
};

#[test]
fn every_recorded_sailing_has_its_cruises_code_and_nights_one_less_than_its_days() {
    let value = recorded_days();
    let sailings = read_body(&value);
    assert_eq!(sailings.len(), 6);
    for (sailing, nights) in sailings.iter().zip([12, 12, 11, 11, 10, 9]) {
        assert_eq!(sailing.days.len(), nights + 1, "{}", sailing.itinerary.code);
    }
}

#[test]
fn a_sailing_whose_own_code_is_another_itinerarys_is_an_unexpected_shape() {
    let failure = assert_variant_fails(
        |value| sailing_mut(value, 0)["itinerary"]["code"] = json!("EC12D058"),
        FailureReason::UnexpectedShape,
    );
    for named in ["Celebrity Eclipse", "2028-01-17", "EC12D058", "EC12D059"] {
        assert!(
            failure.detail.contains(named),
            "{named}: {}",
            failure.detail
        );
    }
}

#[test]
fn a_code_that_differs_only_in_case_or_by_a_space_is_an_unexpected_shape() {
    for code in ["ec12d059", "EC12D059 ", " EC12D059"] {
        assert_variant_fails(
            |value| sailing_mut(value, 0)["itinerary"]["code"] = json!(code),
            FailureReason::UnexpectedShape,
        );
    }
}

#[test]
fn a_code_that_differs_in_a_later_cruise_fails_the_whole_read() {
    let failure = assert_variant_fails(
        |value| sailing_mut(value, 5)["itinerary"]["code"] = json!("EC09D139"),
        FailureReason::UnexpectedShape,
    );
    assert!(failure.detail.contains("2028-01-29"), "{}", failure.detail);
}

#[test]
fn nights_one_more_than_the_days_less_one_are_an_unexpected_shape() {
    let failure = assert_variant_fails(
        |value| {
            value["data"]["cruiseSearch"]["results"]["cruises"][0]["masterSailing"]["itinerary"]
                ["sailingNights"] = json!(13);
        },
        FailureReason::UnexpectedShape,
    );
    for named in ["Celebrity Eclipse", "2028-01-17", "13 days", "nights"] {
        assert!(
            failure.detail.contains(named),
            "{named}: {}",
            failure.detail
        );
    }
}

#[test]
fn nights_one_less_than_the_days_less_one_are_an_unexpected_shape() {
    let failure = assert_variant_fails(
        |value| {
            value["data"]["cruiseSearch"]["results"]["cruises"][0]["masterSailing"]["itinerary"]
                ["sailingNights"] = json!(11);
        },
        FailureReason::UnexpectedShape,
    );
    for named in ["Celebrity Eclipse", "2028-01-17", "13 days", "nights"] {
        assert!(
            failure.detail.contains(named),
            "{named}: {}",
            failure.detail
        );
    }
}

#[test]
fn a_day_too_few_or_too_many_in_the_sailings_own_list_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            days_mut(value, 0).pop();
        },
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| {
            let mut extra = days_mut(value, 0)[1].clone();
            extra["number"] = json!(14);
            days_mut(value, 0).push(extra);
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_cruise_and_its_days_that_agree_on_another_number_of_nights_are_read() {
    let mut value = recorded_days();
    set_nights_and_days(&mut value, 0, 12);
    assert_eq!(read_body(&value), read_body(&recorded_days()));
    set_nights_and_days(&mut value, 0, 14);
    assert_eq!(read_body(&value)[0].days.len(), 15);
}

#[test]
fn a_day_with_two_stops_is_one_day_for_the_nights() {
    let value = recorded_days();
    let panama = &read_body(&value)[3];
    assert_eq!(panama.itinerary.code, "AT11C026");
    assert_eq!(panama.days.len(), 12, "Twelve days for eleven nights");
    assert_eq!(panama.days[6].stops().len(), 2, "Day 7 holds two stops");
    let stops: usize = panama.days.iter().map(|day| day.stops().len()).sum();
    assert_eq!(stops, 13, "Counted by stops, there would be 13");

    // Counting the stops would make 12 nights right, and the check MUST NOT.
    assert_variant_fails(
        |value| {
            value["data"]["cruiseSearch"]["results"]["cruises"][3]["masterSailing"]["itinerary"]
                ["sailingNights"] = json!(12);
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn a_code_or_nights_that_differ_on_a_later_page_fail_the_whole_read() {
    let mut code = page_of(30, 24..30);
    sailing_mut(&mut code, 2)["itinerary"]["code"] = json!("XX00X000");
    let pages = [page_of(30, 0..24), code];
    let failure = assert_fails_after(
        &FakeFetch::serving_pages(&pages),
        FailureReason::UnexpectedShape,
        2,
    );
    assert!(failure.detail.contains("XX00X000"), "{}", failure.detail);

    let mut nights = page_of(30, 24..30);
    nights["data"]["cruiseSearch"]["results"]["cruises"][2]["masterSailing"]["itinerary"]["sailingNights"] =
        json!(99);
    let pages = [page_of(30, 0..24), nights];
    let failure = assert_fails_after(
        &FakeFetch::serving_pages(&pages),
        FailureReason::UnexpectedShape,
        2,
    );
    assert!(failure.detail.contains("nights"), "{}", failure.detail);
}
