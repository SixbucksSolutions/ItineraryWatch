//! What the verifier accepts: a good token, the 5-second skew's edges, a lower-case scheme, and
//! the header parameters and claims it ignores.

use account::Identity;
use serde_json::json;

use crate::common::{
    ALICE_EMAIL, ALICE_SUBJECT, NOW, Token, at, caller_of, settings, verifier, verify,
};

#[test]
fn a_good_token_passes_and_names_the_clerk_identity() {
    let caller = caller_of(&Token::alice());
    assert_eq!(
        caller.identity(),
        &Identity::clerk(ALICE_SUBJECT).expect("A subject")
    );
}

#[test]
fn a_good_token_gives_the_email_claim_as_the_callers_address() {
    let caller = caller_of(&Token::alice());
    assert_eq!(
        caller.email().map(watch::EmailAddress::expose),
        Some(ALICE_EMAIL)
    );
}

#[test]
fn a_token_without_an_email_claim_passes_with_no_address() {
    let caller = caller_of(&Token::for_user(ALICE_SUBJECT, None));
    assert!(caller.email().is_none());
}

#[test]
fn a_null_email_claim_passes_with_no_address() {
    let caller = caller_of(&Token::alice().with("email", json!(null)));
    assert!(caller.email().is_none());
}

#[test]
fn an_email_claim_that_is_not_an_address_passes_with_no_address() {
    let caller = caller_of(&Token::alice().with("email", json!("not an address")));
    assert!(caller.email().is_none());
}

#[test]
fn a_token_5_seconds_past_its_expiry_is_accepted() {
    caller_of(&Token::alice().with("exp", json!(at(-5))));
}

#[test]
fn a_token_5_seconds_before_its_not_before_is_accepted() {
    caller_of(&Token::alice().with("nbf", json!(at(5))));
}

#[test]
fn a_token_issued_5_seconds_ahead_is_accepted() {
    caller_of(&Token::alice().with("iat", json!(at(5))));
}

#[test]
fn a_token_expiring_and_starting_at_now_is_accepted() {
    caller_of(
        &Token::alice()
            .with("exp", json!(NOW))
            .with("nbf", json!(NOW)),
    );
}

#[test]
fn a_lower_case_bearer_scheme_is_accepted() {
    let header = format!("bearer {}", Token::alice().encode());
    assert!(verify(Some(&header)).is_ok());
}

#[test]
fn an_upper_case_bearer_scheme_is_accepted() {
    let header = format!("BEARER {}", Token::alice().encode());
    assert!(verify(Some(&header)).is_ok());
}

#[test]
fn an_unknown_header_parameter_is_ignored() {
    caller_of(&Token::alice().with_header("oiat", json!(1_799_999_999)));
}

#[test]
fn an_unknown_claim_is_ignored() {
    caller_of(
        &Token::alice()
            .with("pla", json!("u:free"))
            .with("o", json!({"id": "org_test01", "rol": "admin"}))
            .with("something_new", json!({"a": [1, 2, 3]})),
    );
}

#[test]
fn the_verifier_is_built_once_and_checks_many_tokens() {
    let verifier = verifier();
    for _ in 0..3 {
        assert!(verifier.verify(Some(&Token::alice().bearer()), NOW).is_ok());
    }
}

#[test]
fn a_public_key_that_is_not_a_pem_is_refused_at_construction() {
    let mut bad = settings();
    bad.public_key_pem = "this is not a public key".to_owned();
    assert!(api_lambda::Verifier::new(&bad).is_err());
}

#[test]
fn a_construction_error_does_not_repeat_the_key_it_was_given() {
    let mut bad = settings();
    bad.public_key_pem =
        "-----BEGIN PUBLIC KEY-----\nQUJDREVGRw==\n-----END PUBLIC KEY-----\n".to_owned();
    let Err(error) = api_lambda::Verifier::new(&bad) else {
        panic!("A key that is not RSA was accepted");
    };
    assert!(!error.to_string().contains("QUJDREVGRw"));
}
