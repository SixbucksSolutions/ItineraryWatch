//! Every failure of the contract's table (D9), through the adapter, on the first page and on a
//! later one: any page's failure fails the whole read, never a short list.

use sailing::FailureReason;
use serde_json::{Value, json};

use crate::common::{
    FakeFetch, Reply, assert_fails, assert_fails_after, assert_variant_fails, cruises_mut,
    expect_failure, fixture, fixture_text, json_200, json_200_text, page_of, read_body,
    read_terrys_search, recorded_days, remove_at, response, sailing_mut, set_at,
    set_nights_and_days,
};

const HTML_TYPE: (&str, &str) = ("content-type", "text/html");
const JSON_TYPE: (&str, &str) = ("content-type", "application/json; charset=utf-8");
const SHIP_CODE: &str = "/data/cruiseSearch/results/cruises/0/masterSailing/itinerary/ship/code";
const SHIP_NAME: &str = "/data/cruiseSearch/results/cruises/0/masterSailing/itinerary/ship/name";
const SAILING: &str = "/data/cruiseSearch/results/cruises/0/sailings/0";

fn html(status: u16, server: &str, body: impl Into<Vec<u8>>) -> FakeFetch {
    FakeFetch::replying(response(status, &[HTML_TYPE, ("server", server)], body))
}

fn text_200(body: &str) -> FakeFetch {
    FakeFetch::replying(json_200_text(body))
}

/// The first page of a search of 30, then `second` as the answer to the request for the second.
fn page_two(second: Reply) -> FakeFetch {
    FakeFetch::scripted(vec![Ok(json_200(&page_of(30, 0..24))), second])
}

// No response.

#[test]
fn a_fetch_error_is_unreachable() {
    let fetch = FakeFetch::failing("Connection reset");
    let failure = assert_fails(&fetch, FailureReason::Unreachable);
    assert!(!failure.detail.contains("Cookie"));
}

// Refused.

#[test]
fn a_403_from_akamai_is_refused() {
    let fetch = html(
        403,
        "AkamaiGHost",
        fixture("constructed-akamai-access-denied.html"),
    );
    assert_fails(&fetch, FailureReason::Refused);
}

#[test]
fn a_401_a_403_and_a_429_with_any_body_are_refused() {
    for status in [401, 403, 429] {
        let fetch = html(status, "istio-envoy", "");
        assert_fails(&fetch, FailureReason::Refused);
    }
}

#[test]
fn the_access_denied_page_served_with_a_200_is_refused() {
    let fetch = html(
        200,
        "AkamaiGHost",
        fixture("constructed-akamai-access-denied.html"),
    );
    assert_fails(&fetch, FailureReason::Refused);
}

// Maintenance.

#[test]
fn the_maintenance_page_from_akamai_net_storage_is_a_maintenance_page() {
    let fetch = html(
        200,
        "AkamaiNetStorage",
        fixture("constructed-under-maintenance.html"),
    );
    assert_fails(&fetch, FailureReason::MaintenancePage);
}

#[test]
fn any_200_from_akamai_net_storage_is_a_maintenance_page() {
    let fetch = html(
        200,
        "AkamaiNetStorage",
        "<html><body>Back soon</body></html>",
    );
    assert_fails(&fetch, FailureReason::MaintenancePage);
}

#[test]
fn the_maintenance_title_without_the_akamai_header_is_a_maintenance_page() {
    let fetch = html(
        200,
        "istio-envoy",
        fixture_text("constructed-under-maintenance.html"),
    );
    assert_fails(&fetch, FailureReason::MaintenancePage);
}

// Other statuses and bodies.

#[test]
fn the_500_page_is_an_http_status_failure() {
    let fetch = html(500, "istio-envoy", fixture("constructed-server-error.html"));
    assert_fails(&fetch, FailureReason::HttpStatus);
}

#[test]
fn a_503_is_an_http_status_failure_with_any_body() {
    assert_fails(
        &html(503, "istio-envoy", "Service unavailable"),
        FailureReason::HttpStatus,
    );
    let json = FakeFetch::replying(response(
        503,
        &[JSON_TYPE],
        r#"{"message":"Service unavailable"}"#,
    ));
    assert_fails(&json, FailureReason::HttpStatus);
}

