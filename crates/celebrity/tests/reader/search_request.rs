//! The request `search_request` builds for a search URL, and the search URLs it refuses.

use celebrity::{HttpRequest, SearchUrlError, search_request};
use serde_json::Value;

use crate::common::{GRAPH_URL, TERRY_FILTERS, TERRY_URL};

const CRUISES: &str = "https://www.celebritycruises.com/cruises";

fn terrys_request() -> HttpRequest {
    search_request(TERRY_URL).expect("Terry's example search is readable")
}

fn body_of(request: &HttpRequest) -> Value {
    serde_json::from_slice(request.body()).expect("The request body is JSON")
}

fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

fn refusal(url: &str) -> SearchUrlError {
    search_request(url).expect_err(&format!("{url} is not a search this reader can read"))
}

fn filters_of(url: &str) -> String {
    let request = search_request(url).unwrap_or_else(|error| panic!("{url} is refused: {error}"));
    body_of(&request)["variables"]["filters"]
        .as_str()
        .expect("The filters are text")
        .to_owned()
}

#[test]
fn the_search_is_a_post_to_the_graph_endpoint() {
    let request = terrys_request();
    assert_eq!(request.method(), http::Method::POST);
    assert_eq!(request.uri().to_string(), GRAPH_URL);
}

#[test]
fn the_request_names_the_celebrity_brand() {
    assert_eq!(header(&terrys_request(), "Brand"), Some("C"));
}

#[test]
fn the_request_has_a_browser_like_user_agent() {
    let request = terrys_request();
    let user_agent = header(&request, "User-Agent").expect("A User-Agent is sent");
    assert!(user_agent.starts_with("Mozilla/5.0"), "{user_agent}");
}

#[test]
fn the_request_asks_for_json_and_sends_json() {
    let request = terrys_request();
    assert_eq!(header(&request, "Accept"), Some("application/json"));
    assert_eq!(header(&request, "Content-Type"), Some("application/json"));
}

#[test]
fn the_request_body_holds_a_cruise_search_query() {
    let body = body_of(&terrys_request());
    let query = body["query"].as_str().expect("The query is text");
    assert!(query.contains("cruiseSearch"), "{query}");
}

#[test]
fn the_filters_are_exactly_the_search_value() {
    let body = body_of(&terrys_request());
    assert_eq!(body["variables"]["filters"], TERRY_FILTERS);
}

#[test]
fn the_request_sends_no_cookie() {
    assert_eq!(header(&terrys_request(), "Cookie"), None);
}

#[test]
fn the_request_states_the_us_dollar_market() {
    // Where the implementer's source puts it (`src/market.rs`): the GraphQL variables, beside the
    // filters.
    let body = body_of(&terrys_request());
    assert_eq!(body["variables"]["currency"], "USD");
}

#[test]
fn the_query_asks_for_each_sailings_currency() {
    let body = body_of(&terrys_request());
    let query = body["query"].as_str().expect("The query is text");
    assert!(query.contains("stateroomClassPricing"), "{query}");
}

