//! The admin claim (E0.9-T01-S03; D104, D113, epic v0.9): `POST /login` reads the token's `admin`
//! claim, **only the JSON value `true` makes an admin**, answers `admin` as a boolean, writes it
//! on the user item and puts or deletes the user's `ADMINS` item, so that `admins()` names every
//! admin. Any other value, and a claim that is missing, makes no admin and never refuses the token.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Each test reads the flag off the user item, and the admins off `AccountStore::admins`, as the
//! notifier will: the order of `admins()` is not promised, so each test sorts it.

use account::{AccountStore, UserId};
use serde_json::{Value, json};

use crate::common::{ALICE_EMAIL, ALICE_NEW_EMAIL, ALICE_SUBJECT, Harness, Token, other_key};

/// Alice's token with the claim `admin` set to `value`.
fn alice_with(value: Value) -> Token {
    Token::alice().with("admin", value)
}

/// Bob's token with the claim `admin` set to `value`.
fn bob_with(value: Value) -> Token {
    Token::bob().with("admin", value)
}

/// Tokens of Alice that are good in every way, and whose `admin` claim is not JSON `true`, each
/// with what it is.
fn alice_with_no_admin_claim_that_counts() -> Vec<(&'static str, Token)> {
    vec![
        ("missing", Token::alice()),
        ("null", alice_with(json!(null))),
        ("false", alice_with(json!(false))),
        ("the string \"true\"", alice_with(json!("true"))),
        ("the number 1", alice_with(json!(1))),
    ]
}

/// Every other value that is not JSON `true`.
fn other_values_that_are_not_true() -> Vec<(&'static str, Value)> {
    vec![
        ("the string \"True\"", json!("True")),
        ("the string \"TRUE\"", json!("TRUE")),
        ("the string \"false\"", json!("false")),
        ("the string \"yes\"", json!("yes")),
        ("an empty string", json!("")),
        ("the number 0", json!(0)),
        ("the number 1.0", json!(1.0)),
        ("the number 2", json!(2)),
        ("the number -1", json!(-1)),
        ("an array holding true", json!([true])),
        ("an empty array", json!([])),
        ("an object holding true", json!({"admin": true})),
        ("an empty object", json!({})),
    ]
}

/// The user item `id`, as the store holds it.
fn stored(harness: &Harness, id: &UserId) -> account::User {
    harness
        .store
        .user(id)
        .expect("The store reads")
        .expect("The user is stored")
}

/// Whether the user item `id` is an admin's.
fn is_admin(harness: &Harness, id: &UserId) -> bool {
    stored(harness, id).is_admin()
}

/// The ids `AccountStore::admins` gives, sorted, as its order is not promised.
fn admins(harness: &Harness) -> Vec<UserId> {
    let mut admins = harness.store.admins().expect("The store reads");
    admins.sort_unstable();
    admins
}

/// Asserts that `AccountStore::admins` names no one, with `context` in the message when it does.
fn assert_no_admins(harness: &Harness, context: &str) {
    assert_eq!(
        admins(harness),
        Vec::<UserId>::new(),
        "The admins are not empty {context}"
    );
}

/// `ids` sorted, for comparing with [`admins`].
fn sorted<const N: usize>(mut ids: [UserId; N]) -> [UserId; N] {
    ids.sort_unstable();
    ids
}

#[test]
fn a_claim_of_true_answers_admin_true() {
    let mut harness = Harness::new();

    let reply = harness.login(&alice_with(json!(true)));

    assert_eq!(reply.status(), 200, "Login gave {}", reply.body());
    assert_eq!(reply.json()["admin"], json!(true));
}

#[test]
fn a_claim_of_true_sets_the_flag_on_the_user_item() {
    let mut harness = Harness::new();

    let id = harness.login_as(&alice_with(json!(true)));

    assert!(is_admin(&harness, &id));
}

#[test]
fn a_claim_of_true_puts_the_user_in_the_admins() {
    let mut harness = Harness::new();

    let id = harness.login_as(&alice_with(json!(true)));

    assert_eq!(harness.store.admins().expect("The store reads"), [id]);
}

#[test]
fn the_first_login_that_makes_the_user_sets_the_admin() {
    let mut harness = Harness::new();

    let reply = harness.login(&alice_with(json!(true)));

    assert_eq!(reply.status(), 200);
    assert_eq!(harness.store.user_ids().len(), 1, "The login made the user");
    assert_eq!(harness.store.identity_count(), 1);
    let id = reply.user_id();
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_repeat_login_with_true_keeps_exactly_one_admins_entry() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    for _ in 0..3 {
        let reply = harness.login(&alice_with(json!(true)));
        assert_eq!(reply.status(), 200);
        assert_eq!(reply.user_id(), id);
        assert_eq!(reply.json()["admin"], json!(true));
    }

    assert_eq!(harness.store.user_ids().len(), 1);
    assert_eq!(harness.store.admins().expect("The store reads"), [id]);
    assert!(is_admin(&harness, &id));
}

