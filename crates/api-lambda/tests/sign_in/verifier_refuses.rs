//! What the verifier refuses, and with which `Refusal`: a header that is not a bearer token,
//! a token that is not a JWT, a wrong algorithm or signature, and each claim made wrong in
//! exactly one way, with the 5-second skew's first refused second.

use api_lambda::Refusal;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;

use crate::common::{ISSUER, Token, at, other_key, public_key_secrets, refusal_of, verify};

fn refusal_of_header(header: Option<&str>) -> Refusal {
    match verify(header) {
        Ok(_) => panic!("The header was accepted"),
        Err(refusal) => refusal,
    }
}

#[test]
fn no_authorization_header_is_missing() {
    assert_eq!(refusal_of_header(None), Refusal::Missing);
}

#[test]
fn a_basic_scheme_is_missing() {
    assert_eq!(
        refusal_of_header(Some("Basic dXNlcjpwYXNzd29yZA==")),
        Refusal::Missing
    );
}

#[test]
fn a_bearer_scheme_with_no_token_is_missing() {
    assert_eq!(refusal_of_header(Some("Bearer")), Refusal::Missing);
}

#[test]
fn a_bearer_scheme_and_a_space_with_no_token_is_refused() {
    assert!(verify(Some("Bearer ")).is_err());
}

#[test]
fn a_token_with_no_scheme_is_missing() {
    assert_eq!(
        refusal_of_header(Some(&Token::alice().encode())),
        Refusal::Missing
    );
}

#[test]
fn an_empty_header_is_missing() {
    assert_eq!(refusal_of_header(Some("")), Refusal::Missing);
}

#[test]
fn text_that_is_not_a_jwt_is_malformed() {
    assert_eq!(
        refusal_of_header(Some("Bearer this-is-not-a-token")),
        Refusal::Malformed
    );
}

#[test]
fn three_parts_that_are_not_base64_are_malformed() {
    assert_eq!(
        refusal_of_header(Some("Bearer !!!.???.***")),
        Refusal::Malformed
    );
}

#[test]
fn three_parts_that_are_not_json_are_malformed() {
    let part = URL_SAFE_NO_PAD.encode(b"not json");
    let header = format!("Bearer {part}.{part}.{part}");
    assert_eq!(refusal_of_header(Some(&header)), Refusal::Malformed);
}

#[test]
fn four_parts_are_malformed() {
    let header = format!("Bearer {}.extra", Token::alice().encode());
    assert_eq!(refusal_of_header(Some(&header)), Refusal::Malformed);
}

#[test]
fn a_claim_of_the_wrong_type_is_malformed() {
    assert_eq!(
        refusal_of(&Token::alice().with("exp", json!("tomorrow"))),
        Refusal::Malformed
    );
}

#[test]
fn an_issuer_or_party_given_as_a_list_is_malformed() {
    // `jsonwebtoken` itself reads an `iss` list as several issuers; this verifier MUST NOT.
    for (name, value) in [
        ("iss", json!([ISSUER])),
        ("azp", json!(["https://api.example.com"])),
        ("sts", json!(["active"])),
        ("sub", json!(1)),
    ] {
        assert_eq!(
            refusal_of(&Token::alice().with(name, value)),
            Refusal::Malformed,
            "{name}"
        );
    }
}

#[test]
fn a_missing_issued_at_is_malformed() {
    assert_eq!(
        refusal_of(&Token::alice().without("iat")),
        Refusal::Malformed
    );
}

#[test]
fn a_token_signed_by_another_key_is_a_signature_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().signed_by(other_key())),
        Refusal::Signature
    );
}

#[test]
fn a_payload_changed_after_signing_is_a_signature_refusal() {
    let signed = Token::alice().encode();
    let forged_claims = Token::for_user("user_test99", Some("mallory@example.com")).encode();
    let signature = signed.rsplit('.').next().expect("A signature part");
    let forged_payload = forged_claims.split('.').nth(1).expect("A payload part");
    let header = signed.split('.').next().expect("A header part");
    let forged = format!("Bearer {header}.{forged_payload}.{signature}");
    assert_eq!(refusal_of_header(Some(&forged)), Refusal::Signature);
}

#[test]
fn alg_none_is_an_algorithm_refusal() {
    assert_eq!(refusal_of(&Token::alice().alg_none()), Refusal::Algorithm);
}

