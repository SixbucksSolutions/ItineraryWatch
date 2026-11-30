//! A search of several pages: how many requests the adapter makes, which `skip` each has, and
//! what it does when a page is short, long, empty or disagrees with the first. Every test counts
//! the requests made. The pages are made up from the recorded response (`page_of`): copies of its
//! cruises with their own ids, ship names and start dates, inside the search's window.

use sailing::FailureReason;
use serde_json::Value;

use crate::common::{
    FakeFetch, TERRY_FILTERS, assert_fails_after, assert_run, body_of, cruise_n, cruises_mut,
    expect_failure, json_200, page_of, pages_of, read_terrys_search, recorded_days,
};

fn serving_pages_then_error(pages: &[Value]) -> FakeFetch {
    let mut replies: Vec<_> = pages.iter().map(|page| Ok(json_200(page))).collect();
    replies.push(Err(celebrity::FetchError(
        "The connection reset".to_owned(),
    )));
    FakeFetch::scripted(replies)
}

#[test]
fn one_page_of_six_is_one_request() {
    let fetch = FakeFetch::serving(&recorded_days());
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(sailings.len(), 6);
    assert_eq!(fetch.count(), 1);
    assert_eq!(fetch.skips(), [0]);
}

#[test]
fn a_total_of_30_is_two_pages_of_24_and_6_in_order() {
    let fetch = FakeFetch::serving_pages(&pages_of(30));
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 2, "Two requests");
    assert_eq!(fetch.skips(), [0, 24]);
    assert_run(&sailings, 0..30);
}

#[test]
fn every_page_asks_the_same_search_24_at_a_time() {
    let fetch = FakeFetch::serving_pages(&pages_of(30));
    read_terrys_search(&fetch).expect("The search reads");
    let bodies: Vec<Value> = fetch.requests().iter().map(body_of).collect();
    assert_eq!(bodies.len(), 2);
    for body in &bodies {
        assert_eq!(body["variables"]["filters"], TERRY_FILTERS);
        assert_eq!(body["variables"]["sort"]["by"], "NIGHTS");
        assert_eq!(body["variables"]["pagination"]["count"], 24);
        assert!(body["variables"].get("currency").is_none());
    }
    assert_eq!(bodies[0]["query"], bodies[1]["query"]);
}

#[test]
fn a_total_of_55_is_three_pages() {
    let fetch = FakeFetch::serving_pages(&pages_of(55));
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 3);
    assert_eq!(fetch.skips(), [0, 24, 48]);
    assert_run(&sailings, 0..55);
}

#[test]
fn exactly_24_is_one_request_and_no_second() {
    let fetch = FakeFetch::serving_pages(&pages_of(24));
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 1, "One request and no second");
    assert_eq!(fetch.skips(), [0]);
    assert_run(&sailings, 0..24);
}

#[test]
fn exactly_48_is_two_requests_and_no_third() {
    let fetch = FakeFetch::serving_pages(&pages_of(48));
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 2);
    assert_eq!(fetch.skips(), [0, 24]);
    assert_run(&sailings, 0..48);
}

#[test]
fn exactly_120_is_five_requests_and_every_record_in_order() {
    let fetch = FakeFetch::serving_pages(&pages_of(120));
    let sailings = read_terrys_search(&fetch).expect("The search reads");
    assert_eq!(fetch.count(), 5, "Five requests and no sixth");
    assert_eq!(fetch.skips(), [0, 24, 48, 72, 96]);
    assert_run(&sailings, 0..120);
}

#[test]
fn a_total_of_121_is_incomplete_after_the_first_page() {
    let fetch = FakeFetch::serving_pages(&pages_of(121));
    assert_fails_after(&fetch, FailureReason::Incomplete, 1);
    assert_eq!(fetch.skips(), [0]);
}

#[test]
fn a_far_larger_total_is_incomplete_after_the_first_page() {
    let fetch = FakeFetch::serving(&page_of(5_000, 0..24));
    assert_fails_after(&fetch, FailureReason::Incomplete, 1);
}

#[test]
fn an_empty_first_page_of_total_0_is_unconfirmed_after_one_request() {
    let fetch = FakeFetch::serving(&page_of(0, 0..0));
    assert_fails_after(&fetch, FailureReason::EmptyUnconfirmed, 1);
}

