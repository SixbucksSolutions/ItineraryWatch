//! The market (D9, D33): Celebrity's response states no market, so the reader's query asks for
//! each sailing's price currency, and a read is only a read when every sailing is priced in US
//! dollars, the market of a search URL with no country or currency or with `USA` and `USD`.
//!
//! These tests follow the shape the T03 dev lead gave on 2026-11-29: `stateroomClassPricing {
//! price { currency { code } } stateroomClass { id } }` on each sailing, and `"currency": "USD"`
//! in the request's variables. The recorded fixture has
//! no pricing, so the response a test reads is built from it.

use report::{FailureReason, Verdict};
use serde_json::json;

use crate::common::{
    FakeFetch, assert_read_fails, cruises_mut, priced_in, priced_in_usd, pricing, read_body,
    recorded, sailings_mut,
};

#[test]
fn sailings_all_priced_in_us_dollars_are_read() {
    assert_eq!(read_body(&priced_in_usd()).verdict, Verdict::Read);
}

#[test]
fn the_report_states_the_us_dollar_market_the_response_priced_in() {
    let report = read_body(&priced_in_usd());
    let market = report
        .market
        .expect("The report states the market it found");
    assert_eq!(market.currency.as_deref(), Some("USD"));
}

#[test]
fn the_recorded_response_as_it_is_states_no_market_and_is_other_market() {
    let fetch = FakeFetch::serving(&recorded());
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}

#[test]
fn sailings_priced_in_pounds_are_other_market() {
    let fetch = FakeFetch::serving(&priced_in("GBP"));
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}

#[test]
fn one_sailing_priced_in_pounds_is_other_market() {
    let mut value = priced_in_usd();
    sailings_mut(&mut cruises_mut(&mut value)[3])[0]["stateroomClassPricing"] = pricing("GBP");
    let fetch = FakeFetch::serving(&value);
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}

#[test]
fn one_sailing_with_no_pricing_states_no_market_and_is_other_market() {
    let mut value = priced_in_usd();
    let sailing = &mut sailings_mut(&mut cruises_mut(&mut value)[2])[0];
    sailing
        .as_object_mut()
        .expect("A sailing is an object")
        .remove("stateroomClassPricing");
    let fetch = FakeFetch::serving(&value);
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}

#[test]
fn one_priced_stateroom_class_in_pounds_beside_dollars_is_other_market() {
    let mut value = priced_in_usd();
    let sailing = &mut sailings_mut(&mut cruises_mut(&mut value)[0])[0];
    sailing["stateroomClassPricing"]
        .as_array_mut()
        .expect("A pricing list")
        .push(json!({
            "price": { "currency": { "code": "GBP" } },
            "stateroomClass": { "id": "OCEANVIEW" }
        }));
    let fetch = FakeFetch::serving(&value);
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}

#[test]
fn a_currency_code_in_lower_case_is_not_us_dollars() {
    let fetch = FakeFetch::serving(&priced_in("usd"));
    assert_read_fails(&fetch, FailureReason::OtherMarket);
}
