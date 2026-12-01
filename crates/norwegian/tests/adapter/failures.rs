//! Each way a call can fail to give a response worth reading, on each of the three calls, with its
//! reason, and no request after the failure (D9).
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use sailing::FailureReason;

use crate::common::{Fake, JOY_URLS, Reply, World, assert_fails, failure_of, fixture};

/// The names of the three calls, for messages.
const CALLS: [&str; 3] = ["search", "sailings", "events"];

/// A transport serving Joy's three responses, but `reply` for the `call`th request.
fn failing(call: usize, reply: Reply) -> Fake {
    let fake = World::joy().fake();
    fake.route(JOY_URLS[call], reply);
    fake
}

#[test]
fn no_response_is_unreachable_on_each_call() {
    for call in 0..3 {
        let fake = failing(call, Reply::none("The request failed: connection reset."));
        let read = assert_fails(&fake, FailureReason::Unreachable, call + 1);
        assert_eq!(
            read.responses.len(),
            call,
            "A response for each call that was answered: {}",
            CALLS[call]
        );
        assert_eq!(
            fake.urls(),
            JOY_URLS[..=call],
            "No request after the one with no response: {}",
            CALLS[call]
        );
        assert!(
            failure_of(&read, FailureReason::Unreachable)
                .detail
                .contains("connection reset"),
            "The detail says what the transport said: {}",
            CALLS[call]
        );
    }
}

#[test]
fn a_refusal_is_refused_on_each_call() {
    let akamai = fixture("constructed-akamai-403.html");
    for call in 0..3 {
        for (status, body) in [
            (403, akamai.clone()),
            (403, b"{}".to_vec()),
            (401, b"{}".to_vec()),
            (429, b"{}".to_vec()),
        ] {
            let reply = Reply::raw(status, &[("x-nclh-country", "us")], body);
            assert_fails(&failing(call, reply), FailureReason::Refused, call + 1);
        }
    }
}

#[test]
fn akamais_access_denied_page_is_refused_even_with_a_200() {
    let page = b"<html><head><title>Access Denied</title></head><body><h1>Access Denied</h1></body></html>";
    for call in 0..3 {
        let reply = Reply::raw(200, &[("x-nclh-country", "us")], page.as_slice());
        assert_fails(&failing(call, reply), FailureReason::Refused, call + 1);
    }
}

#[test]
fn a_maintenance_page_is_a_maintenance_page_on_each_call() {
    let page = b"<html><head><title>Site Maintenance</title></head><body>Back soon.</body></html>";
    for call in 0..3 {
        let reply = Reply::raw(503, &[("x-nclh-country", "us")], page.as_slice());
        assert_fails(
            &failing(call, reply),
            FailureReason::MaintenancePage,
            call + 1,
        );
    }
}

#[test]
fn another_status_is_an_http_status_on_each_call() {
    let page = fixture("constructed-500.html");
    for call in 0..3 {
        for (status, body) in [
            (500, page.clone()),
            (404, b"{}".to_vec()),
            (503, b"{}".to_vec()),
        ] {
            let reply = Reply::raw(status, &[("x-nclh-country", "us")], body);
            let read = assert_fails(&failing(call, reply), FailureReason::HttpStatus, call + 1);
            assert!(
                failure_of(&read, FailureReason::HttpStatus)
                    .detail
                    .contains(&status.to_string()),
                "The detail names the status {status}"
            );
        }
    }
}

#[test]
fn a_200_that_is_not_json_is_not_json_on_each_call() {
    let page = fixture("constructed-200-html.html");
    for call in 0..3 {
        let reply = Reply::raw(200, &[("x-nclh-country", "us")], page.clone());
        assert_fails(&failing(call, reply), FailureReason::NotJson, call + 1);
    }
}

#[test]
fn a_failed_read_returns_a_failure_and_never_a_partial_list() {
    // The events call fails: the sailing is not returned without its days.
    let fake = failing(2, Reply::none("The request timed out."));
    let read = fake.read();
    assert!(read.result.is_err(), "No sailing without its days");
}