#[test]
fn an_empty_first_page_is_unconfirmed_whatever_its_total() {
    let fetch = FakeFetch::serving(&page_of(6, 0..0));
    assert_fails_after(&fetch, FailureReason::EmptyUnconfirmed, 1);
    let fetch = FakeFetch::serving(&page_of(200, 0..0));
    assert_fails_after(&fetch, FailureReason::EmptyUnconfirmed, 1);
}

#[test]
fn an_empty_later_page_is_incomplete() {
    let pages = [page_of(30, 0..24), page_of(30, 0..0)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::Incomplete, 2);
    assert_eq!(fetch.skips(), [0, 24]);
}

#[test]
fn an_empty_later_page_as_the_site_answers_past_the_end_is_incomplete() {
    // Celebrity answers a page past the end with a total of 0 and no cruises.
    let pages = [page_of(30, 0..24), page_of(0, 0..0)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::Incomplete, 2);
}

#[test]
fn a_later_page_shorter_than_what_is_left_is_incomplete() {
    let pages = [page_of(30, 0..24), page_of(30, 24..29)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::Incomplete, 2);
}

#[test]
fn a_middle_page_shorter_than_24_is_incomplete_and_the_next_is_not_asked() {
    let pages = [page_of(60, 0..24), page_of(60, 24..40), page_of(60, 40..60)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::Incomplete, 2);
    assert_eq!(fetch.skips(), [0, 24]);
}

#[test]
fn a_total_that_differs_on_the_second_page_is_an_unexpected_shape() {
    let pages = [page_of(30, 0..24), page_of(31, 24..30)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_total_that_differs_on_a_third_page_is_an_unexpected_shape() {
    let pages = [page_of(55, 0..24), page_of(55, 24..48), page_of(54, 48..55)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 3);
}

#[test]
fn a_page_holding_more_than_what_is_left_is_an_unexpected_shape() {
    let pages = [page_of(30, 0..24), page_of(30, 24..31)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_page_holding_more_than_24_is_an_unexpected_shape() {
    let pages = [page_of(60, 0..24), page_of(60, 24..49)];
    let fetch = FakeFetch::serving_pages(&pages);
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_first_page_holding_more_than_24_is_an_unexpected_shape() {
    let fetch = FakeFetch::serving(&page_of(60, 0..25));
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 1);
}

#[test]
fn a_first_page_holding_more_than_its_total_is_an_unexpected_shape() {
    let fetch = FakeFetch::serving(&page_of(5, 0..6));
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 1);
}

#[test]
fn a_fetch_error_on_the_second_page_is_unreachable_and_no_list() {
    let fetch = serving_pages_then_error(&[page_of(30, 0..24)]);
    let result = read_terrys_search(&fetch);
    expect_failure(result, FailureReason::Unreachable);
    assert_eq!(fetch.count(), 2);
    assert_eq!(fetch.skips(), [0, 24]);
}

#[test]
fn a_fetch_error_on_the_fifth_page_is_unreachable() {
    let fetch = serving_pages_then_error(&pages_of(120)[..4]);
    assert_fails_after(&fetch, FailureReason::Unreachable, 5);
}

#[test]
fn a_duplicate_across_pages_is_an_unexpected_shape() {
    let mut second = page_of(30, 24..30);
    cruises_mut(&mut second)[0] = cruise_n(3);
    let fetch = FakeFetch::serving_pages(&[page_of(30, 0..24), second]);
    assert_fails_after(&fetch, FailureReason::UnexpectedShape, 2);
}

#[test]
fn a_first_page_holding_fewer_than_24_of_a_larger_total_is_incomplete_after_one_request() {
    for (total, held) in [(30, 6), (60, 23), (121, 24 - 1)] {
        let fetch = FakeFetch::serving(&page_of(total, 0..held));
        assert_fails_after(&fetch, FailureReason::Incomplete, 1);
        assert_eq!(fetch.skips(), [0], "Page 2 is not requested");
    }
}

#[test]
fn a_first_page_holding_fewer_than_its_total_is_incomplete_after_one_request() {
    let fetch = FakeFetch::serving(&page_of(5, 0..4));
    assert_fails_after(&fetch, FailureReason::Incomplete, 1);
}
