//! The API's shared rules: authentication before the route's 404, one fixed 401 whatever the
//! reason, 404 `not_found` for a path that is no route, 405 `method_not_allowed` with `Allow`
//! for a known path with another method, and the headers and error shape of every response.

use std::collections::BTreeSet;

use serde_json::json;

use api_lambda::ApiResponse;

use crate::common::{
    Harness, ISSUER, Token, assert_nothing_stored, other_key, public_key_secrets, random_id,
    request,
};

/// One token for each way the verifier refuses.
fn refused_tokens() -> Vec<Token> {
    let [pem_secret, der_secret] = public_key_secrets();
    vec![
        Token::alice().signed_by(other_key()),
        Token::alice().alg_none(),
        Token::alice().hs256_with(&pem_secret),
        Token::alice().hs256_with(&der_secret),
        Token::alice().with("iss", json!(format!("{ISSUER}/"))),
        Token::alice().with("exp", json!(1)),
        Token::alice().with("nbf", json!(u32::MAX)),
        Token::alice().with("iat", json!(u32::MAX)),
        Token::alice().without("azp"),
        Token::alice().with("sts", json!("pending")),
        Token::alice().without("sub"),
        Token::alice().without("iat"),
    ]
}

#[test]
fn every_way_of_being_refused_gets_the_same_401() {
    let mut harness = Harness::new();
    let first = harness.call("POST", "/login", None, None);
    first.assert_error(401, "unauthorized");

    for token in refused_tokens() {
        let reply = harness.login(&token);
        reply.assert_error(401, "unauthorized");
        assert_eq!(reply.body(), first.body());
    }
    for authorization in ["Basic dXNlcjpwYXNz", "Bearer", "Bearer garbage", ""] {
        let mut request = request("POST", "/login", None, None);
        request.authorization = Some(authorization.to_owned());
        let reply = harness.send(&request);
        reply.assert_error(401, "unauthorized");
        assert_eq!(reply.body(), first.body());
    }
}

#[test]
fn the_401_names_no_reason() {
    let reply = Harness::new().login(&Token::alice().with("sts", json!("pending")));

    let message = reply.json()["message"]
        .as_str()
        .expect("A message")
        .to_lowercase();
    for reason in [
        "pending",
        "expired",
        "signature",
        "issuer",
        "algorithm",
        "status",
        "party",
    ] {
        assert!(
            !message.contains(reason),
            "The message names a reason: {message}"
        );
    }
}

#[test]
fn a_token_in_the_session_cookie_alone_is_401_on_every_route() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    let token = Token::alice().encode();
    let routes = [
        ("POST", "/login".to_owned()),
        ("GET", format!("/users/{id}")),
        ("PATCH", format!("/users/{id}")),
    ];
    for (method, path) in routes {
        let event = json!({
            "version": "2.0",
            "routeKey": "$default",
            "rawPath": path,
            "rawQueryString": "",
            "cookies": [format!("__session={token}")],
            "headers": {"cookie": format!("__session={token}")},
            "requestContext": {"http": {"method": method, "path": path}},
            "body": r#"{"timeZone":"Europe/Paris"}"#,
            "isBase64Encoded": false
        });
        let request = api_lambda::ApiRequest::from_event(&event).expect("A good event");

        harness.send(&request).assert_error(401, "unauthorized");
    }
}

#[test]
fn a_cookie_does_not_stand_in_for_a_header_that_is_not_a_bearer() {
    let mut harness = Harness::new();
    let token = Token::alice().encode();
    let event = json!({
        "version": "2.0",
        "routeKey": "$default",
        "rawPath": "/login",
        "rawQueryString": "",
        "cookies": [format!("__session={token}")],
        "headers": {
            "cookie": format!("__session={token}"),
            "authorization": "Basic dXNlcjpwYXNz"
        },
        "requestContext": {"http": {"method": "POST", "path": "/login"}},
        "isBase64Encoded": false
    });
    let request = api_lambda::ApiRequest::from_event(&event).expect("A good event");

    harness.send(&request).assert_error(401, "unauthorized");

    assert_nothing_stored(&harness.store);
}

#[test]
fn an_unknown_path_is_404_not_found() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    for path in [
        "/nope".to_owned(),
        "/login/".to_owned(),
        "/users".to_owned(),
        "/users/".to_owned(),
        format!("/users/{id}/"),
        format!("/users/{id}/extra"),
        format!("/other/{id}"),
        "//".to_owned(),
        "/Login".to_owned(),
    ] {
        let reply = harness.get(&path, Some(&Token::alice()));
        assert_eq!(reply.status(), 404, "GET {path}");
        assert_eq!(reply.error_code(), "not_found", "GET {path}");
    }
}

#[test]
fn an_unknown_path_is_404_not_found_for_every_method() {
    let mut harness = Harness::new();
    for method in ["GET", "POST", "PATCH", "PUT", "DELETE"] {
        let reply = harness.call(method, "/nope", Some(&Token::alice()), None);
        reply.assert_error(404, "not_found");
    }
}

#[test]
fn delete_login_is_405_with_an_allow_header() {
    let mut harness = Harness::new();

    let reply = harness.call("DELETE", "/login", Some(&Token::alice()), None);

    reply.assert_error(405, "method_not_allowed");
    assert!(allowed(&reply).contains("POST"));
}

#[test]
fn get_login_is_405_and_allows_post() {
    let mut harness = Harness::new();

    let reply = harness.get("/login", Some(&Token::alice()));

    reply.assert_error(405, "method_not_allowed");
    assert!(allowed(&reply).contains("POST"));
    assert!(!allowed(&reply).contains("GET"));
}

