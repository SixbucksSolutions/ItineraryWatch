//! The market, checked on every response (D33): `x-nclh-country` and `currencyCode`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use sailing::FailureReason;
use serde_json::json;

use crate::common::{Fake, JOY_URLS, Reply, World, assert_fails, assert_reads_joy, set_at};

/// A transport serving Joy's three responses, but with the `call`th for `country`.
fn answering_for(call: usize, country: Option<&str>) -> Fake {
    let world = World::joy();
    let fake = world.fake();
    let body = [&world.search, &world.sailings, &world.events][call];
    fake.route(JOY_URLS[call], Reply::json_in(body, country));
    fake
}

#[test]
fn another_country_is_another_market_on_each_call() {
    for call in 0..3 {
        for country in ["uk", "ca", "gb", ""] {
            assert_fails(
                &answering_for(call, Some(country)),
                FailureReason::OtherMarket,
                call + 1,
            );
        }
    }
}

#[test]
fn no_country_header_is_another_market_on_each_call() {
    for call in 0..3 {
        assert_fails(
            &answering_for(call, None),
            FailureReason::OtherMarket,
            call + 1,
        );
    }
}

#[test]
fn the_country_is_compared_without_case_on_each_call() {
    for call in 0..3 {
        for country in ["US", "Us", "uS"] {
            assert_reads_joy(&answering_for(call, Some(country)), 3);
        }
    }
}

#[test]
fn an_itinerary_priced_in_another_currency_is_another_market() {
    for currency in ["GBP", "CAD", "usd"] {
        let mut world = World::joy();
        set_at(
            &mut world.search,
            "/itineraries/0/currencyCode",
            json!(currency),
        );
        assert_fails(&world.fake(), FailureReason::OtherMarket, 1);
    }
}

#[test]
fn a_sailings_row_priced_in_another_currency_is_another_market() {
    for row in [0, 3, 5] {
        let mut world = World::joy();
        set_at(
            &mut world.sailings,
            &format!("/pricingStateRooms/{row}/currencyCode"),
            json!("GBP"),
        );
        assert_fails(&world.fake(), FailureReason::OtherMarket, 2);
    }
}
