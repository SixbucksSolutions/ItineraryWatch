//! The cache values: one `ResponseCache` for each response that came back, in request order, and
//! the sentence a failed read's detail ends with.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use norwegian::ResponseCache;
use sailing::FailureReason;

use crate::common::{
    JOY_EVENTS_URL, JOY_SAILINGS_URL, Reply, SEARCH_URL, World, assert_fails, failure_of,
    sailings_of,
};

/// A `200` for the US market with these cache headers and a JSON body.
fn with_cache(body: &serde_json::Value, headers: &[(&str, &str)]) -> Reply {
    let mut all = vec![
        ("content-type", "application/json"),
        ("x-nclh-country", "us"),
    ];
    all.extend_from_slice(headers);
    Reply::raw(200, &all, body.to_string())
}

fn cache(url: &str, cdn: Option<&str>, upstream: Option<&str>) -> ResponseCache {
    ResponseCache {
        url: url.to_owned(),
        cdn_cache: cdn.map(str::to_owned),
        upstream_service_time: upstream.map(str::to_owned),
    }
}

/// A transport serving Joy's three responses, each with its own cache headers.
fn fake_with_cache() -> crate::common::Fake {
    let world = World::joy();
    let fake = world.fake();
    fake.route(
        SEARCH_URL,
        with_cache(
            &world.search,
            &[
                ("server-timing", "cdn-cache; desc=HIT"),
                ("x-envoy-upstream-service-time", "156"),
            ],
        ),
    );
    fake.route(
        JOY_SAILINGS_URL,
        with_cache(
            &world.sailings,
            &[
                ("server-timing", "edge; dur=8, cdn-cache; desc=REVALIDATE"),
                ("x-envoy-upstream-service-time", " 108 "),
            ],
        ),
    );
    fake.route(JOY_EVENTS_URL, with_cache(&world.events, &[]));
    fake
}

#[test]
fn each_response_holds_its_url_and_its_cache_values_in_request_order() {
    let fake = fake_with_cache();
    let read = fake.read();
    assert_eq!(sailings_of(&read).len(), 1, "The sailing is read");
    assert_eq!(
        read.responses,
        [
            cache(SEARCH_URL, Some("HIT"), Some("156")),
            cache(JOY_SAILINGS_URL, Some("REVALIDATE"), Some("108")),
            cache(JOY_EVENTS_URL, None, None),
        ],
        "The desc of cdn-cache and the trimmed upstream time, or None"
    );
}

#[test]
fn a_cache_value_that_is_absent_is_none_on_its_own() {
    let world = World::joy();
    let fake = world.fake();
    fake.route(
        SEARCH_URL,
        with_cache(&world.search, &[("x-envoy-upstream-service-time", "7")]),
    );
    fake.route(
        JOY_SAILINGS_URL,
        with_cache(
            &world.sailings,
            &[("server-timing", "cdn-cache; desc=MISS")],
        ),
    );
    fake.route(
        JOY_EVENTS_URL,
        with_cache(&world.events, &[("server-timing", "edge; dur=8")]),
    );
    let read = fake.read();
    assert_eq!(
        read.responses,
        [
            cache(SEARCH_URL, None, Some("7")),
            cache(JOY_SAILINGS_URL, Some("MISS"), None),
            cache(JOY_EVENTS_URL, None, None),
        ],
        "Each value is None when its header or entry is absent"
    );
}

#[test]
fn a_failed_reads_detail_ends_with_the_cache_sentence() {
    // The events call fails with a 500 that has no cache headers.
    let fake = fake_with_cache();
    fake.route(
        JOY_EVENTS_URL,
        Reply::raw(500, &[("x-nclh-country", "us")], "Server error."),
    );
    let read = assert_fails(&fake, FailureReason::HttpStatus, 3);
    let failure = failure_of(&read, FailureReason::HttpStatus);
    assert!(
        failure.detail.ends_with(
            " Cache (cdn-cache/x-envoy-upstream-service-time), request by request: HIT/156, REVALIDATE/108, none/none."
        ),
        "The failure's own sentence, a space, then the cache sentence: {}",
        failure.detail
    );
    assert_eq!(read.responses.len(), 3, "A response for each request");
}

#[test]
fn a_failure_on_the_first_request_with_no_response_has_no_cache_sentence() {
    let world = World::joy();
    let fake = world.fake();
    fake.route(
        SEARCH_URL,
        Reply::none("The request failed: connection reset."),
    );
    let read = assert_fails(&fake, FailureReason::Unreachable, 1);
    assert!(read.responses.is_empty(), "No response came back");
    let failure = failure_of(&read, FailureReason::Unreachable);
    assert!(
        !failure.detail.contains("Cache ("),
        "The detail is the sentence alone: {}",
        failure.detail
    );
}

#[test]
fn a_failure_after_a_response_with_no_response_to_it_counts_only_what_came_back() {
    let fake = fake_with_cache();
    fake.route(JOY_SAILINGS_URL, Reply::none("The request timed out."));
    let read = assert_fails(&fake, FailureReason::Unreachable, 2);
    assert_eq!(
        read.responses,
        [cache(SEARCH_URL, Some("HIT"), Some("156"))],
        "Only the search came back"
    );
    let failure = failure_of(&read, FailureReason::Unreachable);
    assert!(
        failure.detail.ends_with(
            " Cache (cdn-cache/x-envoy-upstream-service-time), request by request: HIT/156."
        ),
        "One pair, ending with a full stop: {}",
        failure.detail
    );
}

#[test]
fn the_response_that_failed_the_read_is_counted_with_its_own_cache_values() {
    // A 403 with cache headers on the search: it came back, so it has its entry.
    let world = World::joy();
    let fake = world.fake();
    fake.route(
        SEARCH_URL,
        Reply::raw(
            403,
            &[
                ("server-timing", "cdn-cache; desc=MISS"),
                ("x-envoy-upstream-service-time", "12"),
            ],
            "{}",
        ),
    );
    let read = assert_fails(&fake, FailureReason::Refused, 1);
    assert_eq!(
        read.responses,
        [cache(SEARCH_URL, Some("MISS"), Some("12"))],
        "The refusal's own values"
    );
    assert!(
        failure_of(&read, FailureReason::Refused).detail.ends_with(
            " Cache (cdn-cache/x-envoy-upstream-service-time), request by request: MISS/12."
        ),
        "The cache sentence has the refusal's pair"
    );
}
