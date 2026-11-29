//! The search request the Norwegian reader builds for a user's search URL, and the search URLs it
//! refuses.

use norwegian::search_request;

use crate::common::{SEARCH_URL, header_values, param, params, query};

fn url_with_durations(durations: &str) -> String {
    format!(
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations={durations}&sort=duration_desc"
    )
}

#[test]
fn the_search_request_is_a_get_to_the_search_api() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(request.method(), http::Method::GET);
    assert_eq!(request.uri().scheme_str(), Some("https"));
    assert_eq!(request.uri().host(), Some("www.ncl.com"));
    assert_eq!(request.uri().path(), "/api/v2/vacations/search");
    assert_eq!(request.body().len(), 0);
}

#[test]
fn the_search_request_carries_the_searchs_own_parameters() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(
        param(&request, "destinations").as_deref(),
        Some("CARIBBEAN")
    );
    assert_eq!(param(&request, "dates").as_deref(), Some("Jan-2028"));
    assert_eq!(param(&request, "durations").as_deref(), Some("15,9-14"));
    assert_eq!(param(&request, "sort").as_deref(), Some("duration_desc"));
}

#[test]
fn the_search_request_adds_the_filter_config_and_a_page_of_24() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(
        param(&request, "filterConfig").as_deref(),
        Some("search-filters-configuration")
    );
    assert_eq!(param(&request, "limit").as_deref(), Some("24"));
    assert_eq!(param(&request, "offset").as_deref(), Some("0"));
}

#[test]
fn the_search_request_holds_no_other_parameter() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    let mut names: Vec<String> = query(&request).into_iter().map(|(name, _)| name).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "dates",
            "destinations",
            "durations",
            "filterConfig",
            "limit",
            "offset",
            "sort"
        ]
    );
}

#[test]
fn the_search_request_states_the_us_market_with_one_cookie() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(header_values(&request, "cookie"), ["ak_country=USA"]);
}

#[test]
fn the_search_request_presents_a_browser_user_agent() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    let agents = header_values(&request, "user-agent");
    assert_eq!(agents.len(), 1);
    assert!(
        agents[0].starts_with("Mozilla/5.0"),
        "The user agent is {:?}",
        agents[0]
    );
}

#[test]
fn the_search_request_asks_for_json() {
    let request = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(
        header_values(&request, "accept"),
        ["application/json, text/plain, */*"]
    );
}

#[test]
fn a_search_url_without_a_sort_is_accepted() {
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15";
    let request = search_request(url).expect("A search without a sort");
    assert_eq!(
        param(&request, "destinations").as_deref(),
        Some("CARIBBEAN")
    );
    assert_eq!(params(&request, "sort").len(), 0);
}

#[test]
fn each_of_the_four_duration_buckets_is_accepted() {
    for bucket in ["1-4", "5-8", "9-14", "15"] {
        let request = search_request(&url_with_durations(bucket))
            .unwrap_or_else(|error| panic!("The bucket {bucket} is refused: {error}"));
        assert_eq!(param(&request, "durations").as_deref(), Some(bucket));
    }
}

#[test]
fn several_buckets_in_either_order_are_accepted() {
    for durations in ["9-14,15", "15,9-14", "1-4,5-8,9-14,15"] {
        let request = search_request(&url_with_durations(durations))
            .unwrap_or_else(|error| panic!("The durations {durations} are refused: {error}"));
        assert!(param(&request, "durations").is_some());
    }
}

#[test]
fn a_duration_that_is_not_a_bucket_is_refused() {
    for durations in ["9-13", "16", "10", "9-14,16"] {
        assert!(
            search_request(&url_with_durations(durations)).is_err(),
            "The durations {durations} were accepted"
        );
    }
}

#[test]
fn another_host_is_refused() {
    let url = "https://www.celebritycruises.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15";
    assert!(search_request(url).is_err());
    let lookalike = "https://www.ncl.com.example.net/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15";
    assert!(search_request(lookalike).is_err());
}

#[test]
fn a_plain_http_search_is_refused() {
    let url = "http://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15";
    assert!(search_request(url).is_err());
}

#[test]
fn another_path_is_refused() {
    let url = "https://www.ncl.com/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15";
    assert!(search_request(url).is_err());
}

#[test]
fn a_search_without_dates_is_refused() {
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&durations=15";
    assert!(search_request(url).is_err());
}

#[test]
fn a_search_without_destinations_is_refused() {
    let url = "https://www.ncl.com/vacations?dates=Jan-2028&durations=15";
    assert!(search_request(url).is_err());
}

#[test]
fn a_search_without_durations_is_refused() {
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028";
    assert!(search_request(url).is_err());
}

#[test]
fn text_that_is_not_a_url_is_refused() {
    assert!(search_request("not a url").is_err());
    assert!(search_request("").is_err());
}

#[test]
fn a_refusal_is_one_sentence_starting_with_a_capital() {
    let error = search_request("https://example.com/vacations").expect_err("Another host");
    let text = error.to_string();
    assert!(
        text.chars().next().is_some_and(char::is_uppercase),
        "The refusal is {text:?}"
    );
}

#[test]
fn tracking_parameters_are_ignored_and_the_same_search_is_requested() {
    let tracked = "https://www.ncl.com/vacations?utm_source=newsletter&destinations=CARIBBEAN&dates=Jan-2028&gclid=abc123&durations=15,9-14&sort=duration_desc&utm_medium=email&fbclid=x&_ga=1.2.3&msclkid=y";
    let plain = search_request(SEARCH_URL).expect("A search it can read");
    let request = search_request(tracked).expect("A search with tracking parameters");
    assert_eq!(request.uri(), plain.uri());
    assert_eq!(request.headers(), plain.headers());
    for name in [
        "utm_source",
        "utm_medium",
        "gclid",
        "fbclid",
        "_ga",
        "msclkid",
    ] {
        assert!(params(&request, name).is_empty(), "{name} was sent");
    }
}

#[test]
fn an_unknown_parameter_is_refused_by_name() {
    for (url, name) in [
        (
            "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&ships=BLISS",
            "ships",
        ),
        (
            "https://www.ncl.com/vacations?utm_source=x&destinations=CARIBBEAN&dates=Jan-2028&durations=15&ports=MIA",
            "ports",
        ),
    ] {
        let error = search_request(url).expect_err("An unknown parameter");
        let text = error.to_string();
        assert!(text.contains(&format!("`{name}`")), "{text}");
        assert!(text.starts_with("The search URL's parameter"), "{text}");
        assert!(text.ends_with('.'), "{text}");
    }
}
