//! Clerk's session token, verified with no network call (D106).

use account::Identity;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde_json::{Map, Value};
use watch::EmailAddress;

use crate::config::{ConfigError, PUBLIC_KEY_VARIABLE, TokenSettings, check_token_settings};

/// The clock skew allowed on `exp`, `nbf` and `iat`, in seconds, as Clerk's own verifier allows
/// (`docs/research/clerk.md`, section 2).
pub const LEEWAY_SECONDS: u64 = 5;

/// The one session status a token MAY carry.
const ACTIVE: &str = "active";

/// Verifies Clerk's session tokens against one [`TokenSettings`] (D106).
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **The token MUST come from `Authorization: Bearer <token>`**, `Bearer` in any case, then one
///   space, then the token, which MUST be a JWT of three base64url parts.
/// - **Its header's `alg` MUST be `RS256`**; any other, `none` and `HS256` included, is refused
///   before its signature is looked at. Header parameters it does not know are ignored, as Clerk
///   asks (`docs/research/clerk.md`, section 1).
/// - **It MUST be signed by the configured key**, which `jsonwebtoken` checks on aws-lc-rs.
/// - **Its claims are then checked here, in this order**, against the `now` the caller gives:
///   `iss` exactly the configured issuer; `exp` present and `now` no later than `exp` + 5 s; `nbf`
///   present and `now` + 5 s no earlier than `nbf`; `iat` present and no later than `now` + 5 s;
///   `azp` present and exactly one of the configured origins; `sts` exactly `active`; and `sub` an
///   [`account::Subject`]. `aud` is not looked at. **A claim of the wrong JSON type is
///   [`Refusal::Malformed`]**, as is a time that is not a whole number of seconds from 0.
/// - **The `admin` claim** (E0.9-T01-S03, D147, 1) **makes the caller an admin only when it is
///   the JSON value `true`**, which Clerk puts there from the user's public metadata
///   (`{{user.public_metadata.admin}}`, `docs/research/clerk.md`, section 7). **No value of it
///   refuses a token**: a missing claim, `null`, `false`, a string (`"true"` included), a number
///   or any other value makes a caller who is not an admin, as the `email` claim's absence makes
///   no address.
/// - **No refusal and no `Debug` output holds the token, a claim's value or the key.**
#[derive(Clone)]
pub struct Verifier {
    key: DecodingKey,
    validation: Validation,
    issuer: String,
    authorized_parties: Vec<String>,
}

impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Verifier")
            .field("issuer", &self.issuer)
            .field("authorized_parties", &self.authorized_parties)
            .finish_non_exhaustive()
    }
}

/// Who a verified token says the caller is.
///
/// **`Debug` hides the subject and the address**, as [`Identity`]'s and [`EmailAddress`]'s do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    identity: Identity,
    email: Option<EmailAddress>,
    admin: bool,
}

impl Caller {
    /// The caller's identity: Clerk and the token's `sub`.
    #[must_use]
    pub const fn identity(&self) -> &Identity {
        &self.identity
    }

    /// The address in the token's `email` claim, if it holds a valid one.
    #[must_use]
    pub const fn email(&self) -> Option<&EmailAddress> {
        self.email.as_ref()
    }

    /// Whether the token's `admin` claim was the JSON value `true`, and nothing else
    /// ([`Verifier`]'s rules). **Every admin route decides by this alone** (the v0.9 epic's design
    /// calls), never by the user item's copy.
    #[must_use]
    pub const fn is_admin(&self) -> bool {
        self.admin
    }
}

/// Why a token is refused. **Every refusal is answered with the same 401**; the name is for the
/// log line only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No `Authorization` header, or not `Bearer <token>`.
    Missing,
    /// Not a JWT, or a header or claim of the wrong type, or no `iat`.
    Malformed,
    /// An `alg` other than RS256, such as `none` or `HS256`.
    Algorithm,
    /// Not signed by the configured key.
    Signature,
    /// `iss` missing, or not exactly the configured issuer.
    Issuer,
    /// `exp` missing, or `now` past `exp` + 5 s.
    Expired,
    /// `nbf` missing, or `now` + 5 s before `nbf`.
    NotYetValid,
    /// `iat` more than 5 s after `now`.
    IssuedInFuture,
    /// `azp` missing, or not one of the configured origins exactly.
    AuthorizedParty,
    /// `sts` missing, or not exactly `active`.
    SessionStatus,
    /// `sub` missing, or not an [`account::Subject`].
    Subject,
}

impl Refusal {
    /// The refusal's name in snake case, such as `not_yet_valid`, **for the log line only**.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Malformed => "malformed",
            Self::Algorithm => "algorithm",
            Self::Signature => "signature",
            Self::Issuer => "issuer",
            Self::Expired => "expired",
            Self::NotYetValid => "not_yet_valid",
            Self::IssuedInFuture => "issued_in_future",
            Self::AuthorizedParty => "authorized_party",
            Self::SessionStatus => "session_status",
            Self::Subject => "subject",
        }
    }
}

