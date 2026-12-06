//! API Gateway's HTTP API payload format 2.0: the request event in, the response out.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

/// The one request header the API reads.
const AUTHORIZATION: &str = "authorization";

/// One request, from an HTTP API's payload format 2.0 event.
///
/// **Only the `Authorization` header is kept**: no cookie, and no other header, is read.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiRequest {
    /// The method, as `requestContext.http.method` gives it, such as `GET`.
    pub method: String,
    /// The path, `rawPath`, as the event holds it, with no query string. **API Gateway has
    /// already percent-decoded it**, reserved characters included, so a `%2F` arrives as a
    /// segment break, and **the API MUST NOT decode any part of it again** (D128). Live requests
    /// from the host on 2026-12-05 found it: `GET /%77atches` at 9:54:42pm EST was answered as
    /// `/watches`, and `DELETE /users/a%2Fb` at 9:55:30pm EST as a path of three segments.
    pub path: String,
    /// The query string, `rawQueryString`, as the event holds it, with no `?`, and empty when
    /// there is none. Only the sailings' routes read it (E0.8-T01-S02, D125).
    pub query: String,
    /// The `Authorization` header's value as received, if any.
    pub authorization: Option<String>,
    /// The body's bytes, decoded from base64 when `isBase64Encoded` is true, if any.
    pub body: Option<Vec<u8>>,
}

/// `Debug` holds the method and the path and hides the header's value and the body, which hold a
/// token and MAY hold an address.
impl fmt::Debug for ApiRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiRequest")
            .field("method", &self.method)
            .field("path", &self.path)
            .field("query", &self.query)
            .field("authorization", &self.authorization.as_ref().map(|_| ".."))
            .field("body", &self.body.as_ref().map(Vec::len))
            .finish()
    }
}

/// Why an event is not a payload format 2.0 request: a sentence that names the field and never
/// holds its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadEvent(&'static str);

impl fmt::Display for BadEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for BadEvent {}

impl ApiRequest {
    /// The request in `event`: `requestContext.http.method` and `rawPath`, which MUST be strings;
    /// `rawQueryString`, a string if present, and empty when absent or null; `headers`, an object
    /// of strings if present, whose names are compared lower-cased; and `body`, a string if
    /// present, decoded from standard base64 when `isBase64Encoded` is true.
    ///
    /// # Errors
    ///
    /// A [`BadEvent`] when a field is missing or of the wrong type, or a body said to be base64
    /// is not.
    pub fn from_event(event: &Value) -> Result<Self, BadEvent> {
        let method = event
            .pointer("/requestContext/http/method")
            .and_then(Value::as_str)
            .ok_or(BadEvent(
                "The event has no `requestContext.http.method` string.",
            ))?;
        let path = event
            .get("rawPath")
            .and_then(Value::as_str)
            .ok_or(BadEvent("The event has no `rawPath` string."))?;
        let query = match event.get("rawQueryString") {
            None | Some(Value::Null) => "",
            Some(Value::String(query)) => query.as_str(),
            Some(_) => return Err(BadEvent("The event's `rawQueryString` is not a string.")),
        };
        let headers = match event.get("headers") {
            None | Some(Value::Null) => &Map::new(),
            Some(Value::Object(headers)) => headers,
            Some(_) => return Err(BadEvent("The event's `headers` is not an object.")),
        };
        let mut authorization = None;
        for (name, value) in headers {
            let value = value
                .as_str()
                .ok_or(BadEvent("The event holds a header that is not a string."))?;
            if name.eq_ignore_ascii_case(AUTHORIZATION) {
                if authorization.is_some() {
                    return Err(BadEvent(
                        "The event holds the `Authorization` header twice.",
                    ));
                }
                authorization = Some(value.to_owned());
            }
        }
        let encoded = match event.get("isBase64Encoded") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(encoded)) => *encoded,
            Some(_) => return Err(BadEvent("The event's `isBase64Encoded` is not a boolean.")),
        };
        let body = match event.get("body") {
            None | Some(Value::Null) => None,
            Some(Value::String(body)) if encoded => Some(
                STANDARD
                    .decode(body)
                    .map_err(|_| BadEvent("The event's body is not base64, as it says it is."))?,
            ),
            Some(Value::String(body)) => Some(body.clone().into_bytes()),
            Some(_) => return Err(BadEvent("The event's `body` is not a string.")),
        };
        Ok(Self {
            method: method.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            authorization,
            body,
        })
    }
}

