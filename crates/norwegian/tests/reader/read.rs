//! What the Norwegian reader reports for the recorded search, with the recorded and constructed
//! sailings, and for a search that is empty.

use norwegian::{read, search_request};
use report::{CountUnit, CruiseLine, FailureReason, ProbeMethod, ProbeReport, ResultSummary};

use crate::common::{
    FETCHED_AT_TEXT, FIRST, FakeFetch, Reply, SEARCH_URL, SECOND, THIRD, fetched_at, fixture_json,
    header_values, param, query, recorded_search,
};

fn read_recorded() -> (ProbeReport, FakeFetch) {
    let fake = FakeFetch::recorded();
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    (report, fake)
}

fn summary(report: &ProbeReport) -> Vec<(String, Option<String>, Option<String>)> {
    report
        .results
        .as_ref()
        .expect("The report has results")
        .iter()
        .map(|result| {
            (
                result.ship.clone(),
                result.departure_date.clone(),
                result.itinerary_code.clone(),
            )
        })
        .collect()
}

fn entry(ship: &str, date: Option<&str>, code: &str) -> (String, Option<String>, Option<String>) {
    (
        ship.to_owned(),
        date.map(str::to_owned),
        Some(code.to_owned()),
    )
}

#[test]
fn the_recorded_search_is_read() {
    let (report, _) = read_recorded();
    assert_eq!(report.outcome(), report::Outcome::Read);
    assert_eq!(report.reason(), None);
    assert!(report.verdict.is_read());
}

#[test]
fn the_report_names_the_line_the_method_and_both_urls() {
    let (report, fake) = read_recorded();
    assert_eq!(report.line, CruiseLine::Norwegian);
    assert_eq!(report.method, ProbeMethod::PlainFetch);
    assert_eq!(report.search_url, SEARCH_URL);
    let expected = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(report.request_url, expected.uri().to_string());
    assert_eq!(report.request_url, fake.requests()[0].uri().to_string());
}

#[test]
fn the_report_holds_the_searchs_http_facts() {
    let (report, _) = read_recorded();
    assert_eq!(report.http.status, Some(200));
    assert_eq!(report.http.server.as_deref(), Some("istio-envoy"));
    assert_eq!(
        report.http.content_type.as_deref(),
        Some("application/json")
    );
    assert_eq!(report.http.cache_status, None);
    assert_eq!(report.http.age, None);
}

#[test]
fn the_cache_status_and_age_come_from_the_responses_headers() {
    let reply = Reply::recorded_search_with("recorded-search.json")
        .with_header(
            "server-timing",
            "cdn-cache; desc=HIT, edge; dur=1, ak_p; desc=\"x\";dur=1",
        )
        .with_header("age", "42");
    let fake = FakeFetch::recorded().search(reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(report.http.cache_status.as_deref(), Some("HIT"));
    assert_eq!(report.http.age.as_deref(), Some("42"));
}

#[test]
fn the_report_counts_13_itineraries() {
    let (report, _) = read_recorded();
    let count = report.count.expect("The report has a count");
    assert_eq!(count.value, 13);
    assert_eq!(count.unit, CountUnit::Itineraries);
}

#[test]
fn the_report_counts_itineraries_per_ship_from_the_ships_titles() {
    let (report, _) = read_recorded();
    let mut per_ship: Vec<(String, u64)> = report
        .per_ship
        .expect("The report has counts per ship")
        .into_iter()
        .map(|ship| (ship.ship, ship.count))
        .collect();
    per_ship.sort();
    let expected: Vec<(String, u64)> = [
        ("Norwegian Bliss", 3),
        ("Norwegian Dawn", 3),
        ("Norwegian Gem", 1),
        ("Norwegian Jewel", 1),
        ("Norwegian Joy", 2),
        ("Norwegian Pearl", 3),
    ]
    .into_iter()
    .map(|(ship, count)| (ship.to_owned(), count))
    .collect();
    assert_eq!(per_ship, expected);
}

#[test]
fn each_ship_count_carries_the_ships_own_code() {
    let (report, _) = read_recorded();
    let per_ship = report.per_ship.expect("The report has counts per ship");
    let pearl = per_ship
        .iter()
        .find(|ship| ship.ship == "Norwegian Pearl")
        .expect("Pearl is counted");
    assert_eq!(pearl.ship_code.as_deref(), Some("PEARL"));
}

#[test]
fn the_report_states_the_market_the_site_served() {
    let (report, _) = read_recorded();
    let market = report.market.expect("The report has a market");
    assert_eq!(market.country.as_deref(), Some("us"));
    assert_eq!(market.currency.as_deref(), Some("USD"));
}

#[test]
fn a_read_makes_the_search_request_then_three_sailings_requests() {
    let (_, fake) = read_recorded();
    let requests = fake.requests();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].uri().path(), "/api/v2/vacations/search");
    let paths: Vec<&str> = requests[1..]
        .iter()
        .map(|request| request.uri().path())
        .collect();
    assert_eq!(
        paths,
        [
            format!("/api/vacations/sailings/{FIRST}"),
            format!("/api/vacations/sailings/{SECOND}"),
            format!("/api/vacations/sailings/{THIRD}"),
        ]
    );
    for request in &requests {
        assert_eq!(request.method(), http::Method::GET);
    }
}

