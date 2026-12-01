//! The search response's checks: its shape, its echo, its total, an empty search, and the
//! durations against the URL's buckets.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use sailing::FailureReason;
use serde_json::json;

use crate::common::{
    Fake, JOY_EVENTS_URL, JOY_SAILINGS_URL, Reply, SEARCH_URL, World, assert_fails, itinerary_n,
    remove_at, sailings_of, search_with, set_at, set_selected,
};

#[test]
fn filters_that_are_not_echoed_are_not_echoed() {
    let mut other_destination = World::joy();
    set_selected(&mut other_destination.search, "destinations", &["ALASKA"]);
    let mut other_month = World::joy();
    set_selected(&mut other_month.search, "dates", &["Feb-2028"]);
    let mut other_durations = World::joy();
    set_selected(&mut other_durations.search, "durations", &["9-14"]);
    let mut none_selected = World::joy();
    set_selected(&mut none_selected.search, "destinations", &[]);
    let mut no_filter = World::joy();
    remove_at(&mut no_filter.search, "/filters/dates");
    for (name, world) in [
        ("Another destination", other_destination),
        ("Another month", other_month),
        ("Fewer durations", other_durations),
        ("No destination selected", none_selected),
        ("No dates filter", no_filter),
    ] {
        let read = assert_fails(&world.fake(), FailureReason::FiltersNotEchoed, 1);
        assert!(read.responses.len() == 1, "{name}: one response");
    }
}

#[test]
fn more_itineraries_than_the_total_is_an_unexpected_shape() {
    let mut world = World::joy();
    world.search["total"] = json!(0);
    assert_fails(&world.fake(), FailureReason::UnexpectedShape, 1);
    let two = search_with(vec![itinerary_n(0), itinerary_n(1), itinerary_n(2)], 2);
    let fake = Fake::new();
    fake.route(SEARCH_URL, Reply::json(&two));
    assert_fails(&fake, FailureReason::UnexpectedShape, 1);
}

#[test]
fn a_total_above_one_page_is_incomplete_after_one_request() {
    for (held, total) in [(1, 25), (13, 30), (24, 25), (24, 100)] {
        let list = (0..held).map(itinerary_n).collect();
        let fake = Fake::new();
        fake.route(SEARCH_URL, Reply::json(&search_with(list, total)));
        assert_fails(&fake, FailureReason::Incomplete, 1);
    }
}

#[test]
fn a_total_above_what_the_response_holds_is_incomplete_after_one_request() {
    let fake = Fake::new();
    let list = (0..12).map(itinerary_n).collect();
    fake.route(SEARCH_URL, Reply::json(&search_with(list, 13)));
    assert_fails(&fake, FailureReason::Incomplete, 1);
}

#[test]
fn an_empty_search_the_site_said_is_empty_is_an_empty_list_after_one_request() {
    let fake = Fake::new();
    fake.route(SEARCH_URL, Reply::json(&search_with(Vec::new(), 0)));
    let read = fake.read();
    assert_eq!(
        read.result,
        Ok(Vec::new()),
        "The site said there are no results"
    );
    assert_eq!(fake.urls(), [SEARCH_URL], "One request");
    assert_eq!(read.responses.len(), 1, "One response");
    assert_eq!(read.dropped_outside_months, 0, "Nothing dropped");
}

#[test]
fn an_empty_search_that_is_not_the_us_market_or_not_echoed_is_not_empty() {
    let empty = search_with(Vec::new(), 0);
    let fake = Fake::new();
    fake.route(SEARCH_URL, Reply::json_in(&empty, Some("uk")));
    assert_fails(&fake, FailureReason::OtherMarket, 1);
    let mut not_echoed = empty;
    set_selected(&mut not_echoed, "destinations", &["ALASKA"]);
    let fake = Fake::new();
    fake.route(SEARCH_URL, Reply::json(&not_echoed));
    assert_fails(&fake, FailureReason::FiltersNotEchoed, 1);
}

