//! The checks every response goes through, shown to find what they look for: each test hands
//! `check_every_response` a response with one fault, and expects it to refuse. A check that never
//! fires reads the same as a clean run.

use api_lambda::{ApiRequest, ApiResponse};

use crate::common::{ALICE_EMAIL, BOB_EMAIL, Token, check_every_response, request};

/// A response of `status` with the given headers and body.
fn response(
    status: u16,
    cache_control: Option<&str>,
    content_type: &str,
    body: &str,
) -> ApiResponse {
    let mut headers = vec![("Content-Type".to_owned(), content_type.to_owned())];
    if let Some(value) = cache_control {
        headers.push(("Cache-Control".to_owned(), value.to_owned()));
    }
    ApiResponse {
        status,
        headers,
        body: body.to_owned(),
    }
}

fn json_response(status: u16, body: &str) -> ApiResponse {
    response(status, Some("private, no-store"), "application/json", body)
}

fn user_body(email: &str) -> String {
    format!(
        r#"{{"id":"3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13","email":"{email}","timeZone":null,"admin":false}}"#
    )
}

#[test]
fn a_clean_error_and_the_callers_own_user_pass() {
    let token = Token::alice();
    let asked = request("GET", "/users/x", Some(&token), None);
    check_every_response(
        &asked,
        &json_response(
            404,
            r#"{"error":"not_found","message":"There is no such thing."}"#,
        ),
    );
    check_every_response(&asked, &json_response(200, &user_body(ALICE_EMAIL)));
}

#[test]
#[should_panic(expected = "Cache-Control")]
fn a_missing_cache_control_is_found() {
    let asked = request("GET", "/", None, None);
    check_every_response(&asked, &response(200, None, "application/json", "{}"));
}

#[test]
#[should_panic(expected = "Cache-Control")]
fn a_cache_control_that_is_not_private_no_store_is_found() {
    let asked = request("GET", "/", None, None);
    check_every_response(
        &asked,
        &response(200, Some("max-age=60"), "application/json", "{}"),
    );
}

#[test]
#[should_panic(expected = "The body is JSON")]
fn a_json_body_that_does_not_parse_is_found() {
    let asked = request("GET", "/", None, None);
    check_every_response(&asked, &json_response(200, "not json"));
}

