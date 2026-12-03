//! The HTTP API's payload 2.0 in and out: `ApiRequest::from_event` over a realistic event, a
//! base64 body, an event with no `requestContext`, and `ApiResponse::to_event`; and a request
//! that arrives as an event goes through the handler.

use api_lambda::{ApiRequest, ApiResponse};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use crate::common::{Harness, Token, assert_nothing_stored};

/// A minimal payload 2.0 event for `method` and `path`, with lower-case header names.
fn event(method: &str, path: &str, headers: &Value) -> Value {
    json!({
        "version": "2.0",
        "routeKey": "$default",
        "rawPath": path,
        "rawQueryString": "",
        "headers": headers,
        "requestContext": {
            "accountId": "anonymous",
            "apiId": "api-test",
            "domainName": "api.example.com",
            "http": {
                "method": method,
                "path": path,
                "protocol": "HTTP/1.1",
                "sourceIp": "192.0.2.1",
                "userAgent": "tests"
            },
            "requestId": "req-test",
            "routeKey": "$default",
            "stage": "$default",
            "time": "02/Dec/2026:12:00:00 +0000",
            "timeEpoch": 1_796_212_800_000_u64
        },
        "isBase64Encoded": false
    })
}

#[test]
fn an_event_gives_the_method_the_path_and_the_authorization_header() {
    let event = event(
        "GET",
        "/users/3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13",
        &json!({"authorization": "Bearer abc.def.ghi", "host": "api.example.com"}),
    );
    let request = ApiRequest::from_event(&event).expect("A good event");
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/users/3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13");
    assert_eq!(request.authorization.as_deref(), Some("Bearer abc.def.ghi"));
    assert_eq!(request.body, None);
}

#[test]
fn an_event_without_an_authorization_header_has_none() {
    let event = event("GET", "/", &json!({"host": "api.example.com"}));
    let request = ApiRequest::from_event(&event).expect("A good event");
    assert_eq!(request.authorization, None);
}

#[test]
fn a_plain_body_is_its_bytes() {
    let mut event = event(
        "PATCH",
        "/users/x",
        &json!({"content-type": "application/json"}),
    );
    event["body"] = json!(r#"{"timeZone":"Europe/Paris"}"#);
    let request = ApiRequest::from_event(&event).expect("A good event");
    assert_eq!(
        request.body.as_deref(),
        Some(br#"{"timeZone":"Europe/Paris"}"#.as_slice())
    );
}

#[test]
fn a_base64_body_is_decoded() {
    let mut event = event(
        "PATCH",
        "/users/x",
        &json!({"content-type": "application/json"}),
    );
    event["body"] = json!(STANDARD.encode(r#"{"timeZone":"Asia/Tokyo"}"#));
    event["isBase64Encoded"] = json!(true);
    let request = ApiRequest::from_event(&event).expect("A good event");
    assert_eq!(
        request.body.as_deref(),
        Some(br#"{"timeZone":"Asia/Tokyo"}"#.as_slice())
    );
}

#[test]
fn a_base64_body_that_is_not_base64_is_a_bad_event() {
    let mut event = event("PATCH", "/users/x", &json!({}));
    event["body"] = json!("***not base64***");
    event["isBase64Encoded"] = json!(true);
    assert!(ApiRequest::from_event(&event).is_err());
}

#[test]
fn an_event_with_no_request_context_is_a_bad_event() {
    let mut event = event("GET", "/", &json!({}));
    event
        .as_object_mut()
        .expect("An object")
        .remove("requestContext");
    assert!(ApiRequest::from_event(&event).is_err());
}

#[test]
fn an_event_with_no_method_is_a_bad_event() {
    let mut event = event("GET", "/", &json!({}));
    event["requestContext"]["http"]
        .as_object_mut()
        .expect("An object")
        .remove("method");
    assert!(ApiRequest::from_event(&event).is_err());
}

#[test]
fn something_that_is_not_an_event_is_a_bad_event() {
    for not_an_event in [json!(null), json!("GET /"), json!([1, 2]), json!({})] {
        assert!(ApiRequest::from_event(&not_an_event).is_err());
    }
}

#[test]
fn a_bad_events_error_has_text() {
    let Err(error) = ApiRequest::from_event(&json!({})) else {
        panic!("An empty object was accepted as an event");
    };
    assert_ne!(error.to_string(), "");
}

#[test]
fn a_response_becomes_a_payload_2_event_with_a_plain_body() {
    let response = ApiResponse {
        status: 201,
        headers: vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            ("Cache-Control".to_owned(), "private, no-store".to_owned()),
        ],
        body: r#"{"ok":true}"#.to_owned(),
    };
    let event = response.to_event();
    assert_eq!(event["statusCode"], 201);
    assert_eq!(event["body"], r#"{"ok":true}"#);
    assert_eq!(event["isBase64Encoded"], false);
    let headers = event["headers"].as_object().expect("Headers are an object");
    let value_of = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .and_then(|(_, value)| value.as_str())
    };
    assert_eq!(value_of("content-type"), Some("application/json"));
    assert_eq!(value_of("cache-control"), Some("private, no-store"));
}

#[test]
fn a_response_header_is_found_by_a_name_in_any_case() {
    let response = ApiResponse {
        status: 200,
        headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
        body: String::new(),
    };
    assert_eq!(response.header("content-type"), Some("text/plain"));
    assert_eq!(response.header("CONTENT-TYPE"), Some("text/plain"));
    assert_eq!(response.header("x-absent"), None);
}

#[test]
fn a_handled_event_answers_as_an_event_with_a_status_and_a_cache_header() {
    let mut harness = Harness::new();
    let token = Token::alice();
    let event = event(
        "POST",
        "/login",
        &json!({"authorization": token.bearer(), "content-length": "0"}),
    );
    let request = ApiRequest::from_event(&event).expect("A good event");
    let reply = harness.send(&request);
    assert_eq!(reply.status(), 200);

    let answer = reply.0.to_event();
    assert_eq!(answer["statusCode"], 200);
    assert_eq!(answer["isBase64Encoded"], false);
    assert_eq!(answer["body"], reply.body());
    let headers = answer["headers"]
        .as_object()
        .expect("Headers are an object");
    assert!(
        headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("cache-control")
                && value == "private, no-store")
    );
}

#[test]
fn a_session_cookie_in_an_event_is_not_a_login() {
    let mut harness = Harness::new();
    let token = Token::alice().encode();
    let mut event = event(
        "POST",
        "/login",
        &json!({"cookie": format!("__session={token}")}),
    );
    event["cookies"] = json!([format!("__session={token}")]);
    let request = ApiRequest::from_event(&event).expect("A good event");

    let reply = harness.send(&request);

    reply.assert_error(401, "unauthorized");
    assert_nothing_stored(&harness.store);
}
