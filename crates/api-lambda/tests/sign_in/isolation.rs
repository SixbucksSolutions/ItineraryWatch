//! Two users never cross: each sees their own user and gets 404 for the other's id, on `GET` and
//! on `PATCH`, and a `PATCH` of the other's id changes nothing. A response that holds the other's
//! address would fail the check every response goes through.

use account::{AccountStore, UserId};

use crate::common::{ALICE_EMAIL, BOB_EMAIL, Harness, Token};

fn two_users() -> (Harness, UserId, UserId) {
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());
    let bob = harness.login_as(&Token::bob());
    (harness, alice, bob)
}

fn zone_of(harness: &Harness, id: &UserId) -> Option<String> {
    harness
        .store
        .user(id)
        .expect("The store reads")
        .expect("The user is stored")
        .time_zone()
        .map(|zone| zone.as_str().to_owned())
}

#[test]
fn each_user_sees_their_own() {
    let (mut harness, alice, bob) = two_users();

    let alices = harness.get(&format!("/users/{alice}"), Some(&Token::alice()));
    let bobs = harness.get(&format!("/users/{bob}"), Some(&Token::bob()));

    assert_eq!(alices.status(), 200);
    assert_eq!(alices.json()["email"], ALICE_EMAIL);
    assert_eq!(alices.user_id(), alice);
    assert_eq!(bobs.status(), 200);
    assert_eq!(bobs.json()["email"], BOB_EMAIL);
    assert_eq!(bobs.user_id(), bob);
}

#[test]
fn each_user_gets_404_for_the_others_id_on_get() {
    let (mut harness, alice, bob) = two_users();

    let alice_reads_bob = harness.get(&format!("/users/{bob}"), Some(&Token::alice()));
    let bob_reads_alice = harness.get(&format!("/users/{alice}"), Some(&Token::bob()));

    assert_eq!(alice_reads_bob.status(), 404);
    assert_eq!(bob_reads_alice.status(), 404);
}

#[test]
fn each_user_gets_404_for_the_others_id_on_patch() {
    let (mut harness, alice, bob) = two_users();

    let alice_patches_bob = harness.patch(
        &bob.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );
    let bob_patches_alice = harness.patch(
        &alice.to_string(),
        Some(&Token::bob()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    assert_eq!(alice_patches_bob.status(), 404);
    assert_eq!(bob_patches_alice.status(), 404);
}

#[test]
fn a_patch_of_the_others_id_changes_nothing() {
    let (mut harness, alice, bob) = two_users();
    harness.patch(
        &alice.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Pacific/Auckland"}"#,
    );

    harness.patch(
        &alice.to_string(),
        Some(&Token::bob()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );
    harness.patch(
        &bob.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":null}"#,
    );
    harness.patch(
        &bob.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(
        zone_of(&harness, &alice).as_deref(),
        Some("Pacific/Auckland")
    );
    assert_eq!(zone_of(&harness, &bob), None);
}

#[test]
fn each_users_own_patch_changes_only_their_own() {
    let (mut harness, alice, bob) = two_users();

    harness.patch(
        &alice.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );
    harness.patch(
        &bob.to_string(),
        Some(&Token::bob()),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    assert_eq!(zone_of(&harness, &alice).as_deref(), Some("Europe/Paris"));
    assert_eq!(zone_of(&harness, &bob).as_deref(), Some("Asia/Tokyo"));
    let alices = harness.get(&format!("/users/{alice}"), Some(&Token::alice()));
    let bobs = harness.get(&format!("/users/{bob}"), Some(&Token::bob()));
    assert_eq!(alices.time_zone().as_deref(), Some("Europe/Paris"));
    assert_eq!(bobs.time_zone().as_deref(), Some("Asia/Tokyo"));
}

#[test]
fn a_users_login_refresh_does_not_touch_the_other() {
    let (mut harness, alice, bob) = two_users();

    harness.login_as(&Token::for_user(
        "user_test01",
        Some("alice.moved@example.com"),
    ));

    let stored_bob = harness
        .store
        .user(&bob)
        .expect("The store reads")
        .expect("The user is stored");
    assert_eq!(stored_bob.email().expose(), BOB_EMAIL);
    assert_eq!(
        harness
            .store
            .user(&alice)
            .expect("The store reads")
            .expect("The user is stored")
            .email()
            .expose(),
        "alice.moved@example.com"
    );
}

#[test]
fn the_others_404_is_the_same_whether_the_id_is_real_or_not() {
    let (mut harness, _alice, bob) = two_users();

    let real = harness.get(&format!("/users/{bob}"), Some(&Token::alice()));
    let random = harness.get(
        &format!("/users/{}", UserId::random()),
        Some(&Token::alice()),
    );

    assert_eq!(real.body(), random.body());
    assert_eq!(real.status(), random.status());
}
