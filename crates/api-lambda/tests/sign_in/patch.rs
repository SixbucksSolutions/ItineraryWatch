//! `PATCH /users/{id}` (D104): the body is exactly `{"timeZone": "<IANA name>"}` or
//! `{"timeZone": null}`; a name the IANA database lacks is `invalid_time_zone`, any other shape is
//! `invalid_body`, and an id that is not the caller's is 404 and changes nothing.

use account::{AccountStore, UserId};

use crate::common::{ALICE_EMAIL, Harness, Token, random_id};

/// A harness with Alice logged in, and her id.
fn with_alice() -> (Harness, UserId) {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    (harness, id)
}

fn stored_zone(harness: &Harness, id: &UserId) -> Option<String> {
    harness
        .store
        .user(id)
        .expect("The store reads")
        .expect("The user is stored")
        .time_zone()
        .map(|zone| zone.as_str().to_owned())
}

#[test]
fn a_time_zone_is_set() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.time_zone().as_deref(), Some("Europe/Paris"));
    assert_eq!(stored_zone(&harness, &id).as_deref(), Some("Europe/Paris"));
}

#[test]
fn a_patch_answers_with_the_whole_user() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    let json = reply.json();
    assert_eq!(json["id"], id.to_string());
    assert_eq!(json["email"], ALICE_EMAIL);
    assert_eq!(json["timeZone"], "Asia/Tokyo");
}

#[test]
fn a_time_zone_is_changed_to_another() {
    let (mut harness, id) = with_alice();
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Pacific/Auckland"}"#,
    );

    assert_eq!(reply.time_zone().as_deref(), Some("Pacific/Auckland"));
    assert_eq!(
        stored_zone(&harness, &id).as_deref(),
        Some("Pacific/Auckland")
    );
}

#[test]
fn a_time_zone_is_cleared_with_null() {
    let (mut harness, id) = with_alice();
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":null}"#,
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.time_zone(), None);
    assert_eq!(stored_zone(&harness, &id), None);
}

#[test]
fn clearing_a_time_zone_that_is_not_set_is_fine() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":null}"#,
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.time_zone(), None);
}

#[test]
fn a_name_the_database_lacks_is_invalid_time_zone() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Mars/Olympus"}"#,
    );

    reply.assert_error(400, "invalid_time_zone");
}

#[test]
fn an_invalid_time_zone_changes_nothing() {
    let (mut harness, id) = with_alice();
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Pacific/Auckland"}"#,
    );

    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Mars/Olympus"}"#,
    );

    assert_eq!(
        stored_zone(&harness, &id).as_deref(),
        Some("Pacific/Auckland")
    );
}

#[test]
fn a_body_of_another_shape_is_invalid_body() {
    let bodies = [
        "{}",
        r#"{"timeZone": 5}"#,
        r#"{"timeZone": true}"#,
        r#"{"timeZone": ["Europe/Paris"]}"#,
        r#"{"timeZone": "Europe/Paris", "email": "other@example.com"}"#,
        r#"{"timeZone": null, "extra": 1}"#,
        r#"{"time_zone": "Europe/Paris"}"#,
        r#"["Europe/Paris"]"#,
        r#""Europe/Paris""#,
        "null",
        "not json",
        "",
    ];
    for body in bodies {
        let (mut harness, id) = with_alice();

        let reply = harness.patch(&id.to_string(), Some(&Token::alice()), body);

        reply.assert_error(400, "invalid_body");
        assert_eq!(
            stored_zone(&harness, &id),
            None,
            "The body {body} changed it"
        );
    }
}

#[test]
fn a_patch_with_no_body_is_invalid_body() {
    let (mut harness, id) = with_alice();

    let reply = harness.call(
        "PATCH",
        &format!("/users/{id}"),
        Some(&Token::alice()),
        None,
    );

    reply.assert_error(400, "invalid_body");
}

#[test]
fn a_patch_for_a_random_id_is_404() {
    let (mut harness, _) = with_alice();

    let reply = harness.patch(
        &random_id(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 404);
}

#[test]
fn a_patch_for_a_malformed_id_is_404() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string().to_uppercase(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 404);
    assert_eq!(stored_zone(&harness, &id), None);
}

#[test]
fn a_patch_by_a_caller_who_never_logged_in_is_404_and_changes_nothing() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::bob()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 404);
    assert_eq!(stored_zone(&harness, &id), None);
    assert_eq!(harness.store.identity_count(), 1);
}

#[test]
fn a_patch_with_no_token_is_401_and_changes_nothing() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(&id.to_string(), None, r#"{"timeZone":"Europe/Paris"}"#);

    reply.assert_error(401, "unauthorized");
    assert_eq!(stored_zone(&harness, &id), None);
}

#[test]
fn a_patch_with_a_refused_token_changes_nothing() {
    let (mut harness, id) = with_alice();

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice().without("sts")),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    reply.assert_error(401, "unauthorized");
    assert_eq!(stored_zone(&harness, &id), None);
}

#[test]
fn a_patch_does_not_change_the_address() {
    let (mut harness, id) = with_alice();
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    let stored = harness
        .store
        .user(&id)
        .expect("The store reads")
        .expect("The user is stored");

    assert_eq!(stored.email().expose(), ALICE_EMAIL);
}
