//! The harness's endpoint guard, which keeps a test from reaching AWS: only `http://localhost` and
//! `http://127.0.0.1` with a port are accepted. These tests need no `DynamoDB` Local, and always
//! run.

use crate::common::{check_endpoint, require_endpoint};

#[test]
fn a_local_endpoint_with_a_port_is_accepted() {
    for endpoint in [
        "http://localhost:8000",
        "http://127.0.0.1:8000",
        "http://localhost:1",
        "http://127.0.0.1:65535",
    ] {
        assert_eq!(check_endpoint(endpoint), Ok(()), "Endpoint {endpoint}");
        assert_eq!(require_endpoint(endpoint), endpoint);
    }
}

#[test]
fn any_other_endpoint_is_refused() {
    for endpoint in [
        "https://dynamodb.us-east-2.amazonaws.com",
        "http://localhost.example.com:8000",
        "http://10.0.0.1:8000",
        "",
        "http://localhost",
        "http://localhost:",
        "http://localhost:0",
        "http://localhost:65536",
        "http://localhost:80x",
        "http://localhost:8000/",
        "http://localhost:8000/path",
        "http://localhost:8000@example.com:80",
        "http://user@localhost:8000",
        "https://localhost:8000",
        "https://127.0.0.1:8000",
        "http://127.0.0.1.example.com:8000",
        "http://127.0.0.2:8000",
        "http://[::1]:8000",
        "localhost:8000",
        " http://localhost:8000",
        "http://localhost:8000 ",
        "HTTP://localhost:8000",
        "http://LOCALHOST:8000",
    ] {
        assert!(
            check_endpoint(endpoint).is_err(),
            "Endpoint {endpoint:?} MUST be refused"
        );
    }
}

#[test]
fn a_refusal_does_not_repeat_the_value() {
    let why = check_endpoint("https://dynamodb.us-east-2.amazonaws.com")
        .expect_err("An AWS endpoint is refused");
    assert!(
        why.starts_with("ITINERARYWATCH_DYNAMODB_LOCAL MUST be"),
        "The refusal names the variable first: {why}"
    );
    assert!(
        !why.contains("amazonaws"),
        "The refusal repeats the value: {why}"
    );
}

#[test]
#[should_panic(expected = "ITINERARYWATCH_DYNAMODB_LOCAL MUST be")]
fn requiring_an_aws_endpoint_panics() {
    let _ = require_endpoint("https://dynamodb.us-east-2.amazonaws.com");
}

#[test]
#[should_panic(expected = "ITINERARYWATCH_DYNAMODB_LOCAL MUST be")]
fn requiring_an_empty_endpoint_panics() {
    let _ = require_endpoint("");
}
