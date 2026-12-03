//! A store that fails: a store cut off mid-way, an identity pointing at a missing user, and a
//! write that is refused each give 500 with no detail, and nothing a
//! store's error says reaches a response.

use account::MemoryAccountStore;

use crate::common::{
    ALICE_NEW_EMAIL, ALICE_SUBJECT, FaultyStore, Harness, Token, assert_nothing_stored, random_id,
};

#[test]
fn a_store_cut_off_before_the_first_write_is_500_and_stores_nothing() {
    let mut store = MemoryAccountStore::new();
    store.cut_off_after(0);
    let mut harness = Harness::with_store(store);

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 500);
    assert_nothing_stored(&harness.store);
}

#[test]
fn a_store_cut_off_between_the_user_and_its_identity_is_500() {
    let mut store = MemoryAccountStore::new();
    store.cut_off_after(1);
    let mut harness = Harness::with_store(store);

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 500);
    assert_eq!(
        harness.store.user_ids().len(),
        1,
        "The user item was written"
    );
    assert_eq!(
        harness.store.identity_count(),
        0,
        "The identity item was not"
    );
}

#[test]
fn a_500_carries_the_json_error_shape_and_no_detail() {
    let mut store = MemoryAccountStore::new();
    store.cut_off_after(0);
    let mut harness = Harness::with_store(store);

    let reply = harness.login(&Token::alice());

    let json = reply.json();
    assert_eq!(json.as_object().expect("An object").len(), 2);
    assert!(json["error"].is_string());
    assert!(json["message"].is_string());
    let text = reply.body().to_lowercase();
    for detail in ["cut off", "stored nothing", "dynamo", "table"] {
        assert!(!text.contains(detail), "The 500 says {detail}: {text}");
    }
}

#[test]
fn a_refresh_the_store_refuses_is_500() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness.store.cut_off_after(0);

    let reply = harness.login(&Token::for_user(ALICE_SUBJECT, Some(ALICE_NEW_EMAIL)));

    assert_eq!(reply.status(), 500);
}

#[test]
fn a_time_zone_the_store_refuses_is_500() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    harness.store.cut_off_after(0);

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 500);
}

#[test]
fn a_login_after_a_store_comes_back_works() {
    let mut store = MemoryAccountStore::new();
    store.cut_off_after(0);
    let mut harness = Harness::with_store(store);
    assert_eq!(harness.login(&Token::alice()).status(), 500);
    harness.store.reconnect();

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 200);
    assert_eq!(harness.store.identity_count(), 1);
}

#[test]
fn an_identity_pointing_at_a_missing_user_is_500_on_login() {
    let mut harness = Harness::with_store(FaultyStore::new(MemoryAccountStore::new()));

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 500);
}

#[test]
fn an_identity_pointing_at_a_missing_user_is_500_on_patch() {
    let mut harness = Harness::with_store(FaultyStore::new(MemoryAccountStore::new()));

    let reply = harness.patch(
        &random_id(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 500);
}

#[test]
fn a_store_error_text_never_reaches_a_response() {
    let mut harness = Harness::with_store(FaultyStore::new(MemoryAccountStore::new()));
    let replies = [
        harness.login(&Token::alice()),
        harness.get(&format!("/users/{}", random_id()), Some(&Token::alice())),
        harness.patch(&random_id(), Some(&Token::alice()), r#"{"timeZone":null}"#),
    ];
    for reply in &replies {
        assert_eq!(reply.status(), 500);
        assert!(!reply.body().contains("marker-7f3a"));
    }
}
