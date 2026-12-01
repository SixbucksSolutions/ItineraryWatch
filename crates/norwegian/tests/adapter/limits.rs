//! The limits: 49 requests, and the deadline (D89).
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use norwegian::{DEADLINE, MAX_REQUESTS, REQUEST_ALLOWANCE};
use sailing::FailureReason;

use crate::common::{
    JOY_EVENTS_URL, JOY_SAILINGS_URL, JOY_URLS, Reply, SEARCH_URL, World, assert_reads_joy,
    events_body, failure_of, generated, plus, row, sailings_body, sailings_of, sequence_of,
    standard_days,
};

#[test]
fn the_limits_are_the_decided_ones() {
    assert_eq!(MAX_REQUESTS, 49, "D89's request limit");
    assert_eq!(DEADLINE.as_secs(), 780, "D89's deadline");
    assert_eq!(
        REQUEST_ALLOWANCE.as_secs(),
        30,
        "A request's two 15-second windows"
    );
}

#[test]
fn a_read_of_exactly_49_requests_succeeds() {
    // 24 itineraries of one sailing each: 1 + 24 + 24 requests.
    let fake = generated(24, 1);
    let read = fake.read();
    assert_eq!(
        sailings_of(&read).len(),
        24,
        "All 24 sailings: {:?}",
        read.result
    );
    assert_eq!(fake.count(), 49, "Exactly 49 requests");
    assert_eq!(read.responses.len(), 49, "A cache entry for each");
    assert_eq!(read.dropped_outside_months, 0, "Nothing dropped");
}

#[test]
fn more_than_49_requests_is_incomplete_and_stops_as_soon_as_the_need_is_known() {
    // 20 itineraries of two January sailings each need 1 + 20 + 40 requests. After the sailings
    // call of the 9th itinerary (the 26th request), 26 + 2 events calls + 2 for each of the
    // 11 itineraries to come is 50, so the read stops there, with 49 not reached.
    let fake = generated(20, 2);
    let read = fake.read();
    let failure = failure_of(&read, FailureReason::Incomplete);
    assert!(
        failure.detail.contains("49"),
        "The detail says the read would need more than 49 requests: {}",
        failure.detail
    );
    assert!(fake.count() <= 49, "At most 49 requests: {}", fake.count());
    assert_eq!(
        fake.count(),
        26,
        "The read stops when it knows it needs more than 49: 1 + 8 itineraries of 3 + 1"
    );
    assert_eq!(
        fake.urls().last().map(String::as_str),
        Some("https://www.ncl.com/api/vacations/sailings/TEST08?dates=Jan-2028"),
        "The last request is the 9th itinerary's sailings call"
    );
}

#[test]
fn the_need_is_counted_after_the_search_before_any_sailings_call() {
    // 24 itineraries need at least 1 + 48 requests, which is 49, so a read of them all goes on.
    // With 2 sailings in the first itinerary the need is 50 once its sailings call is read.
    let fake = generated(24, 2);
    let read = fake.read();
    failure_of(&read, FailureReason::Incomplete);
    assert_eq!(
        fake.count(),
        2,
        "The search and the first itinerary's sailings call"
    );
}

#[test]
fn a_sailing_outside_the_months_needs_no_events_call() {
    // 24 itineraries, one January sailing each, and the first with a February one besides: the
    // February sailing's events are not needed, so the read is the 49 requests and succeeds.
    let fake = generated(24, 1);
    let code = "TEST00";
    let sailings_url = format!("https://www.ncl.com/api/vacations/sailings/{code}?dates=Jan-2028");
    let january = events_body(code, "7000", "2028-01-02", &standard_days(9));
    let sequence = sequence_of(&january);
    let rows = vec![
        row(
            "8000",
            "7000",
            "2028-01-02",
            &plus("2028-01-02", 9),
            &sequence,
            "INSIDE",
        ),
        row(
            "8001",
            "7001",
            "2028-02-02",
            &plus("2028-02-02", 9),
            &sequence,
            "INSIDE",
        ),
    ];
    fake.route(&sailings_url, Reply::json(&sailings_body(code, &rows)));
    let read = fake.read();
    assert_eq!(sailings_of(&read).len(), 24, "The 24 January sailings");
    assert_eq!(
        fake.count(),
        49,
        "49 requests: no events call for the February sailing"
    );
    assert_eq!(read.dropped_outside_months, 1, "One sailing dropped");
}

#[test]
fn a_clock_that_passes_the_deadline_before_a_request_stops_the_read_before_it() {
    // The clock is 751 seconds on after the second request: the third is not made.
    let fake = World::joy().fake().with_steps(&[0, 751]);
    let read = fake.read();
    let failure = failure_of(&read, FailureReason::Incomplete);
    assert!(
        failure.detail.contains("780"),
        "The detail names the 780-second deadline: {}",
        failure.detail
    );
    assert_eq!(fake.urls(), JOY_URLS[..2], "The events request is not made");
}

#[test]
fn exactly_750_seconds_spent_still_makes_the_request() {
    let fake = World::joy().fake().with_steps(&[0, 750]);
    assert_reads_joy(&fake, 3);
}

#[test]
fn the_deadline_is_checked_before_each_request() {
    // Past the allowance after the search: not even the first sailings call is made.
    let fake = World::joy().fake().with_steps(&[751]);
    let read = fake.read();
    failure_of(&read, FailureReason::Incomplete);
    assert_eq!(fake.urls(), [SEARCH_URL], "Only the search was made");
    // 750 seconds after the first and 1 more after the second: the third is refused.
    let fake = World::joy().fake().with_steps(&[300, 451]);
    let read = fake.read();
    failure_of(&read, FailureReason::Incomplete);
    assert_eq!(fake.urls(), [SEARCH_URL, JOY_SAILINGS_URL], "Two requests");
}

#[test]
fn a_clock_that_never_moves_never_runs_out() {
    let fake = World::joy().fake();
    assert_reads_joy(&fake, 3);
    assert_eq!(
        fake.urls().last().map(String::as_str),
        Some(JOY_EVENTS_URL),
        "The events call"
    );
}

#[test]
fn the_deadline_stops_a_read_of_many_requests_at_the_first_request_past_it() {
    // 100 seconds after each request: 700 seconds are spent before the 8th request, which is made,
    // and 800 before the 9th, which is not.
    let fake = generated(24, 1).with_steps(&[100; 49]);
    let read = fake.read();
    let failure = failure_of(&read, FailureReason::Incomplete);
    assert!(failure.detail.contains("780"), "{}", failure.detail);
    assert_eq!(fake.count(), 8, "Eight requests: {:?}", fake.urls());
}
