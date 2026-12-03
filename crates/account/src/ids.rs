//! A user's id: a `UUIDv4` the API makes (D104).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::UserIdError;

/// The length of a UUID in lowercase with hyphens.
const HYPHENATED_LEN: usize = 36;

/// A user's id: **a version 4 UUID, written in lowercase with hyphens** (D104), such as
/// `3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13`.
///
/// Parsing refuses any other UUID version, uppercase digits, braces, a URN and the form with no
/// hyphens, so that one user has one text and the text is a path segment and a table key
/// (`docs/history-table.md`) with no second spelling. [`UserId::random`] makes a new one, and it
/// converts to and from a [`Uuid`], for the `watch` crate's owner and watches (E0.7-T01-S03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct UserId(Uuid);

impl UserId {
    /// A new random id, a version 4 UUID.
    #[must_use]
    pub fn random() -> Self {
        Self(Uuid::new_v4())
    }

    /// The id from its text, checked.
    ///
    /// # Errors
    ///
    /// [`UserIdError::NotLowercaseHyphenated`] when `text` is not 36 lowercase hexadecimal digits
    /// and hyphens in a UUID's places, and [`UserIdError::NotVersion4`] when it is such a UUID of
    /// another version or variant.
    pub fn parse(text: &str) -> Result<Self, UserIdError> {
        let plain = text.len() == HYPHENATED_LEN
            && text.bytes().enumerate().all(|(at, byte)| match at {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte),
            });
        if !plain {
            return Err(UserIdError::NotLowercaseHyphenated);
        }
        // The `watch` crate's parser is the one check of a `UUIDv4`'s text (D104); the shape is
        // checked above only to say which error it is.
        watch::parse_uuid_v4(text)
            .map(Self)
            .ok_or(UserIdError::NotVersion4)
    }

    /// The id as a [`Uuid`], for the `watch` crate's owner and watches (E0.7-T01-S03).
    #[must_use]
    pub const fn to_uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.0.as_hyphenated(), f)
    }
}

impl FromStr for UserId {
    type Err = UserIdError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl TryFrom<String> for UserId {
    type Error = UserIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl TryFrom<Uuid> for UserId {
    type Error = UserIdError;

    /// The id of a [`Uuid`], refused unless it is a version 4 UUID of the RFC 4122 variant.
    fn try_from(uuid: Uuid) -> Result<Self, Self::Error> {
        if watch::is_uuid_v4(&uuid) {
            Ok(Self(uuid))
        } else {
            Err(UserIdError::NotVersion4)
        }
    }
}

impl From<UserId> for Uuid {
    fn from(id: UserId) -> Self {
        id.0
    }
}

impl From<UserId> for String {
    fn from(id: UserId) -> Self {
        id.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f13";

    #[test]
    fn a_random_id_is_a_version_4_uuid_in_lowercase_with_hyphens() {
        for _ in 0..20 {
            let id = UserId::random();
            let text = id.to_string();
            assert_eq!(text.len(), 36);
            assert_eq!(text, text.to_lowercase());
            assert_eq!(UserId::parse(&text), Ok(id));
            assert_eq!(id.to_uuid().get_version_num(), 4);
        }
        assert_ne!(UserId::random(), UserId::random());
    }

    #[test]
    fn the_text_of_an_id_is_read_back_and_written_the_same() {
        let id = UserId::parse(GOOD).expect("A version 4 UUID");
        assert_eq!(id.to_string(), GOOD);
        assert_eq!(GOOD.parse::<UserId>(), Ok(id));
        assert_eq!(String::from(id), GOOD);
        assert_eq!(
            serde_json::to_string(&id).expect("Written"),
            format!("\"{GOOD}\"")
        );
        assert_eq!(
            serde_json::from_str::<UserId>(&format!("\"{GOOD}\"")).expect("Read"),
            id
        );
    }

    #[test]
    fn another_spelling_of_a_uuid_is_refused() {
        let upper = GOOD.to_uppercase();
        let braced = format!("{{{GOOD}}}");
        let urn = format!("urn:uuid:{GOOD}");
        let simple = GOOD.replace('-', "");
        let padded = format!(" {GOOD}");
        for text in [
            upper.as_str(),
            braced.as_str(),
            urn.as_str(),
            simple.as_str(),
            padded.as_str(),
            "",
            "3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f1",
            "3f2a9c1e-5b7d-4e08-9a41-6c0d2b8e7f1g",
            "3f2a9c1e5-b7d-4e08-9a41-6c0d2b8e7f13",
        ] {
            assert_eq!(
                UserId::parse(text),
                Err(UserIdError::NotLowercaseHyphenated),
                "{text}"
            );
            assert!(serde_json::from_str::<UserId>(&format!("\"{text}\"")).is_err());
        }
    }

    #[test]
    fn a_uuid_of_another_version_or_variant_is_refused() {
        for text in [
            "00000000-0000-0000-0000-000000000000",
            // Version 1.
            "c232ab00-9414-11ec-b3c8-9f6bdeced846",
            // Version 5.
            "886313e1-3b8a-5372-9b90-0c9aee199e5d",
            // Version 7.
            "017f22e2-79b0-7cc3-98c4-dc0c0c07398f",
            // Version 4 with a variant that is not RFC 4122's.
            "3f2a9c1e-5b7d-4e08-ca41-6c0d2b8e7f13",
        ] {
            assert_eq!(UserId::parse(text), Err(UserIdError::NotVersion4), "{text}");
        }
    }

    #[test]
    fn a_uuid_converts_in_and_out_of_an_id() {
        let uuid = Uuid::parse_str(GOOD).expect("A UUID");
        let id = UserId::try_from(uuid).expect("A version 4 UUID");
        assert_eq!(Uuid::from(id), uuid);
        assert_eq!(id.to_uuid(), uuid);
        assert_eq!(UserId::try_from(Uuid::nil()), Err(UserIdError::NotVersion4));
    }

    #[test]
    fn an_error_names_the_rule_and_not_the_text() {
        let error = UserId::parse("not-a-uuid-at-all").expect_err("Refused");
        assert!(!error.to_string().contains("not-a-uuid"));
    }
}