#[test]
fn a_404_and_a_redirect_are_http_status_failures() {
    assert_fails(
        &html(404, "istio-envoy", "Not found"),
        FailureReason::HttpStatus,
    );
    let redirect = FakeFetch::replying(response(
        302,
        &[("location", "https://www.celebritycruises.com/elsewhere")],
        "",
    ));
    assert_fails(&redirect, FailureReason::HttpStatus);
}

#[test]
fn a_200_that_is_not_json_is_not_json() {
    assert_fails(
        &html(
            200,
            "istio-envoy",
            "<html><body><h1>Welcome</h1></body></html>",
        ),
        FailureReason::NotJson,
    );
    assert_fails(&text_200(""), FailureReason::NotJson);
    assert_fails(
        &text_200("{\"data\":{\"cruiseSearch\":{\"results\":{\"cruises\":["),
        FailureReason::NotJson,
    );
}

#[test]
fn graphql_errors_are_an_unexpected_shape() {
    let fetch = text_200(r#"{"errors":[{"message":"Bad filters"}]}"#);
    assert_fails(&fetch, FailureReason::UnexpectedShape);
}

#[test]
fn graphql_errors_beside_good_data_are_an_unexpected_shape() {
    let mut value = recorded_days();
    value["errors"] = json!([{ "message": "Partial" }]);
    assert_fails(&FakeFetch::serving(&value), FailureReason::UnexpectedShape);
}

#[test]
fn an_empty_errors_list_beside_good_data_is_read() {
    let mut value = recorded_days();
    value["errors"] = json!([]);
    assert_eq!(read_body(&value).len(), 6);
}

// A missing or ill-typed field.

#[test]
fn a_missing_results_is_an_unexpected_shape() {
    for body in [
        r#"{"data":{"cruiseSearch":{}}}"#,
        r#"{"data":{"cruiseSearch":null}}"#,
        r#"{"data":null}"#,
        "{}",
        "[]",
        r#"{"data":{"cruiseSearch":{"results":null}}}"#,
    ] {
        assert_fails(&text_200(body), FailureReason::UnexpectedShape);
    }
}

#[test]
fn a_missing_or_ill_typed_field_is_an_unexpected_shape() {
    let cruise = "/data/cruiseSearch/results/cruises/1";
    let results = "/data/cruiseSearch/results";
    for (pointer, bad) in [
        (format!("{results}/total"), None),
        (format!("{results}/total"), Some(json!("6"))),
        (format!("{results}/cruises"), Some(json!("six"))),
        (format!("{results}/cruises"), None),
        (format!("{cruise}/id"), None),
        (format!("{cruise}/id"), Some(json!(7))),
        (format!("{cruise}/masterSailing"), None),
        (format!("{cruise}/masterSailing/itinerary/code"), None),
        (format!("{cruise}/masterSailing/itinerary/name"), None),
        (
            format!("{cruise}/masterSailing/itinerary/name"),
            Some(json!(12)),
        ),
        (
            format!("{cruise}/masterSailing/itinerary/sailingNights"),
            None,
        ),
        (
            format!("{cruise}/masterSailing/itinerary/sailingNights"),
            Some(json!("12")),
        ),
        (format!("{cruise}/masterSailing/itinerary/ship"), None),
        (format!("{cruise}/masterSailing/itinerary/ship/code"), None),
        (
            format!("{cruise}/masterSailing/itinerary/ship/code"),
            Some(json!(5)),
        ),
        (format!("{cruise}/sailings"), None),
        (format!("{cruise}/sailings"), Some(json!([]))),
        (format!("{cruise}/sailings/0/id"), None),
        (format!("{cruise}/sailings/0/id"), Some(json!(""))),
        (
            format!("{cruise}/sailings/0/startDate"),
            Some(json!("2028-02-30")),
        ),
        (format!("{cruise}/sailings/0/startDate"), None),
        (
            format!("{cruise}/sailings/0/startDate"),
            Some(json!(20_280_105)),
        ),
        (
            format!("{cruise}/sailings/0/startDate"),
            Some(json!("soon")),
        ),
        (format!("{cruise}/sailings/0/itinerary"), None),
        (format!("{cruise}/sailings/0/itinerary/code"), None),
        (
            format!("{cruise}/sailings/0/itinerary/code"),
            Some(json!("")),
        ),
        (
            format!("{cruise}/sailings/0/itinerary/code"),
            Some(json!(12)),
        ),
        (format!("{cruise}/sailings/0/itinerary/days"), None),
        (
            format!("{cruise}/sailings/0/itinerary/days"),
            Some(json!("none")),
        ),
    ] {
        assert_variant_fails(
            |value| match &bad {
                Some(new) => set_at(value, &pointer, new.clone()),
                None => remove_at(value, &pointer),
            },
            FailureReason::UnexpectedShape,
        );
    }
}

#[test]
fn a_missing_ship_name_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| remove_at(value, SHIP_NAME),
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| set_at(value, SHIP_NAME, json!("")),
        FailureReason::UnexpectedShape,
    );
    assert_variant_fails(
        |value| set_at(value, SHIP_NAME, Value::Null),
        FailureReason::UnexpectedShape,
    );
}

