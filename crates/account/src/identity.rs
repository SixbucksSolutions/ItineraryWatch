//! An identity: who the identity provider says a caller is, held in one item only (D104).

use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

use crate::{SubjectError, UserId};

/// The longest a [`Subject`] MAY be, in bytes.
const MAX_SUBJECT_BYTES: usize = 128;

/// The identity provider that vouches for an identity. **Only Clerk for now** (D17, D104); a
/// provider added later adds a variant, and its items `IDENTITY#<provider>|<its id>` sit beside
/// Clerk's, pointing at the same users.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Provider {
    /// Clerk, whose name in a key is `clerk`.
    Clerk,
}

impl Provider {
    /// The provider's name as a key and an item hold it: lowercase, with no `#` or `|`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clerk => "clerk",
        }
    }
}

/// A caller's id at its identity provider, such as a Clerk user id: **a secret of the table's
/// layout, held in one item only** (D104).
///
/// **No log, panic, error text or `Debug` output can carry one**: `Debug` prints `Subject(..)`,
/// there is no `Display`, and the text is read only through [`Subject::expose`], whose caller
/// MUST NOT write it to a response, a path, a log or any item but the identity's. Serde writes it
/// as a plain string, for that one item and nowhere else.
///
/// **A subject is 1 to 128 bytes of `A` to `Z`, `a` to `z`, `0` to `9`, `_`, `-` and `.`**, so it
/// holds no `#` (which separates the parts of a key) and no `|` (which ends the provider's name
/// in one). Clerk's ids, `user_` and letters and digits, fit; **a provider whose ids do not fit
/// needs its own decision before it is added**, never a quiet widening of this rule.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Subject(String);

impl Subject {
    /// The subject, checked.
    ///
    /// # Errors
    ///
    /// A [`SubjectError`], whose text never holds the subject, when `text` is empty, is over 128
    /// bytes or holds a character the rule above refuses.
    pub fn new(text: impl Into<String>) -> Result<Self, SubjectError> {
        let text = text.into();
        if text.is_empty() {
            return Err(SubjectError::Empty);
        }
        if text.len() > MAX_SUBJECT_BYTES {
            return Err(SubjectError::TooLong);
        }
        if !text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        {
            return Err(SubjectError::BadCharacter);
        }
        Ok(Self(text))
    }

    /// The subject's text. **Its caller MUST NOT write it to a response, a path, a log or any
    /// item but the identity's** (D104).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Subject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Subject(..)")
    }
}

impl TryFrom<String> for Subject {
    type Error = SubjectError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl Serialize for Subject {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// Who an identity provider says a caller is: the provider and the caller's id there.
///
/// **`Debug` shows the provider and hides the subject**: `Identity { provider: Clerk, subject:
/// Subject(..) }`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Identity {
    provider: Provider,
    subject: Subject,
}

impl Identity {
    /// The identity of `subject` at `provider`.
    #[must_use]
    pub const fn new(provider: Provider, subject: Subject) -> Self {
        Self { provider, subject }
    }

    /// A Clerk user's identity, from the id in the session token's subject claim.
    ///
    /// # Errors
    ///
    /// A [`SubjectError`] when `subject` breaks [`Subject`]'s rule.
    pub fn clerk(subject: impl Into<String>) -> Result<Self, SubjectError> {
        Ok(Self::new(Provider::Clerk, Subject::new(subject)?))
    }

    /// The provider.
    #[must_use]
    pub const fn provider(&self) -> Provider {
        self.provider
    }

    /// The caller's id at the provider.
    #[must_use]
    pub const fn subject(&self) -> &Subject {
        &self.subject
    }
}

/// The identity item (`docs/history-table.md`): an identity and the user it points at. **The one
/// item that holds a provider's id** (D104).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "IdentityRecordWire", into = "IdentityRecordWire")]
pub struct IdentityRecord {
    identity: Identity,
    user_id: UserId,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct IdentityRecordWire {
    provider: Provider,
    subject: Subject,
    user_id: UserId,
}

impl IdentityRecord {
    /// The record that `identity` is the user `user_id`.
    #[must_use]
    pub const fn new(identity: Identity, user_id: UserId) -> Self {
        Self { identity, user_id }
    }

