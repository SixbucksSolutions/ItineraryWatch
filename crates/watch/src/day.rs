//! A watch's day: its claim, and the result the notifier records on it (D96).

use history::UtcSeconds;
use sailing::Date;
use serde::{Deserialize, Serialize};

use crate::{RecordError, WatchId};

/// What the notifier decided for a watch on a UTC day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// A summary was made, and sent or tried for each recipient, and **at least one send
    /// worked**.
    Sent,
    /// A summary was made and tried for each recipient, and **no send worked**, so nothing reached
    /// anyone (D103, D104). Written from E0.7-T03-S02; a day recorded before it as `sent` with
    /// every send failed still reads as `sent`.
    SendFailed,
    /// Nothing changed and every search was checked: nothing was sent (D7).
    Quiet,
    /// Nothing changed, and some search could not be checked: nothing was sent, since a failure
    /// alone MUST NOT email a user (D9).
    FailuresOnly,
}

/// One send of a day's summary, to the recipient at a position in the watch's list.
///
/// **It never holds an address** (D92): a recipient is named by its position, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SendResult {
    recipient: u32,
    ok: bool,
    error: Option<String>,
}

impl SendResult {
    /// A send that worked, to the recipient at `recipient`, counted from 1.
    #[must_use]
    pub const fn succeeded(recipient: u32) -> Self {
        Self {
            recipient,
            ok: true,
            error: None,
        }
    }

    /// A send that failed, with SES's error text, which MUST be a sentence without a body or a
    /// secret. **Any token of `error` with an `@` is replaced** with `<address>`
    /// ([`hide_addresses`](crate::hide_addresses)), since SES's errors can quote the address.
    #[must_use]
    pub fn failed(recipient: u32, error: &str) -> Self {
        Self {
            recipient,
            ok: false,
            error: Some(crate::hide_addresses(error)),
        }
    }

    /// The recipient's position in the watch's list, counted from 1.
    #[must_use]
    pub const fn recipient(&self) -> u32 {
        self.recipient
    }

    /// Whether the send worked.
    #[must_use]
    pub const fn ok(&self) -> bool {
        self.ok
    }

    /// SES's error text, where the send failed.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

/// What the notifier did on a watch's day: the outcome, the subject of the email where one was
/// made, and each send by recipient position. **It never holds an address** (D92).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "DayResultWire")]
pub struct DayResult {
    outcome: Outcome,
    subject: Option<String>,
    sends: Vec<SendResult>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DayResultWire {
    outcome: Outcome,
    subject: Option<String>,
    sends: Vec<SendResult>,
}

impl DayResult {
    /// The result, checked.
    ///
    /// # Errors
    ///
    /// A [`RecordError`] when a send's position is 0 or is named twice, or a send that worked
    /// holds an error.
    pub fn new(
        outcome: Outcome,
        subject: Option<String>,
        sends: Vec<SendResult>,
    ) -> Result<Self, RecordError> {
        for (at, send) in sends.iter().enumerate() {
            if send.recipient == 0 {
                return Err(RecordError::RecipientPositionZero);
            }
            if send.ok && send.error.is_some() {
                return Err(RecordError::SuccessWithError(send.recipient));
            }
            if sends[..at]
                .iter()
                .any(|other| other.recipient == send.recipient)
            {
                return Err(RecordError::RecipientPositionTwice(send.recipient));
            }
        }
        Ok(Self {
            outcome,
            subject,
            sends,
        })
    }

    /// What was decided.
    #[must_use]
    pub const fn outcome(&self) -> Outcome {
        self.outcome
    }

    /// The email's subject, where one was made.
    #[must_use]
    pub fn subject(&self) -> Option<&str> {
        self.subject.as_deref()
    }

    /// Each send, by recipient position.
    #[must_use]
    pub fn sends(&self) -> &[SendResult] {
        &self.sends
    }
}

impl TryFrom<DayResultWire> for DayResult {
    type Error = RecordError;

    fn try_from(wire: DayResultWire) -> Result<Self, Self::Error> {
        Self::new(wire.outcome, wire.subject, wire.sends)
    }
}

/// A watch's day as stored: who claimed it, when, and the result once recorded.
///
/// A record with no `result` is a claim whose notifier stopped before it recorded one: **it is
/// reported, and never sent again by itself** (D96).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DayRecord {
    /// The watch.
    pub watch: WatchId,
    /// The UTC day.
    pub day: Date,
    /// When the day was claimed.
    pub claimed_at: UtcSeconds,
    /// What the notifier did, once it recorded it.
    pub result: Option<DayResult>,
}

/// What [`WatchStore::claim_day`](crate::WatchStore::claim_day) found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    /// The day was free, and is now this caller's.
    Claimed,
    /// The day was already claimed: the stored record, with its result if one was recorded.
    AlreadyClaimed(DayRecord),
}

/// What [`WatchStore::record_result`](crate::WatchStore::record_result) did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultWrite {
    /// The result was written on the day's claim.
    Written,
    /// The day has no claim, and nothing was written.
    NoClaim,
    /// The day's claim already holds a result, which is unchanged.
    AlreadyRecorded,
}

/// The admins' UTC day as stored, at the owner's key `OWNER`, `DAY#<YYYY-MM-DD>` (E0.9-T02-S02,
/// D147): when the notifier claimed it and, once recorded, what it did with the day's alert emails
/// (`docs/history-table.md`, "The admins' day").
///
/// It is a watch's day without the watch, and **holds no address** (D92): each send is an admin's
/// position, counted from 1 in the order of the admins' user ids; a day recorded before
/// E0.9-T02-S02 holds at most one, recipient 1, the owner. A record with no `result` is reported,
/// and never sent again by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct OwnerDayRecord {
    /// The UTC day.
    pub day: Date,
    /// When the day was claimed.
    pub claimed_at: UtcSeconds,
    /// What the notifier did, once it recorded it: [`Outcome::Sent`] with a send for each admin, at
    /// least one of which worked; [`Outcome::SendFailed`] with a send for each admin, none of which
    /// worked (E0.7-T03-S02, D103, D113); or [`Outcome::Quiet`] with none. A record written before
    /// E0.7-T03-S02 holds `sent` for a send that failed too.
    pub result: Option<DayResult>,
}

/// What [`WatchStore::claim_owner_day`](crate::WatchStore::claim_owner_day) found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnerClaim {
    /// The day was free, and is now this caller's.
    Claimed,
    /// The day was already claimed: the stored record, with its result if one was recorded.
    AlreadyClaimed(OwnerDayRecord),
}