// The echo of the search's filters.

#[test]
fn a_ship_code_that_is_not_celebritys_is_not_the_searchs_echo() {
    for code in ["IC", "AL", "XX"] {
        assert_variant_fails(
            |value| set_at(value, SHIP_CODE, json!(code)),
            FailureReason::FiltersNotEchoed,
        );
    }
}

#[test]
fn a_sailing_outside_the_start_date_window_is_not_the_searchs_echo() {
    for start in ["2028-02-15", "2027-12-31", "2028-02-01"] {
        assert_variant_fails(
            |value| set_at(value, &format!("{SAILING}/startDate"), json!(start)),
            FailureReason::FiltersNotEchoed,
        );
    }
}

#[test]
fn the_first_and_last_days_of_the_window_are_accepted() {
    for start in ["2028-01-01", "2028-01-31"] {
        let mut value = recorded_days();
        set_at(&mut value, &format!("{SAILING}/startDate"), json!(start));
        assert_eq!(read_body(&value)[0].departure.to_string(), start);
    }
}

#[test]
fn an_itinerary_outside_the_nights_filter_is_not_the_searchs_echo() {
    for nights in [7, 8, 0] {
        assert_variant_fails(
            |value| {
                cruises_mut(value)[1]["masterSailing"]["itinerary"]["sailingNights"] =
                    json!(nights);
            },
            FailureReason::FiltersNotEchoed,
        );
    }
}

#[test]
fn an_itinerary_inside_the_nights_filter_is_accepted() {
    let mut value = recorded_days();
    set_nights_and_days(&mut value, 0, 9);
    set_nights_and_days(&mut value, 1, 21);
    assert_eq!(read_body(&value).len(), 6);
}

// The market.

#[test]
fn a_sailing_priced_in_another_currency_is_another_market() {
    assert_variant_fails(
        |value| {
            sailing_mut(value, 2)["stateroomClassPricing"][0]["price"]["currency"]["code"] =
                json!("GBP");
        },
        FailureReason::OtherMarket,
    );
}

#[test]
fn a_currency_code_that_is_not_exactly_usd_is_another_market() {
    assert_variant_fails(
        |value| {
            sailing_mut(value, 2)["stateroomClassPricing"][0]["price"]["currency"]["code"] =
                json!("usd");
        },
        FailureReason::OtherMarket,
    );
}

#[test]
fn a_sailing_priced_in_dollars_and_another_currency_is_another_market() {
    for code in ["EUR", "GBP"] {
        assert_variant_fails(
            |value| {
                let pricing = sailing_mut(value, 2)["stateroomClassPricing"]
                    .as_array_mut()
                    .expect("The pricing");
                let mut other = pricing[0].clone();
                other["price"]["currency"]["code"] = json!(code);
                pricing.push(other);
            },
            FailureReason::OtherMarket,
        );
    }
}

#[test]
fn a_sailing_with_no_pricing_is_another_market() {
    assert_variant_fails(
        |value| sailing_mut(value, 4)["stateroomClassPricing"] = json!([]),
        FailureReason::OtherMarket,
    );
}

// The same sailing twice.

