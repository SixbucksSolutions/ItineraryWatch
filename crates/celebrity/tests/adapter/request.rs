//! The request the adapter makes for each page, how the search URL's `sort` becomes the request's,
//! and the URLs it refuses before it makes any.

use sailing::ReadError;
use serde_json::{Value, json};

use crate::common::{
    FakeFetch, GRAPH_URL, TERRY_FILTERS, TERRY_URL, body_of, header, read, read_terrys_search,
    recorded_days,
};

const CRUISES: &str = "https://www.celebritycruises.com/cruises";

/// The request the adapter makes for `url`, read over the recorded response (one page).
fn first_request(url: &str) -> http::Request<Vec<u8>> {
    let fetch = FakeFetch::serving(&recorded_days());
    read(url, &fetch).expect("The search reads");
    assert_eq!(fetch.count(), 1, "Exactly one request");
    fetch.requests().remove(0)
}

fn terrys_request() -> http::Request<Vec<u8>> {
    first_request(TERRY_URL)
}

/// Terry's search with another `sort` parameter, or none.
fn terry_with_sort(sort: Option<&str>) -> String {
    let base = TERRY_URL.replace("&sort=by:NIGHTS|order:DESC", "");
    match sort {
        Some(sort) => format!("{base}&sort={sort}"),
        None => base,
    }
}

/// The `sort` variable of the request the adapter makes for Terry's search with this `sort`.
fn sent_sort(sort: Option<&str>) -> Value {
    body_of(&first_request(&terry_with_sort(sort)))["variables"]["sort"].clone()
}

fn assert_not_a_search(url: &str) {
    let fetch = FakeFetch::serving(&recorded_days());
    match read(url, &fetch) {
        Err(ReadError::NotASearch(sentence)) => assert!(
            sentence.chars().next().is_some_and(char::is_uppercase),
            "The sentence starts with a capital: {sentence:?}"
        ),
        other => panic!("{url} MUST be refused as not a search, got {other:?}"),
    }
    assert_eq!(fetch.count(), 0, "No request is made for {url}");
}

#[test]
fn the_request_is_a_post_to_the_graph_endpoint() {
    let request = terrys_request();
    assert_eq!(request.method(), http::Method::POST);
    assert_eq!(request.uri().to_string(), GRAPH_URL);
}

#[test]
fn the_request_has_exactly_the_headers_the_contract_lists() {
    let request = terrys_request();
    let mut names: Vec<String> = request
        .headers()
        .keys()
        .map(|name| name.as_str().to_ascii_lowercase())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "accept",
            "brand",
            "cache-control",
            "content-type",
            "country",
            "currency",
            "language",
            "office",
            "user-agent",
        ]
    );
}

#[test]
fn the_headers_state_the_us_market_and_ask_for_json() {
    let request = terrys_request();
    for (name, value) in [
        ("Accept", "application/json"),
        ("Content-Type", "application/json"),
        ("Brand", "C"),
        ("Country", "USA"),
        ("Currency", "USD"),
        ("Language", "en"),
        ("Office", "MIA"),
        ("Cache-Control", "no-cache"),
    ] {
        assert_eq!(header(&request, name), Some(value), "The {name} header");
    }
}

#[test]
fn the_user_agent_is_desktop_chrome_142() {
    let request = terrys_request();
    let user_agent = header(&request, "User-Agent").expect("A User-Agent is sent");
    assert!(user_agent.starts_with("Mozilla/5.0"), "{user_agent}");
    assert!(user_agent.contains("Chrome/142"), "{user_agent}");
}

#[test]
fn no_cookie_session_or_apollo_header_is_sent() {
    let request = terrys_request();
    for name in request.headers().keys() {
        let name = name.as_str().to_ascii_lowercase();
        assert!(
            name != "cookie" && name != "x-session-id" && !name.starts_with("apollographql-"),
            "{name} MUST NOT be sent"
        );
    }
    assert_eq!(header(&request, "Cookie"), None);
    assert_eq!(header(&request, "X-Session-Id"), None);
}