#[test]
fn a_claim_that_is_missing_null_false_a_string_or_a_number_answers_admin_false() {
    for (what, token) in alice_with_no_admin_claim_that_counts() {
        let mut harness = Harness::new();

        let reply = harness.login(&token);

        assert_eq!(reply.status(), 200, "A claim that is {what} gave a refusal");
        assert_eq!(
            reply.json()["admin"],
            json!(false),
            "A claim that is {what} answered another `admin`"
        );
    }
}

#[test]
fn a_claim_that_is_missing_null_false_a_string_or_a_number_still_accepts_the_token() {
    for (what, token) in alice_with_no_admin_claim_that_counts() {
        let mut harness = Harness::new();

        let reply = harness.login(&token);

        assert_ne!(
            reply.status(),
            401,
            "A claim that is {what} refused the token"
        );
        assert_eq!(
            reply.status(),
            200,
            "A claim that is {what} gave {}",
            reply.body()
        );
        assert_eq!(
            harness.store.user_ids().len(),
            1,
            "A claim that is {what} made no user"
        );
        assert_eq!(harness.store.identity_count(), 1);
    }
}

#[test]
fn a_claim_that_is_missing_null_false_a_string_or_a_number_makes_no_admin() {
    for (what, token) in alice_with_no_admin_claim_that_counts() {
        let mut harness = Harness::new();

        let id = harness.login_as(&token);

        assert!(
            !is_admin(&harness, &id),
            "A claim that is {what} set the flag"
        );
        assert_eq!(
            harness.store.admins().expect("The store reads"),
            Vec::<UserId>::new(),
            "A claim that is {what} put the user in the admins"
        );
    }
}

#[test]
fn any_other_value_than_true_makes_no_admin_and_still_accepts_the_token() {
    for (what, value) in other_values_that_are_not_true() {
        let mut harness = Harness::new();

        let reply = harness.login(&alice_with(value));

        assert_eq!(
            reply.status(),
            200,
            "A claim that is {what} gave {}",
            reply.body()
        );
        assert_eq!(
            reply.json()["admin"],
            json!(false),
            "A claim that is {what} answered another `admin`"
        );
        let id = reply.user_id();
        assert!(
            !is_admin(&harness, &id),
            "A claim that is {what} set the flag"
        );
        assert_no_admins(&harness, &format!("after a claim that is {what}"));
    }
}

#[test]
fn a_user_with_no_admin_claim_on_an_existing_login_stays_not_an_admin() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());

    for (what, token) in alice_with_no_admin_claim_that_counts() {
        let reply = harness.login(&token);

        assert_eq!(
            reply.status(),
            200,
            "A claim that is {what} gave {}",
            reply.body()
        );
        assert_eq!(reply.json()["admin"], json!(false));
        assert!(
            !is_admin(&harness, &id),
            "A claim that is {what} set the flag"
        );
        assert_no_admins(&harness, "");
    }
}

#[test]
fn admin_is_always_in_the_answer_and_is_a_json_boolean() {
    let mut tokens: Vec<(String, Token)> = alice_with_no_admin_claim_that_counts()
        .into_iter()
        .map(|(what, token)| (format!("a claim that is {what}"), token))
        .collect();
    tokens.push(("a claim of true".to_owned(), alice_with(json!(true))));
    for (what, value) in other_values_that_are_not_true() {
        tokens.push((format!("a claim that is {what}"), alice_with(value)));
    }

    for (what, token) in &tokens {
        let mut harness = Harness::new();
        let first = harness.login(token);
        let second = harness.login(token);

        for (which, reply) in [("first", first), ("second", second)] {
            let json = reply.json();
            let admin = json
                .get("admin")
                .unwrap_or_else(|| panic!("The {which} login with {what} answered no `admin`"));
            assert!(
                admin.is_boolean(),
                "The {which} login with {what} answered `admin` {admin}, not a boolean"
            );
        }
    }
}

#[test]
fn the_answer_still_holds_the_users_other_fields() {
    let mut harness = Harness::new();

    let reply = harness.login(&alice_with(json!(true)));

    let json = reply.json();
    assert_eq!(json["email"], ALICE_EMAIL);
    assert!(json["timeZone"].is_null());
    assert_eq!(json["id"], reply.user_id().to_string());
}