#[test]
fn alg_none_with_a_signature_part_is_an_algorithm_refusal() {
    let token = Token::alice().alg_none().encode();
    let with_signature = format!("{token}c2lnbmF0dXJl");
    assert_eq!(
        refusal_of_header(Some(&format!("Bearer {with_signature}"))),
        Refusal::Algorithm
    );
}

#[test]
fn hs256_signed_with_the_public_keys_bytes_is_an_algorithm_refusal() {
    for secret in public_key_secrets() {
        assert_eq!(
            refusal_of(&Token::alice().hs256_with(&secret)),
            Refusal::Algorithm
        );
    }
}

#[test]
fn another_rsa_algorithm_is_an_algorithm_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with_header("alg", json!("RS512"))),
        Refusal::Algorithm
    );
}

#[test]
fn an_issuer_with_a_trailing_slash_is_an_issuer_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("iss", json!(format!("{ISSUER}/")))),
        Refusal::Issuer
    );
}

#[test]
fn another_issuer_host_is_an_issuer_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("iss", json!("https://clerk.example.org"))),
        Refusal::Issuer
    );
}

#[test]
fn a_missing_issuer_is_an_issuer_refusal() {
    assert_eq!(refusal_of(&Token::alice().without("iss")), Refusal::Issuer);
}

#[test]
fn a_token_6_seconds_past_its_expiry_is_expired() {
    assert_eq!(
        refusal_of(&Token::alice().with("exp", json!(at(-6)))),
        Refusal::Expired
    );
}

#[test]
fn a_missing_expiry_is_expired() {
    assert_eq!(refusal_of(&Token::alice().without("exp")), Refusal::Expired);
}

#[test]
fn a_token_6_seconds_before_its_not_before_is_not_yet_valid() {
    assert_eq!(
        refusal_of(&Token::alice().with("nbf", json!(at(6)))),
        Refusal::NotYetValid
    );
}

#[test]
fn a_missing_not_before_is_not_yet_valid() {
    assert_eq!(
        refusal_of(&Token::alice().without("nbf")),
        Refusal::NotYetValid
    );
}

#[test]
fn a_token_issued_6_seconds_ahead_is_issued_in_the_future() {
    assert_eq!(
        refusal_of(&Token::alice().with("iat", json!(at(6)))),
        Refusal::IssuedInFuture
    );
}

#[test]
fn a_missing_authorized_party_is_refused() {
    assert_eq!(
        refusal_of(&Token::alice().without("azp")),
        Refusal::AuthorizedParty
    );
}

#[test]
fn another_origin_is_an_authorized_party_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("azp", json!("https://evil.example.com"))),
        Refusal::AuthorizedParty
    );
}

#[test]
fn the_right_origin_with_a_trailing_slash_is_an_authorized_party_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("azp", json!("https://api.example.com/"))),
        Refusal::AuthorizedParty
    );
}

#[test]
fn a_missing_session_status_is_refused() {
    assert_eq!(
        refusal_of(&Token::alice().without("sts")),
        Refusal::SessionStatus
    );
}

#[test]
fn a_pending_session_is_a_session_status_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("sts", json!("pending"))),
        Refusal::SessionStatus
    );
}

#[test]
fn a_missing_subject_is_a_subject_refusal() {
    assert_eq!(refusal_of(&Token::alice().without("sub")), Refusal::Subject);
}

#[test]
fn a_subject_holding_a_pipe_is_a_subject_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("sub", json!("user_test01|clerk"))),
        Refusal::Subject
    );
}

#[test]
fn a_subject_holding_a_hash_is_a_subject_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("sub", json!("user_test01#META"))),
        Refusal::Subject
    );
}

#[test]
fn an_empty_subject_is_a_subject_refusal() {
    assert_eq!(
        refusal_of(&Token::alice().with("sub", json!(""))),
        Refusal::Subject
    );
}

#[test]
fn every_refusal_has_its_own_non_empty_lower_case_name() {
    let all = [
        Refusal::Missing,
        Refusal::Malformed,
        Refusal::Algorithm,
        Refusal::Signature,
        Refusal::Issuer,
        Refusal::Expired,
        Refusal::NotYetValid,
        Refusal::IssuedInFuture,
        Refusal::AuthorizedParty,
        Refusal::SessionStatus,
        Refusal::Subject,
    ];
    let mut names: Vec<&str> = all.into_iter().map(Refusal::name).collect();
    for name in &names {
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
            "The refusal name {name} is lower-case snake_case"
        );
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "Each refusal has its own name");
}
