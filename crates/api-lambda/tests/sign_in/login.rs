//! `POST /login` (D104): a first sign-in makes one user and one identity, a second finds the same
//! user, a changed address is refreshed, and a token with no usable `email` claim is refused with
//! 401 and makes nothing.

use account::{AccountStore, Identity};
use serde_json::json;

use crate::common::{
    ALICE_EMAIL, ALICE_NEW_EMAIL, ALICE_SUBJECT, BOB_EMAIL, Harness, Token, assert_nothing_stored,
};

fn alice_identity() -> Identity {
    Identity::clerk(ALICE_SUBJECT).expect("A subject")
}

#[test]
fn a_first_login_makes_one_user_and_one_identity() {
    let mut harness = Harness::new();

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 200);
    assert_eq!(harness.store.user_ids().len(), 1);
    assert_eq!(harness.store.identity_count(), 1);
    let user = harness
        .store
        .user_for_identity(&alice_identity())
        .expect("The store reads")
        .expect("The identity has a user");
    assert_eq!(user.id(), &reply.user_id());
    assert_eq!(user.email().expose(), ALICE_EMAIL);
}

#[test]
fn a_first_login_answers_with_the_users_json_and_no_time_zone() {
    let reply = Harness::new().login(&Token::alice());

    let json = reply.json();
    assert_eq!(json["email"], ALICE_EMAIL);
    assert!(json["timeZone"].is_null());
    assert_eq!(reply.header("content-type"), Some("application/json"));
}

#[test]
fn a_second_login_finds_the_same_user_and_makes_no_other() {
    let mut harness = Harness::new();
    let first = harness.login_as(&Token::alice());

    let second = harness.login_as(&Token::alice());

    assert_eq!(first, second);
    assert_eq!(harness.store.user_ids().len(), 1);
    assert_eq!(harness.store.identity_count(), 1);
}

#[test]
fn a_login_with_a_changed_address_refreshes_it() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    let moved = Token::for_user(ALICE_SUBJECT, Some(ALICE_NEW_EMAIL));

    let reply = harness.login(&moved);

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.user_id(), id);
    assert_eq!(reply.json()["email"], ALICE_NEW_EMAIL);
    let stored = harness
        .store
        .user(&id)
        .expect("The store reads")
        .expect("The user is stored");
    assert_eq!(stored.email().expose(), ALICE_NEW_EMAIL);
    assert_eq!(harness.store.user_ids().len(), 1);
}

#[test]
fn a_login_keeps_the_time_zone_the_user_set() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.time_zone().as_deref(), Some("Asia/Tokyo"));
}

#[test]
fn a_login_with_a_changed_address_keeps_the_time_zone_too() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    let reply = harness.login(&Token::for_user(ALICE_SUBJECT, Some(ALICE_NEW_EMAIL)));

    assert_eq!(reply.time_zone().as_deref(), Some("Asia/Tokyo"));
}

#[test]
fn two_callers_logging_in_make_two_users() {
    let mut harness = Harness::new();

    let alice = harness.login_as(&Token::alice());
    let bob = harness.login_as(&Token::bob());

    assert_ne!(alice, bob);
    assert_eq!(harness.store.user_ids().len(), 2);
    assert_eq!(harness.store.identity_count(), 2);
}

#[test]
fn a_user_id_is_a_lowercase_uuid_with_hyphens() {
    let reply = Harness::new().login(&Token::alice());
    let id = reply.json()["id"].as_str().expect("An id").to_owned();
    assert_eq!(id.len(), 36);
    assert_eq!(id, id.to_lowercase());
    assert_eq!(id.matches('-').count(), 4);
}

/// Tokens that are good in every way but their `email` claim.
fn tokens_without_a_usable_address() -> Vec<(&'static str, Token)> {
    vec![
        ("missing", Token::for_user(ALICE_SUBJECT, None)),
        (
            "null",
            Token::for_user(ALICE_SUBJECT, None).with("email", json!(null)),
        ),
        (
            "not an address",
            Token::for_user(ALICE_SUBJECT, None).with("email", json!("not an address")),
        ),
        (
            "empty",
            Token::for_user(ALICE_SUBJECT, None).with("email", json!("")),
        ),
    ]
}

#[test]
fn a_token_with_no_usable_email_claim_is_401_and_makes_nothing() {
    for (what, token) in tokens_without_a_usable_address() {
        let mut harness = Harness::new();

        let reply = harness.login(&token);

        reply.assert_error(401, "unauthorized");
        assert_eq!(
            harness.store.user_ids().len(),
            0,
            "A {what} email made a user"
        );
        assert_eq!(
            harness.store.identity_count(),
            0,
            "A {what} email made an identity"
        );
    }
}

#[test]
fn a_token_with_no_usable_email_claim_changes_no_existing_user() {
    for (what, token) in tokens_without_a_usable_address() {
        let mut harness = Harness::new();
        let id = harness.login_as(&Token::alice());

        let reply = harness.login(&token);

        reply.assert_error(401, "unauthorized");
        let stored = harness
            .store
            .user(&id)
            .expect("The store reads")
            .expect("The user is stored");
        assert_eq!(
            stored.email().expose(),
            ALICE_EMAIL,
            "A {what} email changed it"
        );
    }
}

#[test]
fn the_401_for_no_usable_email_is_the_401_for_a_refused_token() {
    let mut harness = Harness::new();
    let no_address = harness.login(&Token::for_user(ALICE_SUBJECT, None));
    let no_token = harness.call("POST", "/login", None, None);

    assert_eq!(no_address.body(), no_token.body());
}

#[test]
fn a_refused_token_logs_nobody_in() {
    let mut harness = Harness::new();
    let refused = [
        Token::alice().without("sts"),
        Token::alice().with("sts", json!("pending")),
        Token::alice().with("azp", json!("https://evil.example.com")),
        Token::alice().with("exp", json!(1)),
    ];
    for token in &refused {
        harness.login(token).assert_error(401, "unauthorized");
    }
    assert_nothing_stored(&harness.store);
}

#[test]
fn the_address_in_the_token_is_stored_for_its_own_caller_only() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());

    let bob = harness.login(&Token::bob());

    assert_eq!(bob.json()["email"], BOB_EMAIL);
}