#[test]
fn a_user_made_admin_and_then_not_by_a_claim_of_false_loses_the_flag_and_leaves_the_admins() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);

    let reply = harness.login(&alice_with(json!(false)));

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.user_id(), id);
    assert_eq!(reply.json()["admin"], json!(false));
    assert!(!is_admin(&harness, &id));
    assert_no_admins(&harness, "");
}

#[test]
fn a_user_made_admin_and_then_with_no_claim_loses_the_flag_and_leaves_the_admins() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    let reply = harness.login(&Token::alice());

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.json()["admin"], json!(false));
    assert!(!is_admin(&harness, &id));
    assert_no_admins(&harness, "");
}

#[test]
fn every_claim_that_is_not_true_takes_the_admin_back() {
    for (what, token) in alice_with_no_admin_claim_that_counts() {
        let mut harness = Harness::new();
        let id = harness.login_as(&alice_with(json!(true)));

        let reply = harness.login(&token);

        assert_eq!(
            reply.status(),
            200,
            "A claim that is {what} gave {}",
            reply.body()
        );
        assert_eq!(
            reply.json()["admin"],
            json!(false),
            "A claim that is {what}"
        );
        assert!(
            !is_admin(&harness, &id),
            "A claim that is {what} kept the flag"
        );
        assert_no_admins(&harness, &format!("after a claim that is {what}"));
    }
}

#[test]
fn any_other_value_than_true_takes_the_admin_back() {
    for (what, value) in other_values_that_are_not_true() {
        let mut harness = Harness::new();
        let id = harness.login_as(&alice_with(json!(true)));

        let reply = harness.login(&alice_with(value));

        assert_eq!(
            reply.status(),
            200,
            "A claim that is {what} gave {}",
            reply.body()
        );
        assert_eq!(
            reply.json()["admin"],
            json!(false),
            "A claim that is {what}"
        );
        assert!(
            !is_admin(&harness, &id),
            "A claim that is {what} kept the flag"
        );
        assert_no_admins(&harness, &format!("after a claim that is {what}"));
    }
}

#[test]
fn a_user_made_not_admin_and_then_admin_by_a_claim_of_true_gains_the_flag_and_joins_the_admins() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(false)));
    assert!(!is_admin(&harness, &id));
    assert_no_admins(&harness, "");

    let reply = harness.login(&alice_with(json!(true)));

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.user_id(), id);
    assert_eq!(reply.json()["admin"], json!(true));
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_user_with_no_claim_and_then_a_claim_of_true_joins_the_admins() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());

    harness.login_as(&alice_with(json!(true)));

    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_user_made_admin_then_not_then_admin_again_is_listed_once() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    harness.login_as(&alice_with(json!(false)));
    assert_no_admins(&harness, "");
    let reply = harness.login(&alice_with(json!(true)));

    assert_eq!(reply.json()["admin"], json!(true));
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
    assert_eq!(harness.store.user_ids().len(), 1);
}

#[test]
fn two_users_with_one_admin_list_exactly_the_admin() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&alice_with(json!(true)));
    let bob = harness.login_as(&Token::bob());

    assert_eq!(harness.store.user_ids().len(), 2);
    assert_eq!(admins(&harness), [alice]);
    assert!(is_admin(&harness, &alice));
    assert!(!is_admin(&harness, &bob));
}

#[test]
fn two_users_with_the_other_the_admin_list_exactly_that_one() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&alice_with(json!(false)));
    let bob = harness.login_as(&bob_with(json!(true)));

    assert_eq!(admins(&harness), [bob]);
    assert!(!is_admin(&harness, &alice));
    assert!(is_admin(&harness, &bob));
}

#[test]
fn two_admins_are_both_listed() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&alice_with(json!(true)));
    let bob = harness.login_as(&bob_with(json!(true)));

    assert_eq!(admins(&harness), sorted([alice, bob]));
}

#[test]
fn one_admin_losing_the_claim_leaves_the_other_listed() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&alice_with(json!(true)));
    let bob = harness.login_as(&bob_with(json!(true)));

    harness.login_as(&alice_with(json!(false)));

    assert_eq!(admins(&harness), [bob]);
    assert!(!is_admin(&harness, &alice));
    assert!(is_admin(&harness, &bob));
}

#[test]
fn a_login_answers_the_callers_own_flag_and_not_another_users() {
    let mut harness = Harness::new();
    harness.login_as(&alice_with(json!(true)));

    let bob = harness.login(&Token::bob());

    assert_eq!(bob.json()["admin"], json!(false));
}