/// One response, for an HTTP API's payload format 2.0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiResponse {
    /// The HTTP status.
    pub status: u16,
    /// The headers, each name once.
    pub headers: Vec<(String, String)>,
    /// The body: JSON, the demo page's HTML, or empty for a 204.
    pub body: String,
}

/// The header every response carries (D104): no shared cache MAY store it.
pub(crate) const CACHE_CONTROL: (&str, &str) = ("Cache-Control", "private, no-store");

impl ApiResponse {
    /// The value of the header `name`, compared in any case, if the response carries it.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The response as payload format 2.0 gives it back to API Gateway:
    /// `{"statusCode", "headers", "body", "isBase64Encoded": false}`.
    #[must_use]
    pub fn to_event(&self) -> Value {
        let headers: Map<String, Value> = self
            .headers
            .iter()
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect();
        json!({
            "statusCode": self.status,
            "headers": headers,
            "body": self.body,
            "isBase64Encoded": false,
        })
    }

    /// A JSON response with `status` and `body`, and the headers every JSON response carries.
    pub(crate) fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            headers: vec![
                (CACHE_CONTROL.0.to_owned(), CACHE_CONTROL.1.to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ],
            body: body.to_string(),
        }
    }

    /// A JSON response with `status` and `body` whose `Cache-Control` is `cache_control`, in place
    /// of `private, no-store`: a sailing's history only (E0.8-T01-S02, D83, D120).
    pub(crate) fn json_cached(status: u16, body: &Value, cache_control: &str) -> Self {
        let mut response = Self::json(status, body);
        for (name, value) in &mut response.headers {
            if name.eq_ignore_ascii_case(CACHE_CONTROL.0) {
                cache_control.clone_into(value);
            }
        }
        response
    }

    /// A 204 with no body and no `Content-Type`, as `DELETE /watches/{id}` answers.
    pub(crate) fn no_content() -> Self {
        Self {
            status: 204,
            headers: vec![(CACHE_CONTROL.0.to_owned(), CACHE_CONTROL.1.to_owned())],
            body: String::new(),
        }
    }

    /// An error: `{"error": code, "message": message}` with `status`.
    pub(crate) fn error(status: u16, code: &str, message: &str) -> Self {
        Self::json(status, &json!({"error": code, "message": message}))
    }

    /// The 400 for an event that is not a payload format 2.0 request ([`ApiRequest::from_event`]),
    /// whose message holds nothing the event held.
    #[must_use]
    pub fn bad_event() -> Self {
        Self::error(
            400,
            "bad_request",
            "The request could not be read as an HTTP request.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event() -> Value {
        json!({
            "version": "2.0",
            "routeKey": "$default",
            "rawPath": "/users/abc",
            "rawQueryString": "a=1",
            "cookies": ["__session=cookie-token"],
            "headers": {"authorization": "Bearer a.b.c", "content-type": "application/json"},
            "requestContext": {"http": {"method": "PATCH", "path": "/users/abc"}},
            "body": "{\"timeZone\":null}",
            "isBase64Encoded": false
        })
    }

    #[test]
    fn a_request_is_read_from_its_event() {
        let request = ApiRequest::from_event(&event()).expect("A request");
        assert_eq!(request.method, "PATCH");
        assert_eq!(request.path, "/users/abc");
        assert_eq!(request.query, "a=1");
        assert_eq!(request.authorization.as_deref(), Some("Bearer a.b.c"));
        assert_eq!(request.body.as_deref(), Some(&b"{\"timeZone\":null}"[..]));
    }

    #[test]
    fn a_header_name_is_matched_in_any_case_and_a_cookie_is_never_read() {
        let mut upper = event();
        upper["headers"] = json!({"Authorization": "Bearer x.y.z"});
        assert_eq!(
            ApiRequest::from_event(&upper)
                .expect("A request")
                .authorization
                .as_deref(),
            Some("Bearer x.y.z")
        );
        let mut cookie_only = event();
        cookie_only["headers"] = json!({"cookie": "__session=a.b.c"});
        let request = ApiRequest::from_event(&cookie_only).expect("A request");
        assert_eq!(request.authorization, None);
        let mut twice = event();
        twice["headers"] = json!({"authorization": "Bearer a", "AUTHORIZATION": "Bearer b"});
        assert!(ApiRequest::from_event(&twice).is_err());
    }

    #[test]
    fn missing_headers_and_body_are_none() {
        let mut bare = event();
        let object = bare.as_object_mut().expect("An object");
        object.remove("headers");
        object.remove("body");
        object.remove("isBase64Encoded");
        object.remove("rawQueryString");
        let request = ApiRequest::from_event(&bare).expect("A request");
        assert_eq!(request.query, "");
        assert_eq!(request.authorization, None);
        assert_eq!(request.body, None);
        let mut null = event();
        null["headers"] = Value::Null;
        null["body"] = Value::Null;
        null["rawQueryString"] = Value::Null;
        assert_eq!(
            ApiRequest::from_event(&null).map(|request| request.query),
            Ok(String::new())
        );
    }

    #[test]
    fn a_base64_body_is_decoded() {
        let mut encoded = event();
        encoded["body"] = json!(STANDARD.encode(b"{\"timeZone\":\"Asia/Tokyo\"}"));
        encoded["isBase64Encoded"] = json!(true);
        let request = ApiRequest::from_event(&encoded).expect("A request");
        assert_eq!(
            request.body.as_deref(),
            Some(&b"{\"timeZone\":\"Asia/Tokyo\"}"[..])
        );
        encoded["body"] = json!("not base64!");
        let error = ApiRequest::from_event(&encoded).expect_err("Refused");
        assert!(!error.to_string().contains("not base64!"));
    }

    #[test]
    fn a_malformed_event_is_refused_with_no_value_in_the_error() {
        let mut cases = Vec::new();
        for (pointer, value) in [
            ("/requestContext/http/method", json!(1)),
            ("/rawPath", json!(null)),
            ("/headers", json!(["authorization"])),
            ("/headers/authorization", json!(5)),
            ("/body", json!({"a": 1})),
            ("/isBase64Encoded", json!("true")),
            ("/rawQueryString", json!(["watch=x"])),
        ] {
            let mut case = event();
            *case.pointer_mut(pointer).expect("A field") = value;
            cases.push(case);
        }
        cases.push(json!({}));
        cases.push(json!(null));
        cases.push(json!("GET /"));
        cases.push(json!({"rawPath": "/", "requestContext": {}}));
        for case in cases {
            let error = ApiRequest::from_event(&case).expect_err("Refused");
            let text = error.to_string();
            assert!(text.starts_with("The "), "{text}");
            assert!(!text.contains("a.b.c"), "{text}");
        }
    }

    #[test]
    fn debug_hides_the_token_and_the_body() {
        let request = ApiRequest::from_event(&event()).expect("A request");
        let text = format!("{request:?}");
        assert!(!text.contains("a.b.c"), "{text}");
        assert!(!text.contains("timeZone"), "{text}");
    }

    #[test]
    fn a_cached_response_replaces_the_cache_header_by_name_and_keeps_one() {
        let response = ApiResponse::json_cached(200, &json!({}), "private, max-age=60");
        assert_eq!(
            response.header("cache-control"),
            Some("private, max-age=60")
        );
        assert_eq!(
            response
                .headers
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case("cache-control"))
                .count(),
            1
        );
        assert_eq!(response.header("content-type"), Some("application/json"));
    }

    #[test]
    fn a_response_is_written_as_payload_format_2() {
        let response = ApiResponse::error(404, "not_found", "Nothing is here.");
        assert_eq!(response.header("cache-control"), Some("private, no-store"));
        assert_eq!(response.header("CONTENT-TYPE"), Some("application/json"));
        assert_eq!(response.header("Allow"), None);
        assert_eq!(
            response.to_event(),
            json!({
                "statusCode": 404,
                "headers": {"Cache-Control": "private, no-store", "Content-Type": "application/json"},
                "body": "{\"error\":\"not_found\",\"message\":\"Nothing is here.\"}",
                "isBase64Encoded": false
            })
        );
        let bad = ApiResponse::bad_event();
        assert_eq!(bad.status, 400);
        let body: Value = serde_json::from_str(&bad.body).expect("JSON");
        assert_eq!(body["error"], "bad_request");
    }
}