#[test]
#[should_panic(expected = "`message`")]
fn an_error_with_no_message_is_found() {
    let asked = request("GET", "/", None, None);
    check_every_response(&asked, &json_response(404, r#"{"error":"not_found"}"#));
}

#[test]
#[should_panic(expected = "snake_case")]
fn an_error_code_that_is_not_snake_case_is_found() {
    let asked = request("GET", "/", None, None);
    check_every_response(
        &asked,
        &json_response(404, r#"{"error":"Not Found","message":"No."}"#),
    );
}

#[test]
#[should_panic(expected = "holds an address")]
fn an_address_in_an_error_body_is_found() {
    let asked = request("GET", "/", Some(&Token::alice()), None);
    let body = format!(r#"{{"error":"not_found","message":"No {BOB_EMAIL}."}}"#);
    check_every_response(&asked, &json_response(404, &body));
}

#[test]
#[should_panic(expected = "holds an address")]
fn the_callers_own_address_in_an_error_body_is_found() {
    let asked = request("GET", "/", Some(&Token::alice()), None);
    let body = format!(r#"{{"error":"not_found","message":"No {ALICE_EMAIL}."}}"#);
    check_every_response(&asked, &json_response(404, &body));
}

#[test]
#[should_panic(expected = "the caller's own address and no other")]
fn another_users_address_in_a_user_body_is_found() {
    let asked = request("GET", "/users/x", Some(&Token::alice()), None);
    check_every_response(&asked, &json_response(200, &user_body(BOB_EMAIL)));
}

#[test]
#[should_panic(expected = "keys")]
fn a_user_body_with_another_field_is_found() {
    let asked = request("GET", "/users/x", Some(&Token::alice()), None);
    let body = format!(
        r#"{{"id":"3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13","email":"{ALICE_EMAIL}","timeZone":null,"admin":false,"sub":"x"}}"#
    );
    check_every_response(&asked, &json_response(200, &body));
}

/// A user body with `admin` set to the JSON text `admin`, or without it.
fn user_body_with_admin(admin: Option<&str>) -> String {
    let admin = admin.map_or_else(String::new, |value| format!(r#","admin":{value}"#));
    format!(
        r#"{{"id":"3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13","email":"{ALICE_EMAIL}","timeZone":null{admin}}}"#
    )
}

#[test]
fn a_user_body_with_a_boolean_admin_passes() {
    let login = request("POST", "/login", Some(&Token::alice()), None);
    let get = request("GET", "/users/x", Some(&Token::alice()), None);
    for admin in ["true", "false"] {
        let body = user_body_with_admin(Some(admin));
        check_every_response(&login, &json_response(200, &body));
        check_every_response(&get, &json_response(200, &body));
    }
}

#[test]
#[should_panic(expected = "The admin flag is a boolean")]
fn a_user_body_with_an_admin_that_is_not_a_boolean_is_found() {
    let asked = request("POST", "/login", Some(&Token::alice()), None);
    check_every_response(
        &asked,
        &json_response(200, &user_body_with_admin(Some(r#""true""#))),
    );
}

#[test]
#[should_panic(expected = "A user body's keys")]
fn a_login_answer_with_no_admin_is_found() {
    let asked = request("POST", "/login", Some(&Token::alice()), None);
    check_every_response(&asked, &json_response(200, &user_body_with_admin(None)));
}

#[test]
#[should_panic(expected = "A user body's keys")]
fn a_user_read_with_no_admin_is_found() {
    let asked = request("GET", "/users/x", Some(&Token::alice()), None);
    check_every_response(&asked, &json_response(200, &user_body_with_admin(None)));
}

#[test]
#[should_panic(expected = "echoes the token")]
fn the_token_in_a_body_is_found() {
    let token = Token::alice();
    let asked = request("GET", "/", Some(&token), None);
    let body = format!(
        r#"{{"error":"unauthorized","message":"{}"}}"#,
        token.encode()
    );
    check_every_response(&asked, &json_response(401, &body));
}

#[test]
#[should_panic(expected = "echoes the token")]
fn a_part_of_the_token_in_a_body_is_found() {
    let token = Token::alice().encode();
    let payload = token.split('.').nth(1).expect("A payload part").to_owned();
    let asked = request("GET", "/", Some(&Token::alice()), None);
    let body = format!(r#"{{"error":"unauthorized","message":"{payload}"}}"#);
    check_every_response(&asked, &json_response(401, &body));
}

#[test]
#[should_panic(expected = "echoes the token or the subject")]
fn the_callers_subject_in_a_body_is_found() {
    let asked = request("GET", "/", Some(&Token::alice()), None);
    check_every_response(
        &asked,
        &json_response(
            404,
            r#"{"error":"not_found","message":"No user_test01 here."}"#,
        ),
    );
}

#[test]
#[should_panic(expected = "holds a subject")]
fn another_subject_in_a_body_is_found() {
    let asked = request("GET", "/", Some(&Token::alice()), None);
    check_every_response(
        &asked,
        &json_response(
            404,
            r#"{"error":"not_found","message":"No user_test02 here."}"#,
        ),
    );
}

#[test]
#[should_panic(expected = "store's error text")]
fn a_stores_error_text_in_a_body_is_found() {
    let asked = request("GET", "/", Some(&Token::alice()), None);
    check_every_response(
        &asked,
        &json_response(
            500,
            r#"{"error":"internal","message":"The store is cut off."}"#,
        ),
    );
}

/// A request for `/users/x` as Alice, with `X-Act-As` (E0.12-T02-S05, D252).
fn acting_as_someone() -> ApiRequest {
    let mut asked = request("GET", "/users/x", Some(&Token::alice()), None);
    asked.act_as = Some("3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13".to_owned());
    asked
}

#[test]
fn while_acting_the_acted_users_address_in_a_user_body_passes() {
    check_every_response(
        &acting_as_someone(),
        &json_response(200, &user_body(BOB_EMAIL)),
    );
}

#[test]
#[should_panic(expected = "not the caller's")]
fn while_acting_the_callers_own_address_in_a_user_body_is_found() {
    check_every_response(
        &acting_as_someone(),
        &json_response(200, &user_body(ALICE_EMAIL)),
    );
}

#[test]
#[should_panic(expected = "the acted user's address")]
fn while_acting_an_unknown_address_in_a_user_body_is_found() {
    check_every_response(
        &acting_as_someone(),
        &json_response(200, &user_body("carol@example.com")),
    );
}