#[test]
fn a_login_with_a_changed_address_keeps_the_admin_while_the_claim_holds() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));
    let moved = Token::for_user(ALICE_SUBJECT, Some(ALICE_NEW_EMAIL)).with("admin", json!(true));

    let reply = harness.login(&moved);

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.json()["admin"], json!(true));
    assert_eq!(reply.json()["email"], ALICE_NEW_EMAIL);
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_login_keeps_the_time_zone_while_it_changes_the_flag() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));
    harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    let reply = harness.login(&alice_with(json!(false)));

    assert_eq!(reply.time_zone().as_deref(), Some("Asia/Tokyo"));
    assert!(!is_admin(&harness, &id));
}

#[test]
fn a_patch_after_an_admin_login_leaves_the_flag_and_the_admins_unchanged() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    let reply = harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.time_zone().as_deref(), Some("Europe/Paris"));
    let user = stored(&harness, &id);
    assert!(user.is_admin());
    assert_eq!(
        user.time_zone().map(account::TimeZone::as_str),
        Some("Europe/Paris")
    );
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_patch_that_clears_the_time_zone_leaves_the_admin_too() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));
    harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    let reply = harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":null}"#,
    );

    assert_eq!(reply.status(), 200);
    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_patch_with_a_token_whose_claim_has_gone_does_not_clear_the_flag() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    let reply = harness.patch(
        &id.to_string(),
        Some(&Token::alice()),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 200);
    assert!(is_admin(&harness, &id), "Only a login writes the flag");
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn a_patch_with_a_token_that_holds_true_does_not_set_the_flag() {
    let mut harness = Harness::new();
    let id = harness.login_as(&Token::alice());

    let reply = harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":"Europe/Paris"}"#,
    );

    assert_eq!(reply.status(), 200);
    assert!(!is_admin(&harness, &id), "Only a login writes the flag");
    assert_no_admins(&harness, "");
}

#[test]
fn a_get_after_an_admin_login_answers_what_the_login_answered() {
    let mut harness = Harness::new();
    let logged_in = harness.login(&alice_with(json!(true)));
    let id = logged_in.user_id();

    let reply = harness.get(&format!("/users/{id}"), Some(&alice_with(json!(true))));

    assert_eq!(reply.status(), 200);
    assert_eq!(reply.json()["admin"], json!(true));
    assert_eq!(reply.json(), logged_in.json());
}

#[test]
fn a_patch_answers_the_flag_the_user_item_holds() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));

    let reply = harness.patch(
        &id.to_string(),
        Some(&alice_with(json!(true))),
        r#"{"timeZone":"Asia/Tokyo"}"#,
    );

    assert_eq!(reply.json()["admin"], json!(true));
    assert_eq!(reply.json()["timeZone"], "Asia/Tokyo");
}

#[test]
fn a_refused_login_makes_no_admin() {
    let mut harness = Harness::new();
    let refused = [
        alice_with(json!(true)).without("sts"),
        alice_with(json!(true)).with("azp", json!("https://evil.example.com")),
        alice_with(json!(true)).with("exp", json!(1)),
        alice_with(json!(true)).signed_by(other_key()),
        Token::for_user(ALICE_SUBJECT, None).with("admin", json!(true)),
    ];

    for token in &refused {
        harness.login(token).assert_error(401, "unauthorized");
    }

    assert_eq!(
        harness.store.user_ids().len(),
        0,
        "A refused login made a user"
    );
    assert_no_admins(&harness, "");
}

#[test]
fn a_refused_login_does_not_take_the_admin_back() {
    let mut harness = Harness::new();
    let id = harness.login_as(&alice_with(json!(true)));
    let refused = [
        Token::alice().without("sts"),
        alice_with(json!(false)).with("exp", json!(1)),
        Token::for_user(ALICE_SUBJECT, None).with("admin", json!(false)),
        Token::for_user(ALICE_SUBJECT, None),
    ];

    for token in &refused {
        harness.login(token).assert_error(401, "unauthorized");
    }

    assert!(is_admin(&harness, &id));
    assert_eq!(admins(&harness), [id]);
}

#[test]
fn an_admin_claim_on_another_users_token_never_reaches_the_first_user() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());
    let bob = harness.login_as(&bob_with(json!(true)));

    assert_ne!(alice, bob);
    assert!(!is_admin(&harness, &alice));
    assert!(is_admin(&harness, &bob));
    assert_eq!(admins(&harness), [bob]);
}
