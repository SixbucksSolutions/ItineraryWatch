//! The errors of the records' checks. **No text here holds an email address, a Clerk user id or
//! the text that was refused** (D92, D104): each is a sentence about the rule, never the value.

use std::fmt;

/// Why text is not a [`UserId`](crate::UserId).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserIdError {
    /// The text is not 36 characters of lowercase hexadecimal digits with hyphens after the 8th,
    /// 12th, 16th and 20th: uppercase digits, braces, a URN and the form with no hyphens are all
    /// refused.
    NotLowercaseHyphenated,
    /// The UUID is not a version 4 UUID of the RFC 4122 variant, such as the nil UUID or a
    /// version 1, 5 or 7 one.
    NotVersion4,
}

impl fmt::Display for UserIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotLowercaseHyphenated => {
                "A user's id is a UUID in lowercase with hyphens, 36 characters"
            }
            Self::NotVersion4 => "A user's id is a version 4 UUID",
        })
    }
}

impl std::error::Error for UserIdError {}

/// Why text is not a [`Subject`](crate::Subject).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectError {
    /// The subject is empty.
    Empty,
    /// The subject is longer than 128 bytes.
    TooLong,
    /// The subject holds a character other than `A` to `Z`, `a` to `z`, `0` to `9`, `_`, `-`
    /// and `.`, so no `#` or `|`.
    BadCharacter,
}

impl fmt::Display for SubjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "An identity's subject is empty",
            Self::TooLong => "An identity's subject is longer than 128 bytes",
            Self::BadCharacter => {
                "An identity's subject holds a character other than letters, digits, underscore, \
                 hyphen and full stop"
            }
        })
    }
}

impl std::error::Error for SubjectError {}

/// Why text is not a [`TimeZone`](crate::TimeZone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeZoneError {
    /// The name is empty.
    Empty,
    /// The name is longer than 64 bytes.
    TooLong,
    /// The name holds a character other than `A` to `Z`, `a` to `z`, `0` to `9`, `/`, `_`, `-`
    /// and `+`.
    BadCharacter,
}

impl fmt::Display for TimeZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "A time zone's name is empty",
            Self::TooLong => "A time zone's name is longer than 64 bytes",
            Self::BadCharacter => {
                "A time zone's name holds a character other than letters, digits, slash, \
                 underscore, hyphen and plus"
            }
        })
    }
}

impl std::error::Error for TimeZoneError {}