#[test]
fn each_sailings_request_asks_for_the_searchs_month() {
    let (_, fake) = read_recorded();
    for request in fake.sailings_requests() {
        assert_eq!(param(&request, "dates").as_deref(), Some("Jan-2028"));
    }
}

#[test]
fn each_sailings_request_states_the_market_and_a_browser_user_agent_too() {
    let (_, fake) = read_recorded();
    for request in fake.sailings_requests() {
        assert_eq!(header_values(&request, "cookie"), ["ak_country=USA"]);
        let agents = header_values(&request, "user-agent");
        assert!(agents.iter().all(|agent| agent.starts_with("Mozilla/5.0")));
        assert_eq!(agents.len(), 1);
    }
}

#[test]
fn the_search_request_made_is_the_one_search_request_builds() {
    let (_, fake) = read_recorded();
    let made = &fake.requests()[0];
    let built = search_request(SEARCH_URL).expect("A search it can read");
    assert_eq!(made.uri(), built.uri());
    let mut made_query = query(made);
    let mut built_query = query(&built);
    made_query.sort();
    built_query.sort();
    assert_eq!(made_query, built_query);
    assert_eq!(
        header_values(made, "cookie"),
        header_values(&built, "cookie")
    );
}

#[test]
fn the_three_sailings_requests_are_reported_as_read_subrequests() {
    let (report, _) = read_recorded();
    assert_eq!(report.subrequests.len(), 3);
    for (subrequest, code) in report.subrequests.iter().zip([FIRST, SECOND, THIRD]) {
        assert!(
            subrequest.verdict.is_read(),
            "{code}: {:?}",
            subrequest.verdict
        );
        assert!(
            subrequest
                .url
                .starts_with("https://www.ncl.com/api/vacations/sailings/")
        );
        assert!(subrequest.url.contains(code), "{}", subrequest.url);
        assert!(
            subrequest.url.contains("dates=Jan-2028"),
            "{}",
            subrequest.url
        );
        assert_eq!(subrequest.http.status, Some(200));
    }
}

#[test]
fn the_first_three_itineraries_have_one_result_for_each_sailing() {
    let (report, _) = read_recorded();
    let dated: Vec<_> = summary(&report)
        .into_iter()
        .filter(|(_, date, _)| date.is_some())
        .collect();
    assert_eq!(
        dated,
        [
            entry("Norwegian Pearl", Some("2028-01-15"), FIRST),
            entry("Norwegian Pearl", Some("2028-01-27"), SECOND),
            entry("Norwegian Dawn", Some("2028-01-04"), THIRD),
            entry("Norwegian Dawn", Some("2028-01-16"), THIRD),
        ]
    );
}

#[test]
fn six_stateroom_rows_of_one_sailing_are_one_result() {
    let (report, _) = read_recorded();
    let first: Vec<_> = summary(&report)
        .into_iter()
        .filter(|(_, _, code)| code.as_deref() == Some(FIRST))
        .collect();
    assert_eq!(first, [entry("Norwegian Pearl", Some("2028-01-15"), FIRST)]);
}

#[test]
fn the_other_ten_itineraries_are_listed_without_a_departure() {
    let (report, _) = read_recorded();
    let undated: Vec<_> = summary(&report)
        .into_iter()
        .filter(|(_, date, _)| date.is_none())
        .collect();
    assert_eq!(undated.len(), 10);
    let search = recorded_search();
    let expected_codes: Vec<String> = search["itineraries"]
        .as_array()
        .expect("Itineraries")
        .iter()
        .skip(3)
        .map(|itinerary| itinerary["code"].as_str().expect("A code").to_owned())
        .collect();
    let mut codes: Vec<String> = undated
        .iter()
        .map(|(_, _, code)| code.clone().expect("A code"))
        .collect();
    codes.sort();
    let mut expected_sorted = expected_codes;
    expected_sorted.sort();
    assert_eq!(codes, expected_sorted);
}