#[test]
fn the_same_sailing_twice_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let first = cruises_mut(value)[0].clone();
            let second = &mut cruises_mut(value)[1];
            second["masterSailing"] = first["masterSailing"].clone();
            second["sailings"][0]["startDate"] = first["sailings"][0]["startDate"].clone();
            second["sailings"][0]["itinerary"] = first["sailings"][0]["itinerary"].clone();
        },
        FailureReason::UnexpectedShape,
    );
}

#[test]
fn the_same_sailing_twice_in_one_cruise_is_an_unexpected_shape() {
    assert_variant_fails(
        |value| {
            let again = cruises_mut(value)[0]["sailings"][0].clone();
            cruises_mut(value)[0]["sailings"]
                .as_array_mut()
                .expect("Sailings")
                .push(again);
        },
        FailureReason::UnexpectedShape,
    );
}

// Every failure fails the whole read, on a later page too.

#[test]
fn a_403_on_the_second_page_is_refused() {
    let fetch = page_two(Ok(response(
        403,
        &[HTML_TYPE, ("server", "AkamaiGHost")],
        fixture("constructed-akamai-access-denied.html"),
    )));
    assert_fails_after(&fetch, FailureReason::Refused, 2);
}

#[test]
fn a_fetch_error_on_the_second_page_is_unreachable() {
    let fetch = page_two(Err(celebrity::FetchError("Connection reset".to_owned())));
    assert_fails_after(&fetch, FailureReason::Unreachable, 2);
}

#[test]
fn the_maintenance_page_on_the_second_page_is_a_maintenance_page() {
    let fetch = page_two(Ok(response(
        200,
        &[HTML_TYPE, ("server", "AkamaiNetStorage")],
        fixture("constructed-under-maintenance.html"),
    )));
    assert_fails_after(&fetch, FailureReason::MaintenancePage, 2);
}

#[test]
fn a_500_on_the_second_page_is_an_http_status_failure() {
    let fetch = page_two(Ok(response(
        500,
        &[HTML_TYPE, ("server", "istio-envoy")],
        fixture("constructed-server-error.html"),
    )));
    assert_fails_after(&fetch, FailureReason::HttpStatus, 2);
}

#[test]
fn a_body_that_is_not_json_on_the_second_page_is_not_json() {
    let fetch = page_two(Ok(response(200, &[JSON_TYPE], "<html></html>")));
    assert_fails_after(&fetch, FailureReason::NotJson, 2);
}

#[test]
fn graphql_errors_on_the_second_page_are_an_unexpected_shape() {
    let fetch = page_two(Ok(json_200_text(r#"{"errors":[{"message":"Gone"}]}"#)));
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_sailing_outside_the_window_on_the_second_page_is_not_the_searchs_echo() {
    let mut second = page_of(30, 24..30);
    cruises_mut(&mut second)[3]["sailings"][0]["startDate"] = json!("2028-03-01");
    let fetch = page_two(Ok(json_200(&second)));
    assert_fails_after(&fetch, FailureReason::FiltersNotEchoed, 2);
}

#[test]
fn another_currency_on_the_second_page_is_another_market() {
    let mut second = page_of(30, 24..30);
    cruises_mut(&mut second)[0]["sailings"][0]["stateroomClassPricing"][0]["price"]["currency"]["code"] =
        json!("CAD");
    let fetch = page_two(Ok(json_200(&second)));
    assert_fails_after(&fetch, FailureReason::OtherMarket, 2);
}

#[test]
fn a_day_problem_on_the_second_page_is_an_unexpected_shape() {
    let mut second = page_of(30, 24..30);
    cruises_mut(&mut second)[2]["sailings"][0]["itinerary"]["days"][1]["number"] = json!(5);
    let fetch = page_two(Ok(json_200(&second)));
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_missing_ship_name_on_the_second_page_is_an_unexpected_shape() {
    let mut second = page_of(30, 24..30);
    remove_at(
        &mut second,
        "/data/cruiseSearch/results/cruises/5/masterSailing/itinerary/ship/name",
    );
    let fetch = page_two(Ok(json_200(&second)));
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_failure_is_never_a_short_list() {
    let fetch = page_two(Ok(response(403, &[HTML_TYPE], "Denied")));
    let result = read_terrys_search(&fetch);
    assert!(
        result.is_err(),
        "The 24 sailings of page 1 MUST NOT be returned alone"
    );
    expect_failure(result, FailureReason::Refused);
}