#[test]
fn a_search_with_no_country_or_currency_is_accepted_as_us() {
    let url = format!("{CRUISES}?search={TERRY_FILTERS}&sort=by:NIGHTS|order:DESC");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_with_only_a_country_is_accepted() {
    let url = format!("{CRUISES}?search={TERRY_FILTERS}&country=USA");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_with_only_a_currency_is_accepted() {
    let url = format!("{CRUISES}?search={TERRY_FILTERS}&currency=USD");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_with_no_sort_is_accepted() {
    let url = format!("{CRUISES}?search={TERRY_FILTERS}");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_that_is_not_the_first_parameter_is_accepted() {
    let url = format!("{CRUISES}?country=USA&currency=USD&search={TERRY_FILTERS}");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_with_encoded_pipes_gives_the_same_filters() {
    let url = format!(
        "{CRUISES}?search=nights:9~11,gte12%7CstartDate:2028-01-01~2028-01-31%7Cvisiting:CARI&country=USA&currency=USD"
    );
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_with_encoded_colons_gives_the_same_filters() {
    let url = format!(
        "{CRUISES}?search=nights%3A9~11,gte12|startDate%3A2028-01-01~2028-01-31|visiting%3ACARI"
    );
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_fully_encoded_search_gives_the_same_filters() {
    let url = format!(
        "{CRUISES}?search=nights%3A9%7E11%2Cgte12%7CstartDate%3A2028-01-01%7E2028-01-31%7Cvisiting%3ACARI&sort=by%3ANIGHTS%7Corder%3ADESC&country=USA&currency=USD"
    );
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn a_search_on_another_host_is_refused() {
    refusal(&format!(
        "https://www.royalcaribbean.com/cruises?search={TERRY_FILTERS}"
    ));
}

#[test]
fn a_host_that_only_starts_like_celebritys_is_refused() {
    refusal(&format!(
        "https://www.celebritycruises.com.example.net/cruises?search={TERRY_FILTERS}"
    ));
}

#[test]
fn a_search_over_http_is_refused() {
    refusal(&format!(
        "http://www.celebritycruises.com/cruises?search={TERRY_FILTERS}"
    ));
}

#[test]
fn a_search_on_another_path_is_refused() {
    refusal(&format!(
        "https://www.celebritycruises.com/cruise-ships?search={TERRY_FILTERS}"
    ));
}

#[test]
fn a_search_url_with_no_search_parameter_is_refused() {
    refusal(&format!("{CRUISES}?sort=by:NIGHTS|order:DESC&country=USA"));
}

#[test]
fn a_search_url_with_no_query_at_all_is_refused() {
    refusal(CRUISES);
}

#[test]
fn an_empty_search_parameter_is_refused() {
    refusal(&format!("{CRUISES}?search=&country=USA&currency=USD"));
}

#[test]
fn another_country_is_refused() {
    refusal(&format!(
        "{CRUISES}?search={TERRY_FILTERS}&country=GBR&currency=USD"
    ));
}

#[test]
fn another_currency_is_refused() {
    refusal(&format!(
        "{CRUISES}?search={TERRY_FILTERS}&country=USA&currency=GBP"
    ));
}

#[test]
fn a_currency_alone_that_is_not_dollars_is_refused() {
    refusal(&format!("{CRUISES}?search={TERRY_FILTERS}&currency=GBP"));
}

#[test]
fn text_that_is_not_a_url_is_refused() {
    refusal("not a url");
}

#[test]
fn a_refusal_is_a_sentence_that_starts_with_a_capital() {
    let message = refusal(&format!(
        "http://www.celebritycruises.com/cruises?search={TERRY_FILTERS}"
    ))
    .to_string();
    assert!(
        message.chars().next().is_some_and(char::is_uppercase),
        "{message}"
    );
    assert!(message.ends_with('.'), "{message}");
}

/// Terry's example with the tracking parameters a browser's pasted URL can carry.
fn terrys_url_with_tracking() -> String {
    format!(
        "{TERRY_URL}&utm_source=newsletter&utm_medium=email&utm_campaign=winter&gclid=Cj0KCQ&fbclid=IwAR0"
    )
}

#[test]
fn tracking_parameters_give_the_same_request_as_without() {
    let plain = terrys_request();
    let tracked = search_request(&terrys_url_with_tracking())
        .expect("Tracking parameters do not stop a search");
    assert_eq!(tracked.method(), plain.method());
    assert_eq!(tracked.uri(), plain.uri());
    assert_eq!(tracked.headers(), plain.headers());
    assert_eq!(tracked.body(), plain.body());
}

#[test]
fn tracking_parameters_before_the_search_give_the_same_filters() {
    let url = format!("{CRUISES}?utm_source=newsletter&gclid=Cj0KCQ&search={TERRY_FILTERS}");
    assert_eq!(filters_of(&url), TERRY_FILTERS);
}

#[test]
fn another_currency_is_still_refused_beside_tracking_parameters() {
    let url = terrys_url_with_tracking().replace("currency=USD", "currency=GBP");
    let message = refusal(&url).to_string();
    assert!(message.contains("GBP"), "{message}");
}

#[test]
fn another_country_is_still_refused_beside_tracking_parameters() {
    let url = terrys_url_with_tracking().replace("country=USA", "country=GBR");
    let message = refusal(&url).to_string();
    assert!(message.contains("GBR"), "{message}");
}

#[test]
fn tracking_parameters_alone_are_not_a_search() {
    refusal(&format!("{CRUISES}?utm_source=newsletter&gclid=Cj0KCQ"));
}

#[test]
fn a_currency_given_twice_is_refused() {
    refusal(&format!(
        "{CRUISES}?search={TERRY_FILTERS}&currency=USD&currency=GBP"
    ));
}
