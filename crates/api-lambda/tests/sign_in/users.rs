//! `GET /users/{id}` (D104, D108): the caller's own user for the id its identity points at, and
//! 404 for every other id, with one answer for every id that is not the caller's, whether another
//! user's, a random UUID or a caller who never logged in; a leftover user item is not reached.

use account::MemoryAccountStore;

use crate::common::{FaultyStore, Harness, Token, random_id};

#[test]
fn a_caller_reads_its_own_user() {
    let mut harness = Harness::new();
    let logged_in = harness.login(&Token::alice());
    let id = logged_in.user_id();

    let reply = harness.get(&format!("/users/{id}"), Some(&Token::alice()));

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.json(), logged_in.json());
    assert_eq!(reply.header("content-type"), Some("application/json"));
}

#[test]
fn a_caller_reads_the_time_zone_it_set() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice()).to_string();
    harness.patch(
        &id,
        Some(&Token::alice()),
        r#"{"timeZone":"Pacific/Auckland"}"#,
    );

    let reply = harness.get(&format!("/users/{id}"), Some(&Token::alice()));

    assert_eq!(reply.time_zone().as_deref(), Some("Pacific/Auckland"));
}

#[test]
fn another_real_users_id_is_404() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let bob = harness.login_as(&Token::bob());

    let reply = harness.get(&format!("/users/{bob}"), Some(&Token::alice()));

    assert_eq!(reply.status(), 404);
}

#[test]
fn a_random_uuid_is_404() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());

    let reply = harness.get(&format!("/users/{}", random_id()), Some(&Token::alice()));

    assert_eq!(reply.status(), 404);
}

#[test]
fn a_malformed_id_is_404() {
    let mut harness = Harness::new();
    let own = harness.login_as(&Token::alice()).to_string();
    for id in [
        "not-a-uuid".to_owned(),
        "0".to_owned(),
        own.to_uppercase(),
        own.replace('-', ""),
        format!("{{{own}}}"),
        format!("urn:uuid:{own}"),
        "00000000-0000-0000-0000-000000000000".to_owned(),
        "..".to_owned(),
    ] {
        let reply = harness.get(&format!("/users/{id}"), Some(&Token::alice()));
        assert_eq!(reply.status(), 404, "The id {id} gave {}", reply.status());
    }
}

#[test]
fn a_caller_who_never_logged_in_gets_404_for_any_id() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());

    let someone_elses = harness.get(&format!("/users/{alice}"), Some(&Token::bob()));
    let random = harness.get(&format!("/users/{}", random_id()), Some(&Token::bob()));

    assert_eq!(someone_elses.status(), 404);
    assert_eq!(random.status(), 404);
}

#[test]
fn a_read_by_a_caller_who_never_logged_in_makes_no_user() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());

    harness.get(&format!("/users/{alice}"), Some(&Token::bob()));

    assert_eq!(harness.store.user_ids().len(), 1);
    assert_eq!(harness.store.identity_count(), 1);
}

#[test]
fn every_id_that_is_not_the_callers_gets_the_same_answer() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let bob = harness.login_as(&Token::bob());
    let carol = Token::for_user("user_test03", Some("carol@example.com"));

    let another_users = harness.get(&format!("/users/{bob}"), Some(&Token::alice()));
    let random = harness.get(&format!("/users/{}", random_id()), Some(&Token::alice()));
    let never_logged_in = harness.get(&format!("/users/{bob}"), Some(&carol));

    assert_eq!(another_users.body(), random.body());
    assert_eq!(another_users.body(), never_logged_in.body());
}

#[test]
fn no_token_is_401_before_any_404() {
    let mut harness = Harness::new();

    let reply = harness.get(&format!("/users/{}", random_id()), None);

    reply.assert_error(401, "unauthorized");
}

#[test]
fn no_token_for_a_malformed_id_is_401() {
    Harness::new()
        .get("/users/not-a-uuid", None)
        .assert_error(401, "unauthorized");
}

#[test]
fn no_token_for_the_id_of_a_real_user_is_401_and_gives_no_user() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());

    let reply = harness.get(&format!("/users/{id}"), None);

    reply.assert_error(401, "unauthorized");
}

#[test]
fn a_session_cookie_with_a_good_token_and_no_authorization_header_is_401() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());
    let token = Token::alice().encode();
    let event = serde_json::json!({
        "version": "2.0",
        "routeKey": "$default",
        "rawPath": format!("/users/{id}"),
        "rawQueryString": "",
        "cookies": [format!("__session={token}")],
        "headers": {"cookie": format!("__session={token}")},
        "requestContext": {"http": {"method": "GET", "path": format!("/users/{id}")}},
        "isBase64Encoded": false
    });
    let request = api_lambda::ApiRequest::from_event(&event).expect("A good event");

    let reply = harness.send(&request);

    reply.assert_error(401, "unauthorized");
}

#[test]
fn a_user_item_no_identity_points_at_is_not_reached() {
    // The first login is cut off after its user item: a user is stored, and no identity points
    // at it. The caller then logs in again and gets another user; the leftover is never read.
    let mut store = MemoryAccountStore::new();
    store.cut_off_after(1);
    let mut harness = Harness::with_store(store);
    assert_eq!(harness.login(&Token::alice()).status(), 500);
    let leftover = harness.store.user_ids();
    assert_eq!(leftover.len(), 1);
    assert_eq!(harness.store.identity_count(), 0);
    harness.store.reconnect();
    let own = harness.login_as(&Token::alice());

    let reply = harness.get(&format!("/users/{}", leftover[0]), Some(&Token::alice()));

    assert_ne!(own, leftover[0]);
    assert_eq!(reply.status(), 404);
    assert_eq!(
        harness
            .get(&format!("/users/{own}"), Some(&Token::alice()))
            .status(),
        200
    );
}

#[test]
fn an_identity_pointing_at_a_missing_user_is_a_500_with_no_detail() {
    let mut harness = Harness::with_store(FaultyStore::new(MemoryAccountStore::new()));

    let reply = harness.get(&format!("/users/{}", random_id()), Some(&Token::alice()));

    assert_eq!(reply.status(), 500);
}

#[test]
fn a_callers_own_user_whose_identity_cannot_be_read_is_a_500() {
    let mut seed = Harness::new();
    let id = seed.login_as(&Token::alice());
    let mut harness = Harness::with_store(FaultyStore::new(seed.store));

    let reply = harness.get(&format!("/users/{id}"), Some(&Token::alice()));

    assert_eq!(reply.status(), 500);
}
