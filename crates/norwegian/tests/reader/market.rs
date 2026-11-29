//! The Norwegian reader checks the market of every read (D33): a search or a sailings response
//! from another market, or from one the site did not name, is not the search the user asked for.

use norwegian::read;
use report::FailureReason;
use serde_json::Value;

use crate::common::{
    FIRST, FakeFetch, Reply, SEARCH_URL, SECOND, THIRD, fetched_at, recorded_search,
};

fn search_reply_with_currency_at(index: usize, currency: &str) -> Reply {
    let mut search: Value = recorded_search();
    search["itineraries"][index]["currencyCode"] = Value::String(currency.to_owned());
    Reply::search_json(&search)
}

#[test]
fn a_search_served_for_the_uk_market_is_another_market_and_makes_no_sailings_request() {
    let reply =
        Reply::recorded_search_with("recorded-search.json").with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().search(reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.reason(),
        Some(FailureReason::OtherMarket),
        "{}",
        report.detail
    );
    assert_eq!(fake.requests().len(), 1);
    assert_eq!(report.subrequests.len(), 0);
    assert!(report.detail.chars().next().is_some_and(char::is_uppercase));
}

#[test]
fn the_market_the_site_served_is_reported_when_it_is_not_the_searchs() {
    let reply =
        Reply::recorded_search_with("recorded-search.json").with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().search(reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    let market = report.market.expect("The report names the market it saw");
    assert_eq!(market.country.as_deref(), Some("gb"));
}

#[test]
fn a_search_that_does_not_say_its_market_is_another_market() {
    let reply =
        Reply::recorded_search_with("recorded-search.json").without_header("x-nclh-country");
    let fake = FakeFetch::recorded().search(reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.reason(),
        Some(FailureReason::OtherMarket),
        "{}",
        report.detail
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn a_search_priced_in_pounds_is_another_market_even_when_it_says_us() {
    let fake = FakeFetch::recorded().search(search_reply_with_currency_at(5, "GBP"));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.reason(),
        Some(FailureReason::OtherMarket),
        "{}",
        report.detail
    );
    assert_eq!(fake.requests().len(), 1);
}

#[test]
fn the_first_itinerarys_currency_is_checked_too() {
    let fake = FakeFetch::recorded().search(search_reply_with_currency_at(0, "GBP"));
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.reason(),
        Some(FailureReason::OtherMarket),
        "{}",
        report.detail
    );
}

#[test]
fn an_empty_search_from_another_market_is_not_a_confirmed_empty() {
    let reply = Reply::recorded_search_with("constructed-search-empty.json")
        .with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().search(reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.reason(),
        Some(FailureReason::OtherMarket),
        "{}",
        report.detail
    );
}

#[test]
fn a_sailings_response_for_the_uk_market_fails_its_subrequest_and_leaves_the_search_read() {
    let reply =
        Reply::recorded_sailings_with("constructed-sailings-PEARL12PHLPHIBGISLUANUSJUPOPPHL.json")
            .with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().sailings(SECOND, reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert!(report.verdict.is_read(), "{:?}", report.verdict);
    assert_eq!(fake.requests().len(), 4);
    assert!(report.subrequests[0].verdict.is_read());
    assert_eq!(
        report.subrequests[1].verdict.reason(),
        Some(FailureReason::OtherMarket)
    );
    assert!(report.subrequests[2].verdict.is_read());
    let results = report.results.expect("The report has results");
    let second: Vec<_> = results
        .iter()
        .filter(|result| result.itinerary_code.as_deref() == Some(SECOND))
        .collect();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].departure_date, None);
    let dated = results
        .iter()
        .filter(|result| result.departure_date.is_some())
        .count();
    assert_eq!(
        dated, 3,
        "The sailings of {FIRST} and {THIRD} are still read"
    );
}

#[test]
fn the_search_market_is_still_reported_when_a_sailings_response_is_for_another_market() {
    let reply =
        Reply::recorded_sailings_with("recorded-sailings-PEARL12PHLPHISLUBGIANUSJUPOPPHL.json")
            .with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().sailings(FIRST, reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    let market = report.market.expect("The report has a market");
    assert_eq!(market.country.as_deref(), Some("us"));
    assert_eq!(market.currency.as_deref(), Some("USD"));
}

#[test]
fn a_sailings_response_for_another_market_in_the_third_fails_only_that_subrequest() {
    let reply = Reply::recorded_sailings_with(
        "constructed-sailings-DAWN12JAXNPIFPOPOPSAMTOVANUPHISJUJAX.json",
    )
    .with_header("x-nclh-country", "gb");
    let fake = FakeFetch::recorded().sailings(THIRD, reply);
    let report = read(SEARCH_URL, &fake, fetched_at()).expect("A search it can read");
    assert_eq!(
        report.subrequests[2].verdict.reason(),
        Some(FailureReason::OtherMarket)
    );
    assert!(report.subrequests[0].verdict.is_read());
    assert!(report.subrequests[1].verdict.is_read());
}