#[test]
fn a_search_response_of_the_wrong_shape_is_an_unexpected_shape() {
    for pointer in [
        "/total",
        "/itineraries",
        "/itineraries/0/code",
        "/itineraries/0/packageId",
        "/itineraries/0/ship/title",
        "/itineraries/0/title",
        "/itineraries/0/duration/days",
    ] {
        let mut world = World::joy();
        remove_at(&mut world.search, pointer);
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 1);
    }
    let mut world = World::joy();
    set_at(&mut world.search, "/itineraries", json!({}));
    assert_fails(&world.fake(), FailureReason::UnexpectedShape, 1);
}

#[test]
fn a_code_or_package_that_is_not_alphanumeric_is_an_unexpected_shape_before_a_request_with_it() {
    for code in ["", "JOY9/../x", "JOY 9", "JOY9?x=1", "JOY9Ç"] {
        let mut world = World::joy();
        set_at(&mut world.search, "/itineraries/0/code", json!(code));
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 1);
    }
    for package in ["", "2721/6624", "27216624?x=1", "27216 624"] {
        let mut world = World::joy();
        set_at(
            &mut world.sailings,
            "/pricingStateRooms/0/packageId",
            json!(package),
        );
        // The rows of one sailing disagree, or the package is not alphanumeric: either way no
        // request is built with it.
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 2);
    }
}

#[test]
fn a_sailing_row_whose_package_is_not_alphanumeric_asks_for_no_events() {
    let mut world = World::joy();
    for row in world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows")
    {
        row["packageId"] = json!("2721/../6624");
    }
    let fake = world.fake();
    assert_fails(&fake, FailureReason::UnexpectedShape, 2);
    assert_eq!(
        fake.urls(),
        [SEARCH_URL, JOY_SAILINGS_URL],
        "No events call"
    );
}

#[test]
fn a_duration_in_one_of_the_urls_buckets_is_read() {
    // Terry's `15,9-14`: 9 to 14 days, and 15 and over.
    for nights in [9, 14, 15, 16, 21] {
        let fake = World::with_nights(nights).fake();
        let read = fake.read();
        let sailings = sailings_of(&read);
        assert_eq!(sailings.len(), 1, "{nights} nights is in a bucket");
        assert_eq!(
            sailings[0].days.len(),
            usize::from(nights) + 1,
            "{nights} nights are {} days",
            nights + 1
        );
    }
}

#[test]
fn a_duration_out_of_the_urls_buckets_is_an_unexpected_shape_before_any_sailings_call() {
    for nights in [1, 4, 7, 8] {
        // The sailing's own days are plain, so only the bucket can fail.
        let fake = World::with_nights(nights).fake();
        assert_fails(&fake, FailureReason::UnexpectedShape, 1);
        assert_eq!(
            fake.urls(),
            [SEARCH_URL],
            "No sailings call for {nights} days"
        );
    }
}

#[test]
fn a_duration_that_is_not_a_number_of_days_is_an_unexpected_shape() {
    for days in [json!("nine"), json!(null), json!(9.5), json!(-9), json!(0)] {
        let mut world = World::joy();
        set_at(&mut world.search, "/itineraries/0/duration/days", days);
        assert_fails(&world.fake(), FailureReason::UnexpectedShape, 1);
    }
}

#[test]
fn the_buckets_of_another_url_decide() {
    // `1-4` and `5-8`: 1 to 4 days and 5 to 8 days.
    let url =
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=1-4,5-8";
    let search_url = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=1-4,5-8&filterConfig=search-filters-configuration&limit=24&offset=0";
    for (nights, read_ok) in [
        (3, true),
        (4, true),
        (5, true),
        (8, true),
        (9, false),
        (15, false),
    ] {
        let mut world = World::with_nights(nights);
        set_selected(&mut world.search, "durations", &["1-4", "5-8"]);
        let fake = Fake::new();
        fake.route(search_url, Reply::json(&world.search));
        fake.route(JOY_SAILINGS_URL, Reply::json(&world.sailings));
        fake.route(JOY_EVENTS_URL, Reply::json(&world.events));
        let read = fake.read_url(url);
        assert_eq!(
            read.result.is_ok(),
            read_ok,
            "{nights} nights against 1-4 and 5-8: {:?}",
            read.result
        );
        if !read_ok {
            assert_eq!(fake.urls(), [search_url], "No further request");
        }
    }
}
