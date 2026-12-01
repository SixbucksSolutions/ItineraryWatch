//! The requests: their order, URLs and headers.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use std::collections::BTreeMap;

use serde_json::json;

use crate::common::{
    CHROME_USER_AGENT, Fake, JOY_CODE, JOY_EVENTS_URL, JOY_PACKAGE, JOY_URLS, Reply, World,
    events_body, header, joy_record, row, sailings_of, sequence_of, set_selected, standard_days,
};

#[test]
fn every_request_is_a_get_with_the_four_headers_and_no_body() {
    let fake = World::joy().fake();
    fake.read();
    let requests = fake.requests();
    assert_eq!(requests.len(), 3, "Three requests");
    for request in &requests {
        assert_eq!(request.method(), http::Method::GET, "{}", request.uri());
        assert!(request.body().is_empty(), "No body: {}", request.uri());
        let headers: BTreeMap<&str, &str> = request
            .headers()
            .iter()
            .map(|(name, value)| (name.as_str(), value.to_str().expect("A text header")))
            .collect();
        assert_eq!(
            headers,
            BTreeMap::from([
                ("accept", "application/json, text/plain, */*"),
                ("cache-control", "no-cache"),
                ("cookie", "ak_country=USA"),
                ("user-agent", CHROME_USER_AGENT),
            ]),
            "Exactly v0.2's four headers and no other cookie: {}",
            request.uri()
        );
        assert!(
            header(request, "user-agent").is_some_and(|agent| agent.contains("Chrome/142.")),
            "A Chrome 142 User-Agent"
        );
    }
}

#[test]
fn the_urls_are_the_searchs_sailings_and_events_urls_and_nothing_else() {
    let fake = World::joy().fake();
    fake.read();
    assert_eq!(fake.urls(), JOY_URLS, "The three URLs, exactly");
    let requests = fake.requests();
    assert_eq!(
        requests[1].uri().query(),
        Some("dates=Jan-2028"),
        "The sailings call carries the search's dates and no other parameter"
    );
    assert_eq!(
        requests[2].uri().query(),
        None,
        "The events call has no query, and no cache-busting parameter"
    );
    assert_eq!(
        requests[2].uri().path(),
        format!("/api/vacations/events/{JOY_CODE}/package/{JOY_PACKAGE}"),
        "The events call is for the itinerary and the sailing row's package"
    );
}

#[test]
fn the_events_call_uses_the_sailing_rows_own_package() {
    // The search's package differs from the sailing row's: the row's is the one asked for.
    let mut world = World::joy();
    world.search["itineraries"][0]["packageId"] = json!("11111111");
    let fake = world.fake();
    let read = fake.read();
    assert_eq!(sailings_of(&read), [joy_record()], "The sailing is read");
    assert_eq!(
        fake.urls(),
        JOY_URLS,
        "The events URL holds the row's package"
    );
}

#[test]
fn a_searchs_months_are_carried_to_the_sailings_call_and_a_later_month_is_read() {
    // A search of January and February: Joy's January sailing, and a February one.
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028,Feb-2028&durations=15,9-14&sort=duration_desc";
    let search_url = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028,Feb-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0";
    let sailings_url = "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028,Feb-2028";
    let february_events = events_body(JOY_CODE, "27216625", "2028-02-10", &standard_days(9));
    let mut world = World::joy();
    set_selected(&mut world.search, "dates", &["Jan-2028", "Feb-2028"]);
    let rows = world.sailings["pricingStateRooms"]
        .as_array_mut()
        .expect("Rows");
    rows.push(row(
        "63722",
        "27216625",
        "2028-02-10",
        "2028-02-19",
        &sequence_of(&february_events),
        "INSIDE",
    ));
    let fake = Fake::new();
    fake.route(search_url, Reply::json(&world.search));
    fake.route(sailings_url, Reply::json(&world.sailings));
    fake.route(JOY_EVENTS_URL, Reply::json(&world.events));
    fake.route(
        "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216625",
        Reply::json(&february_events),
    );
    let read = fake.read_url(url);
    let sailings = sailings_of(&read);
    assert_eq!(sailings.len(), 2, "Both sailings: {:?}", read.result);
    assert_eq!(sailings[0], joy_record(), "January's first");
    assert_eq!(
        sailings[1].departure.to_string(),
        "2028-02-10",
        "Then February's"
    );
    assert_eq!(sailings[1].days.len(), 10, "February's 10 days");
    assert_eq!(
        read.dropped_outside_months, 0,
        "Neither is outside the months"
    );
    assert_eq!(
        fake.urls(),
        [
            search_url,
            sailings_url,
            JOY_EVENTS_URL,
            "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216625",
        ],
        "The sailings call carries both months"
    );
}