#[test]
fn a_user_route_with_another_method_is_405_and_allows_get_and_patch() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    for method in ["PUT", "DELETE", "POST"] {
        let reply = harness.call(method, &format!("/users/{id}"), Some(&Token::alice()), None);

        reply.assert_error(405, "method_not_allowed");
        let allow = allowed(&reply);
        assert!(
            allow.contains("GET") && allow.contains("PATCH"),
            "{method}: {allow:?}"
        );
        assert!(!allow.contains(method), "{method}: {allow:?}");
    }
}

/// Every method a request to `/` might carry but `OPTIONS`, `HEAD` included.
const ROOT_METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "TRACE"];

#[test]
fn the_root_is_the_one_404_an_unknown_path_is_for_every_method() {
    // E0.8-T04-S01 removed v0.7's demo page (D120 9, D139): `/` is no route, so no method is
    // answered there, a method no route has (405) included. `OPTIONS` is the preflight's 204 on
    // every path since E0.9-T02-S01 (D152), and is tested below.
    let mut harness = Harness::new();
    let unknown = harness.get("/nope", None);
    unknown.assert_error(404, "not_found");
    for method in ROOT_METHODS {
        for token in [
            None,
            Some(Token::alice()),
            Some(Token::alice().signed_by(other_key())),
        ] {
            let request = request(method, "/", token.as_ref(), Some("{}"));

            let handled = harness.respond(&request);

            assert_eq!(handled.response, unknown.0, "{method} /");
            assert_eq!(handled.route, "other", "{method} /");
            assert_eq!(handled.refusal, None, "{method} /");
            assert_eq!(handled.queued, 0, "{method} /");
            assert_eq!(handled.response.header("allow"), None, "{method} /");
            assert_eq!(
                handled.response.header("content-type"),
                unknown.header("content-type")
            );
        }
    }
}

#[test]
fn options_on_the_root_is_the_preflight_every_path_answers() {
    // D152: `OPTIONS` is the same 204 on every path, `/` included, so a preflight tells no path
    // from another.
    let mut harness = Harness::new();
    let known = harness.respond(&request("OPTIONS", "/login", None, None));
    assert_eq!(known.response.status, 204);
    for token in [
        None,
        Some(Token::alice()),
        Some(Token::alice().signed_by(other_key())),
    ] {
        let handled = harness.respond(&request("OPTIONS", "/", token.as_ref(), Some("{}")));

        assert_eq!(handled.response, known.response, "OPTIONS /");
        assert_eq!(handled.response.body, "", "OPTIONS /");
        assert_eq!(handled.route, "other", "OPTIONS /");
        assert_eq!(handled.refusal, None, "OPTIONS /");
        assert_eq!(handled.queued, 0, "OPTIONS /");
    }
}

#[test]
fn the_root_no_longer_serves_a_page_or_a_policy() {
    // Proves the check below can find a page before its absence is believed.
    let page = ApiResponse {
        status: 200,
        headers: vec![
            (
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            ),
            (
                "Content-Security-Policy".to_owned(),
                "default-src 'self'".to_owned(),
            ),
        ],
        body: "<html></html>".to_owned(),
    };
    assert!(page.header("content-security-policy").is_some());
    assert!(page.body.contains("<html"));

    let reply = Harness::new().get("/", None);

    assert_eq!(reply.status(), 404);
    assert_eq!(reply.header("content-security-policy"), None);
    assert_eq!(reply.header("content-type"), Some("application/json"));
    assert!(!reply.body().contains("<html"));
}

#[test]
fn a_405_for_a_user_route_does_not_name_a_user() {
    let mut harness = Harness::new();

    let reply = harness.call(
        "DELETE",
        &format!("/users/{}", random_id()),
        Some(&Token::alice()),
        None,
    );

    reply.assert_error(405, "method_not_allowed");
}

#[test]
fn every_response_carries_cache_control_private_no_store() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    let responses = [
        harness.get("/", None),
        harness.login(&Token::alice()),
        harness.login(&Token::alice().without("sts")),
        harness.get(&format!("/users/{id}"), Some(&Token::alice())),
        harness.get(&format!("/users/{}", random_id()), Some(&Token::alice())),
        harness.get(&format!("/users/{id}"), None),
        harness.call("DELETE", "/login", Some(&Token::alice()), None),
        harness.get("/nope", Some(&Token::alice())),
        harness.patch(&id.to_string(), Some(&Token::alice()), "{}"),
        harness.patch(
            &id.to_string(),
            Some(&Token::alice()),
            r#"{"timeZone":null}"#,
        ),
    ];
    for reply in &responses {
        assert_eq!(reply.header("cache-control"), Some("private, no-store"));
        assert_eq!(reply.header("CACHE-CONTROL"), Some("private, no-store"));
    }
}

#[test]
fn every_json_answer_is_application_json() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    let responses = [
        harness.login(&Token::alice()),
        harness.login(&Token::bob().without("sub")),
        harness.get(&format!("/users/{id}"), Some(&Token::alice())),
        harness.get("/nope", Some(&Token::alice())),
        harness.call("DELETE", "/login", Some(&Token::alice()), None),
    ];
    for reply in &responses {
        assert_eq!(reply.header("content-type"), Some("application/json"));
    }
}

/// The methods an `Allow` header lists.
fn allowed(reply: &crate::common::Reply) -> BTreeSet<String> {
    reply
        .header("allow")
        .expect("A 405 carries an Allow header")
        .split(',')
        .map(|method| method.trim().to_owned())
        .collect()
}