impl Verifier {
    /// A verifier for `settings`, checked as the variables are (`config_from`).
    ///
    /// # Errors
    ///
    /// A [`ConfigError`] naming the variable whose setting breaks its rule, or
    /// [`PUBLIC_KEY_VARIABLE`] when the key is not an RSA public key in PEM.
    pub fn new(settings: &TokenSettings) -> Result<Self, ConfigError> {
        check_token_settings(settings)?;
        let key = DecodingKey::from_rsa_pem(settings.public_key_pem.as_bytes()).map_err(|_| {
            ConfigError::new(PUBLIC_KEY_VARIABLE, "is not an RSA public key in PEM")
        })?;
        // The signature and the algorithm only: the claims are checked here, against the
        // caller's `now`, since `jsonwebtoken` reads the system's clock.
        let mut validation = Validation::new(Algorithm::RS256);
        validation.required_spec_claims.clear();
        validation.validate_exp = false;
        validation.validate_nbf = false;
        validation.validate_aud = false;
        validation.leeway = 0;
        Ok(Self {
            key,
            validation,
            issuer: settings.issuer.clone(),
            authorized_parties: settings.authorized_parties.clone(),
        })
    }

    /// Verifies the token in `authorization`, the `Authorization` header's value as received, if
    /// any, at `now`, in Unix seconds.
    ///
    /// # Errors
    ///
    /// The first [`Refusal`] the rules in [`Verifier`]'s rustdoc find.
    pub fn verify(&self, authorization: Option<&str>, now: u64) -> Result<Caller, Refusal> {
        let token = bearer(authorization).ok_or(Refusal::Missing)?;
        check_algorithm(token)?;
        let claims = jsonwebtoken::decode::<Map<String, Value>>(token, &self.key, &self.validation)
            .map_err(|error| match error.kind() {
                ErrorKind::InvalidSignature => Refusal::Signature,
                ErrorKind::InvalidAlgorithm => Refusal::Algorithm,
                _ => Refusal::Malformed,
            })?
            .claims;
        self.check_claims(&claims, now)
    }

    /// Checks the claims of a token whose signature is good, in the order [`Verifier`] gives.
    fn check_claims(&self, claims: &Map<String, Value>, now: u64) -> Result<Caller, Refusal> {
        let issuer = text(claims, "iss")?.ok_or(Refusal::Issuer)?;
        if issuer != self.issuer {
            return Err(Refusal::Issuer);
        }
        let expires = seconds(claims, "exp")?.ok_or(Refusal::Expired)?;
        if now > expires.saturating_add(LEEWAY_SECONDS) {
            return Err(Refusal::Expired);
        }
        let not_before = seconds(claims, "nbf")?.ok_or(Refusal::NotYetValid)?;
        if now.saturating_add(LEEWAY_SECONDS) < not_before {
            return Err(Refusal::NotYetValid);
        }
        let issued_at = seconds(claims, "iat")?.ok_or(Refusal::Malformed)?;
        if issued_at > now.saturating_add(LEEWAY_SECONDS) {
            return Err(Refusal::IssuedInFuture);
        }
        let party = text(claims, "azp")?.ok_or(Refusal::AuthorizedParty)?;
        if !self.authorized_parties.iter().any(|known| known == party) {
            return Err(Refusal::AuthorizedParty);
        }
        if text(claims, "sts")?.ok_or(Refusal::SessionStatus)? != ACTIVE {
            return Err(Refusal::SessionStatus);
        }
        let subject = text(claims, "sub")?.ok_or(Refusal::Subject)?;
        let identity = Identity::clerk(subject).map_err(|_| Refusal::Subject)?;
        let email = claims
            .get("email")
            .and_then(Value::as_str)
            .and_then(|address| EmailAddress::new(address).ok());
        Ok(Caller {
            identity,
            email,
            admin: is_admin_claim(claims),
        })
    }
}

/// Whether the claims' `admin` is exactly the JSON value `true`: any other value, or none, is not
/// an admin's, and is no refusal.
fn is_admin_claim(claims: &Map<String, Value>) -> bool {
    claims.get("admin") == Some(&Value::Bool(true))
}

/// The token in an `Authorization` header's value: `Bearer` in any case, one space, then a token
/// that is not empty.
fn bearer(authorization: Option<&str>) -> Option<&str> {
    let value = authorization?;
    let (scheme, token) = value.split_at_checked(7)?;
    (scheme.eq_ignore_ascii_case("bearer ") && !token.is_empty()).then_some(token)
}

