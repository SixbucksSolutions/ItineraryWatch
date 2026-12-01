//! The errors of the records' checks. No text here holds an email address (D92).

use std::fmt;

use report::CruiseLine;

/// Why text is not a [`WatchId`](crate::WatchId). Its text is a sentence for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchIdError {
    /// The id is empty.
    Empty,
    /// The id is longer than 64 characters.
    TooLong,
    /// The id holds a character other than `a` to `z`, `0` to `9` and `-`.
    BadCharacter,
}

impl fmt::Display for WatchIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "A watch's id is empty",
            Self::TooLong => "A watch's id is longer than 64 characters",
            Self::BadCharacter => {
                "A watch's id holds a character other than a to z, 0 to 9 and a hyphen"
            }
        })
    }
}

impl std::error::Error for WatchIdError {}

/// Why text is not an [`EmailAddress`](crate::EmailAddress). **The text never holds the address.**
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmailAddressError;

impl fmt::Display for EmailAddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "An email address needs one '@', a local part, a domain with a dot, and no spaces",
        )
    }
}

impl std::error::Error for EmailAddressError {}

/// Why a record is refused. Its text is a sentence for a person and never holds an email address
/// or a URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// A watch's title is empty.
    EmptyTitle,
    /// A watch has no search.
    NoSearches,
    /// A watch has two searches for one cruise line (D2).
    TwoSearchesForOneLine(CruiseLine),
    /// A watch has no recipient.
    NoRecipients,
    /// A search's URL is not an `https` URL on its cruise line's site.
    BadSearchUrl(CruiseLine),
    /// A time zone is empty.
    EmptyTimeZone,
    /// A send's recipient position is 0; positions count from 1.
    RecipientPositionZero,
    /// Two sends of a day's result name one recipient position.
    RecipientPositionTwice(u32),
    /// A successful send holds an error text.
    SuccessWithError(u32),
    /// An alert state is failing, and lacks its reason, since day or last-told day, or one of
    /// them is empty.
    FailingStateIncomplete,
    /// A failing alert state's reason is neither a D9 reason's snake-case name nor `no_check`.
    UnknownAlertReason,
    /// A failing alert state's days run backwards: its since day is after its last-told day, or
    /// its last-told day is after its last day.
    FailingStateDaysBackwards,
    /// An alert state is not failing, and holds a reason, since day or last-told day.
    HealthyStateHoldsFailure,
}

impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => f.write_str("A watch's title is empty"),
            Self::NoSearches => f.write_str("A watch has no search"),
            Self::TwoSearchesForOneLine(line) => {
                write!(f, "A watch has two searches for {line:?}")
            }
            Self::NoRecipients => f.write_str("A watch has no recipient"),
            Self::BadSearchUrl(line) => write!(
                f,
                "A search's URL is not an https URL on {line:?}'s own site"
            ),
            Self::EmptyTimeZone => f.write_str("A time zone is empty"),
            Self::RecipientPositionZero => {
                f.write_str("A recipient's position is 0, and positions count from 1")
            }
            Self::RecipientPositionTwice(position) => {
                write!(f, "Recipient {position} has two sends in one result")
            }
            Self::SuccessWithError(position) => {
                write!(
                    f,
                    "Recipient {position}'s send succeeded and holds an error"
                )
            }
            Self::FailingStateIncomplete => f.write_str(
                "A failing alert state needs its reason, its since day and its last-told day",
            ),
            Self::UnknownAlertReason => f.write_str(
                "A failing alert state's reason is neither a D9 reason's name nor no_check",
            ),
            Self::FailingStateDaysBackwards => f.write_str(
                "A failing alert state's since day, last-told day and last day run backwards",
            ),
            Self::HealthyStateHoldsFailure => f.write_str(
                "An alert state that is not failing holds no reason, since day or last-told day",
            ),
        }
    }
}

impl std::error::Error for RecordError {}