#[test]
fn the_body_is_the_query_and_the_variables_and_nothing_else() {
    let body = body_of(&terrys_request());
    let mut keys: Vec<&str> = body
        .as_object()
        .expect("The body is an object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["query", "variables"]);
    let mut variables: Vec<&str> = body["variables"]
        .as_object()
        .expect("The variables are an object")
        .keys()
        .map(String::as_str)
        .collect();
    variables.sort_unstable();
    assert_eq!(variables, ["filters", "pagination", "sort"]);
}

#[test]
fn the_variables_are_the_filters_the_sort_and_the_first_page() {
    let variables = body_of(&terrys_request())["variables"].clone();
    assert_eq!(variables["filters"], TERRY_FILTERS);
    assert_eq!(
        variables["sort"],
        json!({ "by": "NIGHTS", "order": "DESC" })
    );
    assert_eq!(variables["pagination"], json!({ "count": 24, "skip": 0 }));
}

#[test]
fn the_request_has_no_currency_variable() {
    let body = body_of(&terrys_request());
    assert!(body["variables"].get("currency").is_none());
    assert!(body["variables"]["filters"].is_string());
}

#[test]
fn the_query_declares_its_variables_and_asks_for_the_days() {
    let body = body_of(&terrys_request());
    let query: String = body["query"]
        .as_str()
        .expect("The query is text")
        .split_whitespace()
        .collect();
    for wanted in [
        "$sort:CruiseSearchSort",
        "$pagination:CruiseSearchPagination",
        "cruiseSearch(filters:$filters,sort:$sort,pagination:$pagination)",
        "results{totalcruises{id",
        "masterSailing{itinerary{namecodesailingNightsship{codename}}}",
        "sailings{idstartDateitinerary{codedays{numbertypeports{activityarrivalTimedepartureTimeport{codenameregion}}}}",
        "stateroomClassPricing{price{currency{code}}stateroomClass{id}}",
    ] {
        assert!(
            query.contains(wanted),
            "The query asks for {wanted}: {query}"
        );
    }
    assert!(
        !query.contains("amount") && !query.contains("price{value"),
        "The query asks for no price value"
    );
}

#[test]
fn the_request_is_built_for_the_search_given() {
    let url = "https://www.celebritycruises.com/cruises?search=nights:gte9|startDate:2028-01-01~2028-01-31&sort=by:PRICE|order:ASC";
    let body = body_of(&first_request(url));
    assert_eq!(
        body["variables"]["filters"],
        "nights:gte9|startDate:2028-01-01~2028-01-31"
    );
    assert_eq!(
        body["variables"]["sort"],
        json!({ "by": "PRICE", "order": "ASC" })
    );
}

#[test]
fn no_sort_is_the_recommended_sort() {
    assert_eq!(sent_sort(None), json!({ "by": "RECOMMENDED" }));
}

#[test]
fn the_recommended_sort_is_the_recommended_sort_with_or_without_an_order() {
    for sort in [
        "by:RECOMMENDED",
        "by:RECOMMENDED|order:ASC",
        "by:RECOMMENDED|order:DESC",
    ] {
        assert_eq!(
            sent_sort(Some(sort)),
            json!({ "by": "RECOMMENDED" }),
            "sort={sort}"
        );
    }
}

#[test]
fn a_sort_by_and_order_is_sent_as_the_site_sends_it() {
    assert_eq!(
        sent_sort(Some("by:NIGHTS|order:DESC")),
        json!({ "by": "NIGHTS", "order": "DESC" })
    );
    assert_eq!(
        sent_sort(Some("by:PRICE|order:ASC")),
        json!({ "by": "PRICE", "order": "ASC" })
    );
}

#[test]
fn a_sort_by_alone_is_sent_by_alone() {
    assert_eq!(sent_sort(Some("by:PRICE")), json!({ "by": "PRICE" }));
    assert_eq!(sent_sort(Some("by:NIGHTS")), json!({ "by": "NIGHTS" }));
}

#[test]
fn a_bad_sort_is_not_a_search_and_makes_no_request() {
    for sort in [
        "order:DESC",
        "by:NIGHTS|colour:RED",
        "by:NIGHTS|by:PRICE",
        "by:NIGHTS|order:DESC|order:ASC",
        "by:",
        "by:NIGHTS|order:",
        "NIGHTS",
        "",
    ] {
        assert_not_a_search(&terry_with_sort(Some(sort)));
    }
}

#[test]
fn a_url_that_is_not_a_search_makes_no_request() {
    for url in [
        "https://www.royalcaribbean.com/cruises?search=nights:9~11".to_owned(),
        "http://www.celebritycruises.com/cruises?search=nights:9~11".to_owned(),
        format!("{CRUISES}/other?search={TERRY_FILTERS}"),
        format!("{CRUISES}?nothing=here"),
        format!("{CRUISES}?search="),
        TERRY_URL.replace("currency=USD", "currency=GBP"),
        TERRY_URL.replace("country=USA", "country=GBR"),
        "not a url".to_owned(),
    ] {
        assert_not_a_search(&url);
    }
}

#[test]
fn a_refused_url_is_checked_before_the_fetch_is_asked() {
    let fetch = FakeFetch::failing("The network is down");
    assert!(matches!(
        read("not a url", &fetch),
        Err(ReadError::NotASearch(_))
    ));
    assert_eq!(fetch.count(), 0);
    assert!(read_terrys_search(&fetch).is_err());
    assert_eq!(fetch.count(), 1);
}