/// Refuses a token that is not three base64url parts whose header is a JSON object with a string
/// `alg` ([`Refusal::Malformed`]), or whose `alg` is not `RS256` ([`Refusal::Algorithm`]). It is
/// read here, before `jsonwebtoken` reads it, so that an algorithm `jsonwebtoken` does not know,
/// such as `none`, is told from a malformed header.
fn check_algorithm(token: &str) -> Result<(), Refusal> {
    let mut parts = token.split('.');
    let (Some(header), Some(_), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Refusal::Malformed);
    };
    let bytes = URL_SAFE_NO_PAD
        .decode(header)
        .map_err(|_| Refusal::Malformed)?;
    let header: Map<String, Value> =
        serde_json::from_slice(&bytes).map_err(|_| Refusal::Malformed)?;
    match header.get("alg").map(Value::as_str) {
        Some(Some("RS256")) => Ok(()),
        Some(Some(_)) => Err(Refusal::Algorithm),
        _ => Err(Refusal::Malformed),
    }
}

/// A string claim, `None` when absent, and [`Refusal::Malformed`] when of another type.
fn text<'a>(claims: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>, Refusal> {
    match claims.get(name) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(Refusal::Malformed),
    }
}

/// A time claim, whole Unix seconds from 0, `None` when absent, and [`Refusal::Malformed`] when
/// of another type.
fn seconds(claims: &Map<String, Value>, name: &str) -> Result<Option<u64>, Refusal> {
    match claims.get(name) {
        None => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or(Refusal::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_bearer_scheme_is_matched_in_any_case_with_one_space() {
        assert_eq!(bearer(Some("Bearer a.b.c")), Some("a.b.c"));
        assert_eq!(bearer(Some("bearer a.b.c")), Some("a.b.c"));
        assert_eq!(bearer(Some("BEARER a.b.c")), Some("a.b.c"));
        for value in [
            "",
            "Bearer",
            "Bearer ",
            "Bearera.b.c",
            "Basic a.b.c",
            "Béarer a",
        ] {
            assert_eq!(bearer(Some(value)), None, "{value:?}");
        }
        assert_eq!(bearer(None), None);
        // A second space is the token's, which is then not a JWT.
        assert_eq!(bearer(Some("Bearer  a.b.c")), Some(" a.b.c"));
    }

    fn part(value: &Value) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).expect("JSON"))
    }

    #[test]
    fn the_algorithm_is_read_before_the_signature() {
        let token = |header: &Value| format!("{}.e30.c2ln", part(header));
        assert_eq!(check_algorithm(&token(&json!({"alg": "RS256"}))), Ok(()));
        assert_eq!(
            check_algorithm(&token(
                &json!({"alg": "RS256", "kid": "k", "oiat": 1, "new": [1]})
            )),
            Ok(())
        );
        for alg in ["none", "HS256", "RS384", "PS256", "ES256", "rs256", ""] {
            assert_eq!(
                check_algorithm(&token(&json!({"alg": alg}))),
                Err(Refusal::Algorithm),
                "{alg}"
            );
        }
        for header in [
            json!({}),
            json!({"alg": 256}),
            json!({"alg": null}),
            json!([1]),
        ] {
            assert_eq!(
                check_algorithm(&token(&header)),
                Err(Refusal::Malformed),
                "{header}"
            );
        }
        for token in ["", "a", "a.b", "a.b.c.d", "!!.e30.c2ln", "e30.e30.c2ln"] {
            assert!(check_algorithm(token).is_err(), "{token}");
        }
    }

    #[test]
    fn a_time_claim_is_whole_seconds_from_0() {
        let claims = json!({"a": 5, "b": 5.5, "c": -1, "d": "5", "e": null})
            .as_object()
            .cloned()
            .expect("An object");
        assert_eq!(seconds(&claims, "a"), Ok(Some(5)));
        assert_eq!(seconds(&claims, "missing"), Ok(None));
        for name in ["b", "c", "d", "e"] {
            assert_eq!(seconds(&claims, name), Err(Refusal::Malformed), "{name}");
        }
    }

    #[test]
    fn only_the_json_value_true_is_an_admins_claim() {
        let admin = |value: Option<Value>| {
            let mut claims = json!({"sub": "user_2example"})
                .as_object()
                .cloned()
                .expect("An object");
            if let Some(value) = value {
                claims.insert("admin".to_owned(), value);
            }
            is_admin_claim(&claims)
        };
        assert!(admin(Some(json!(true))));
        assert!(!admin(None));
        for value in [
            json!(null),
            json!(false),
            json!("true"),
            json!("True"),
            json!("{{user.public_metadata.admin}}"),
            json!(1),
            json!(0),
            json!([true]),
            json!({"admin": true}),
        ] {
            assert!(!admin(Some(value.clone())), "{value}");
        }
    }

    #[test]
    fn every_refusal_has_a_distinct_snake_case_name() {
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
        let mut names: Vec<_> = all.iter().map(|refusal| refusal.name()).collect();
        assert!(names.iter().all(|name| {
            name.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        }));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
    }
}
