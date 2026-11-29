//! Variants of the recorded response, each built in the test from it by changing one thing and
//! never saved to `fixtures/`: what the reader makes of an empty, partial or foreign result.
//! Every variant starts from the recorded response priced in US dollars, so that the market is
//! never the reason one of them fails (D33).

use report::{FailureReason, Verdict};
use serde_json::{Value, json};

use crate::common::{
    FakeFetch, assert_read_fails, cruises_mut, priced_in_usd, read_body, sailings_mut, set_total,
};

fn variant(change: impl FnOnce(&mut Value)) -> FakeFetch {
    let mut value = priced_in_usd();
    change(&mut value);
    FakeFetch::serving(&value)
}

#[test]
fn a_result_of_zero_with_no_cruises_is_empty_unconfirmed() {
    let fetch = variant(|value| {
        cruises_mut(value).clear();
        set_total(value, 0);
    });
    assert_read_fails(&fetch, FailureReason::EmptyUnconfirmed);
}

#[test]
fn a_total_above_the_cruises_held_is_incomplete() {
    let fetch = variant(|value| set_total(value, 30));
    assert_read_fails(&fetch, FailureReason::Incomplete);
}

#[test]
fn a_cruise_on_a_royal_caribbean_ship_is_not_the_searchs_echo() {
    let fetch = variant(|value| {
        cruises_mut(value)[0]["masterSailing"]["itinerary"]["ship"]["code"] = json!("IC");
    });
    assert_read_fails(&fetch, FailureReason::FiltersNotEchoed);
}

#[test]
fn a_sailing_that_starts_outside_the_dates_is_not_the_searchs_echo() {
    let fetch = variant(|value| {
        sailings_mut(&mut cruises_mut(value)[0])[0]["startDate"] = json!("2028-02-15");
    });
    assert_read_fails(&fetch, FailureReason::FiltersNotEchoed);
}

#[test]
fn a_sailing_that_starts_before_the_dates_is_not_the_searchs_echo() {
    let fetch = variant(|value| {
        sailings_mut(&mut cruises_mut(value)[2])[0]["startDate"] = json!("2027-12-31");
    });
    assert_read_fails(&fetch, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_itinerary_of_seven_nights_is_not_the_searchs_echo() {
    let fetch = variant(|value| {
        cruises_mut(value)[1]["masterSailing"]["itinerary"]["sailingNights"] = json!(7);
    });
    assert_read_fails(&fetch, FailureReason::FiltersNotEchoed);
}

#[test]
fn an_itinerary_of_eight_nights_is_not_the_searchs_echo() {
    let fetch = variant(|value| {
        cruises_mut(value)[4]["masterSailing"]["itinerary"]["sailingNights"] = json!(8);
    });
    assert_read_fails(&fetch, FailureReason::FiltersNotEchoed);
}

#[test]
fn a_sailing_on_the_first_day_of_the_dates_is_accepted() {
    let mut value = priced_in_usd();
    sailings_mut(&mut cruises_mut(&mut value)[0])[0]["startDate"] = json!("2028-01-01");
    assert_eq!(read_body(&value).verdict, Verdict::Read);
}

#[test]
fn a_sailing_on_the_last_day_of_the_dates_is_accepted() {
    let mut value = priced_in_usd();
    sailings_mut(&mut cruises_mut(&mut value)[0])[0]["startDate"] = json!("2028-01-31");
    assert_eq!(read_body(&value).verdict, Verdict::Read);
}

#[test]
fn an_itinerary_of_twelve_or_more_nights_is_accepted() {
    let mut value = priced_in_usd();
    cruises_mut(&mut value)[0]["masterSailing"]["itinerary"]["sailingNights"] = json!(12);
    cruises_mut(&mut value)[1]["masterSailing"]["itinerary"]["sailingNights"] = json!(21);
    assert_eq!(read_body(&value).verdict, Verdict::Read);
}

#[test]
fn an_itinerary_of_nine_nights_is_accepted() {
    let mut value = priced_in_usd();
    cruises_mut(&mut value)[0]["masterSailing"]["itinerary"]["sailingNights"] = json!(9);
    cruises_mut(&mut value)[4]["masterSailing"]["itinerary"]["sailingNights"] = json!(11);
    assert_eq!(read_body(&value).verdict, Verdict::Read);
}

#[test]
fn no_cruises_against_a_total_above_zero_is_empty_unconfirmed_and_says_the_total() {
    let fetch = variant(|value| cruises_mut(value).clear());
    let report = assert_read_fails(&fetch, FailureReason::EmptyUnconfirmed);
    assert!(report.detail.contains("a total of 6"), "{}", report.detail);
}