    /// The identity.
    #[must_use]
    pub const fn identity(&self) -> &Identity {
        &self.identity
    }

    /// The user the identity points at.
    #[must_use]
    pub const fn user_id(&self) -> UserId {
        self.user_id
    }
}

impl From<IdentityRecordWire> for IdentityRecord {
    fn from(wire: IdentityRecordWire) -> Self {
        Self::new(Identity::new(wire.provider, wire.subject), wire.user_id)
    }
}

impl From<IdentityRecord> for IdentityRecordWire {
    fn from(record: IdentityRecord) -> Self {
        Self {
            provider: record.identity.provider,
            subject: record.identity.subject,
            user_id: record.user_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLERK_ID: &str = "user_2exampleAbC123xYz";

    #[test]
    fn a_clerk_style_id_is_a_subject() {
        let identity = Identity::clerk(CLERK_ID).expect("A Clerk-style id");
        assert_eq!(identity.provider(), Provider::Clerk);
        assert_eq!(identity.provider().as_str(), "clerk");
        assert_eq!(identity.subject().expose(), CLERK_ID);
    }

    #[test]
    fn a_subject_with_a_hash_or_a_bar_or_any_other_character_is_refused() {
        for text in [
            "user#1",
            "user|1",
            "user 1",
            "user/1",
            "user@x.example.com",
            "usér",
            "user\n1",
            "",
        ] {
            assert!(Subject::new(text).is_err(), "{text:?}");
        }
        assert_eq!(Subject::new(""), Err(SubjectError::Empty));
        assert_eq!(Subject::new("a#b"), Err(SubjectError::BadCharacter));
        assert!(Subject::new("a".repeat(128)).is_ok());
        assert_eq!(Subject::new("a".repeat(129)), Err(SubjectError::TooLong));
        assert!(Subject::new("a.b_c-d").is_ok());
    }

    #[test]
    fn debug_hides_the_subject() {
        let identity = Identity::clerk(CLERK_ID).expect("An identity");
        let record = IdentityRecord::new(identity.clone(), UserId::random());
        for text in [
            format!("{identity:?}"),
            format!("{:?}", identity.subject()),
            format!("{record:?}"),
            format!("{:#?}", Some(&record)),
        ] {
            assert!(!text.contains("2example"), "{text}");
            assert!(!text.contains("user_2"), "{text}");
        }
        assert_eq!(
            format!("{identity:?}"),
            "Identity { provider: Clerk, subject: Subject(..) }"
        );
    }

    #[test]
    fn an_error_holds_neither_the_subject_nor_the_refused_text() {
        let error = Subject::new("user_2example#bad").expect_err("Refused");
        let text = format!("{error} {error:?}");
        assert!(!text.contains("2example"), "{text}");
        // A record whose subject is refused on read says why with no text of it either.
        let read = serde_json::from_str::<IdentityRecord>(
            r#"{"provider":"clerk","subject":"user_2example#bad","userId":"3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13"}"#,
        )
        .expect_err("Refused");
        assert!(!read.to_string().contains("2example"), "{read}");
    }

    #[test]
    fn a_record_is_written_and_read_as_its_three_fields_and_no_others() {
        let user = UserId::random();
        let record = IdentityRecord::new(Identity::clerk(CLERK_ID).expect("An identity"), user);
        let json = serde_json::to_value(&record).expect("Written");
        assert_eq!(
            json,
            serde_json::json!({"provider": "clerk", "subject": CLERK_ID, "userId": user.to_string()})
        );
        let back: IdentityRecord = serde_json::from_value(json.clone()).expect("Read");
        assert_eq!(back, record);
        assert_eq!(back.user_id(), user);
        assert_eq!(back.identity().subject().expose(), CLERK_ID);
        let mut extra = json;
        extra["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<IdentityRecord>(extra).is_err());
        let other = serde_json::json!({"provider": "other", "subject": CLERK_ID, "userId": user.to_string()});
        assert!(serde_json::from_value::<IdentityRecord>(other).is_err());
    }
}