#[test]
fn the_results_follow_the_searchs_own_order() {
    let (report, _) = read_recorded();
    let codes: Vec<String> = summary(&report)
        .into_iter()
        .map(|(_, _, code)| code.expect("A code"))
        .collect();
    let search = recorded_search();
    let mut expected: Vec<String> = Vec::new();
    for itinerary in search["itineraries"].as_array().expect("Itineraries") {
        let code = itinerary["code"].as_str().expect("A code").to_owned();
        let sailings = if code == THIRD { 2 } else { 1 };
        for _ in 0..sailings {
            expected.push(code.clone());
        }
    }
    assert_eq!(codes, expected);
}

#[test]
fn a_result_carries_its_itinerarys_title() {
    let (report, _) = read_recorded();
    let results = report.results.expect("The report has results");
    let first: &ResultSummary = results
        .iter()
        .find(|result| result.itinerary_code.as_deref() == Some(FIRST))
        .expect("The first itinerary is a result");
    assert_eq!(
        first.title.as_deref(),
        Some("12-Day Caribbean Round-trip Philadelphia: San Juan & Dominican Republic")
    );
}

#[test]
fn fetched_at_is_the_given_time_in_utc_to_the_second() {
    let (report, _) = read_recorded();
    assert_eq!(report.fetched_at, FETCHED_AT_TEXT);
}

#[test]
fn a_plain_fetch_report_has_no_browser_facts() {
    let (report, _) = read_recorded();
    assert!(report.browser.is_none());
}

#[test]
fn the_report_serialises_as_a_read_with_a_null_reason() {
    let (report, _) = read_recorded();
    let json = serde_json::to_value(&report).expect("Serialises");
    assert_eq!(json["outcome"], "read");
    assert!(json["reason"].is_null());
    assert!(json.as_object().expect("An object").contains_key("reason"));
    assert_eq!(json["fetchedAt"], FETCHED_AT_TEXT);
    assert!(json["browser"].is_null());
    assert_eq!(json["line"], "norwegian");
    assert_eq!(json["method"], "plain_fetch");
    assert_eq!(json["count"]["value"], 13);
    assert_eq!(json["count"]["unit"], "itineraries");
}

#[test]
fn the_detail_is_one_sentence_starting_with_a_capital() {
    let (report, _) = read_recorded();
    assert!(report.detail.chars().next().is_some_and(char::is_uppercase));
}

#[test]
fn the_same_search_with_its_durations_in_another_order_is_read() {
    let url = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=9-14,15&sort=duration_desc";
    let fake = FakeFetch::recorded();
    let report = read(url, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
}

#[test]
fn an_empty_search_the_site_confirmed_is_a_read_of_nothing() {
    let fake =
        FakeFetch::recorded().search(Reply::recorded_search_with("constructed-search-empty.json"));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    let count = report.count.expect("The report has a count");
    assert_eq!(count.value, 0);
    assert_eq!(count.unit, CountUnit::Itineraries);
    assert_eq!(report.results.unwrap_or_default().len(), 0);
    assert_eq!(report.subrequests.len(), 0);
    assert!(!report.notes.is_empty(), "An empty read says so in a note");
    assert_eq!(fake.requests().len(), 1);
    assert_eq!(fake.sailings_requests().len(), 0);
}

#[test]
fn an_empty_search_without_its_filters_echoed_is_not_a_confirmed_empty() {
    let mut empty = fixture_json("constructed-search-empty.json");
    empty.as_object_mut().expect("An object").remove("filters");
    let fake = FakeFetch::recorded().search(Reply::search_json(&empty));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(!report.verdict.is_read(), "{:?}", report.verdict);
    assert!(matches!(
        report.reason(),
        Some(
            FailureReason::EmptyUnconfirmed
                | FailureReason::FiltersNotEchoed
                | FailureReason::UnexpectedShape
        )
    ));
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn a_search_url_with_tracking_parameters_reads_the_same_search() {
    let tracked = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&utm_source=google&utm_campaign=caribbean&gclid=abc123";
    let (plain_report, plain_fake) = read_recorded();
    let fake = FakeFetch::recorded();
    let report = read(tracked, &fake, fetched_at()).expect("A search with tracking parameters");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(report.search_url, tracked);
    assert_eq!(report.request_url, plain_report.request_url);
    assert_eq!(report.results, plain_report.results);
    let uris = |fake: &FakeFetch| -> Vec<String> {
        fake.requests()
            .iter()
            .map(|request| request.uri().to_string())
            .collect()
    };
    assert_eq!(uris(&fake), uris(&plain_fake));
}
