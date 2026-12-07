//! The history's types: a search, a check, a sailing's versions, a search's listings and changes,
//! and the writes that [`compare`](crate::compare) returns.

use std::collections::BTreeMap;
use std::fmt;

use sailing::{Date, Failure, FailureReason, Sailing, SailingKey};
use serde::{Deserialize, Serialize};

/// A search's id: opaque text, never empty, holding no `#`, so that it can sit in a table key.
///
/// T02 makes it the hash of the search's canonical form; this crate does not look inside it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SearchId(String);

impl SearchId {
    /// The id, checked.
    ///
    /// # Errors
    ///
    /// A [`SearchIdError`] when `text` is empty or holds a `#`.
    pub fn new(text: impl Into<String>) -> Result<Self, SearchIdError> {
        let text = text.into();
        if text.is_empty() {
            return Err(SearchIdError::Empty);
        }
        if text.contains('#') {
            return Err(SearchIdError::HoldsHash);
        }
        Ok(Self(text))
    }

    /// The id's text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SearchId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for SearchId {
    type Error = SearchIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<SearchId> for String {
    fn from(id: SearchId) -> Self {
        id.0
    }
}

/// Why text cannot be a [`SearchId`]. Its text is for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchIdError {
    /// The text is empty.
    Empty,
    /// The text holds a `#`, which separates a table key's parts.
    HoldsHash,
}

impl fmt::Display for SearchIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "A search's id is empty",
            Self::HoldsHash => "A search's id holds a '#'",
        })
    }
}

impl std::error::Error for SearchIdError {}

/// A UTC instant, as whole seconds since the Unix epoch. The crate never reads the clock: every
/// instant comes in as input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UtcSeconds(pub i64);

/// One check of one search, as the check routine hands it over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// The UTC day the check is for. At most one check of a search is stored for each day.
    pub day: Date,
    /// When the search was read.
    pub read_at: UtcSeconds,
    /// How many requests the adapter made.
    pub requests: u32,
    /// How long the search's read took, in whole milliseconds (E0.9-T02-S03, D147, 5), or `None`
    /// for a check stored before v0.9.
    pub elapsed_ms: Option<u64>,
    /// What the read gave.
    pub outcome: Outcome,
}

/// What one read of a search gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every sailing of the search. It MAY be empty only when the line itself said the search has
    /// no results (D9); the adapter sees to that.
    Read(Vec<Sailing>),
    /// The read failed, with its D9 reason and detail.
    Failed(Failure),
}

/// One stored version of a sailing's record (D10), numbered from 1. A sailing has one history,
/// shared by every search that lists it (D11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// The version's number: 1 for the first record read, one more for each record that differs
    /// from the one before.
    pub number: u32,
    /// The record, in the `sailing` crate's JSON.
    pub sailing: Sailing,
    /// When a check first read this record.
    pub first_read: UtcSeconds,
    /// When a check last read this record.
    pub last_read: UtcSeconds,
}

/// A span of UTC days a search listed a sailing, first to last, inclusive. The days between are
/// those of checks that listed it, or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    /// The first day of the span.
    pub first: Date,
    /// The last day of the span.
    pub last: Date,
}

/// A search's listing of one sailing (the `LISTED#` item): which version it last saw, and the
/// spans of days it was listed, so that a sailing removed and listed again keeps both (D6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    /// The sailing.
    pub key: SailingKey,
    /// The version this search last saw. A change is judged against it (D66).
    pub version_seen: u32,
    /// Every span the search listed the sailing, oldest first, never empty. The last is open, and
    /// ends on the last successful check's day, while [`Listing::listed`] is true.
    pub spans: Vec<Span>,
    /// Whether the search's last successful check listed the sailing.
    pub listed: bool,
    /// The change this listing's last write reported, if it reported one. Until the check that
    /// wrote it is stored, it is pending, and the next check finishes it (the crate's
    /// "A check cut off halfway").
    pub last_change: Option<Change>,
}

impl Listing {
    /// The first day the search listed the sailing.
    #[must_use]
    pub fn first_listed(&self) -> Option<Date> {
        self.spans.first().map(|span| span.first)
    }

    /// The last day the search listed the sailing.
    #[must_use]
    pub fn last_listed(&self) -> Option<Date> {
        self.spans.last().map(|span| span.last)
    }
}

/// What kind of change a search reports for a sailing (D6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    /// The search lists a sailing it did not list at its last successful check.
    New,
    /// The search still lists the sailing, and its record differs from the version it last saw.
    Changed,
    /// The search no longer lists a sailing it listed at its last successful check.
    Removed,
}

/// One change, reported for one search on one UTC day (the `CHANGE#` item).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// The UTC day of the check that reports it.
    pub day: Date,
    /// The sailing.
    pub key: SailingKey,
    /// What changed.
    pub kind: ChangeKind,
    /// The version the search saw before: `None` for [`ChangeKind::New`].
    pub before: Option<u32>,
    /// The version the search sees now: `None` for [`ChangeKind::Removed`].
    pub after: Option<u32>,
}

/// The stored check (the `CHECK#` item): the outcome without the sailings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckRecord {
    /// The UTC day the check is for.
    pub day: Date,
    /// When the search was read.
    pub read_at: UtcSeconds,
    /// How many requests the adapter made.
    pub requests: u32,
    /// How long the search's read took, in whole milliseconds (E0.9-T02-S03, D147, 5). **It is
    /// left out of the stored item when `None`, and an item without it reads as `None`**, so that
    /// every reader still reads a check stored before v0.9. **A value present that is not a whole
    /// number from 0 up, `NULL` included, makes the check unreadable**, as any malformed field does.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_elapsed_ms"
    )]
    pub elapsed_ms: Option<u64>,
    /// What the read gave.
    pub result: CheckResult,
}

/// Reads a check's `elapsedMs` when it is present: a whole number from 0 up, and nothing else,
/// not even `null` (an absent field is [`None`], by the field's `default`).
fn present_elapsed_ms<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    u64::deserialize(deserializer).map(Some)
}

/// What a stored check's read gave. On the wire it is tagged by `outcome`: `"read"` with
/// `sailings`, or `"failed"` with D9's `reason` and `detail`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum CheckResult {
    /// The search was read.
    Read {
        /// How many sailings it listed.
        sailings: u32,
    },
    /// The read failed (D9), and nothing but the check was stored.
    Failed(#[serde(with = "failure_wire")] Failure),
}

/// The JSON of a [`Failure`]: its `reason` and `detail`.
mod failure_wire {
    use sailing::{Failure, FailureReason};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// A [`Failure`] as it is written and read.
    #[derive(Serialize, Deserialize)]
    struct Wire {
        reason: FailureReason,
        detail: String,
    }

    pub(super) fn serialize<S: Serializer>(
        failure: &Failure,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        Wire {
            reason: failure.reason,
            detail: failure.detail.clone(),
        }
        .serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Failure, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        Ok(Failure {
            reason: wire.reason,
            detail: wire.detail,
        })
    }
}

impl CheckResult {
    /// The failure's reason, or `None` for a read.
    #[must_use]
    pub const fn failure_reason(&self) -> Option<FailureReason> {
        match self {
            Self::Read { .. } => None,
            Self::Failed(failure) => Some(failure.reason),
        }
    }
}

/// What [`compare`](crate::compare) needs to know about one search before a check, as stored.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchState {
    /// The UTC day of the search's last successful check, or `None` before its baseline.
    pub last_success: Option<Date>,
    /// The search's listings, by sailing, as stored: a check cut off halfway MAY have written some.
    pub listings: BTreeMap<SailingKey, Listing>,
}

impl SearchState {
    /// Whether any check of the search has succeeded, so that its baseline is set.
    #[must_use]
    pub const fn baselined(&self) -> bool {
        self.last_success.is_some()
    }
}

/// One write, in the order [`compare`](crate::compare) returns them. The check is always last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    /// A new version, or the latest one with its `last_read` moved (the `V#` item).
    Version(Version),
    /// Deletes a change a check cut off halfway wrote, which this check reports in its place or
    /// finds was no change after all. Deleting a change that is not there is no error.
    RetractChange {
        /// The day the change was written under.
        day: Date,
        /// The sailing.
        key: SailingKey,
    },
    /// A search's listing of a sailing, put whole (the `LISTED#` item).
    Listing(Listing),
    /// Deletes a listing that only a check cut off halfway wrote, for a sailing the search has
    /// never listed at a stored check and does not list now. Deleting one that is not there is no
    /// error.
    RetractListing(SailingKey),
    /// A change, put whole (the `CHANGE#` item).
    Change(Change),
    /// The check (the `CHECK#` item), written only if none exists for its day: the commit point.
    Check(CheckRecord),
}

#[cfg(test)]
mod tests {
    use sailing::{Date, Failure, FailureReason};
    use serde_json::json;

    use super::{CheckRecord, CheckResult, SearchId, SearchIdError, UtcSeconds};

    #[test]
    fn a_check_is_written_tagged_by_its_outcome() {
        let day = Date::new(2026, 12, 1).expect("A real date");
        let failed = CheckRecord {
            day,
            read_at: UtcSeconds(1_796_000_000),
            requests: 2,
            elapsed_ms: None,
            result: CheckResult::Failed(Failure {
                reason: FailureReason::OtherMarket,
                detail: "The site answered for another market".to_owned(),
            }),
        };
        let written = serde_json::to_value(&failed).expect("A check serialises");
        assert_eq!(
            written,
            json!({
                "day": "2026-12-01", "readAt": 1_796_000_000, "requests": 2,
                "result": { "outcome": "failed", "reason": "other_market",
                            "detail": "The site answered for another market" },
            })
        );
        let read: CheckRecord = serde_json::from_value(written).expect("It reads back");
        assert_eq!(read, failed);
        let ok = CheckResult::Read { sailings: 3 };
        let written = serde_json::to_value(&ok).expect("A result serialises");
        assert_eq!(written, json!({ "outcome": "read", "sailings": 3 }));
        assert_eq!(
            serde_json::from_value::<CheckResult>(written).expect("It reads back"),
            ok
        );
    }

    #[test]
    fn a_checks_time_is_written_when_known_and_read_as_optional() {
        let day = Date::new(2026, 12, 1).expect("A real date");
        let mut check = CheckRecord {
            day,
            read_at: UtcSeconds(1_796_000_000),
            requests: 2,
            elapsed_ms: Some(1_234),
            result: CheckResult::Read { sailings: 3 },
        };
        let written = serde_json::to_value(&check).expect("A check serialises");
        assert_eq!(written["elapsedMs"], json!(1_234));
        assert_eq!(
            serde_json::from_value::<CheckRecord>(written).expect("It reads back"),
            check
        );
        check.elapsed_ms = None;
        let written = serde_json::to_value(&check).expect("A check serialises");
        assert!(written.get("elapsedMs").is_none(), "{written}");
        assert_eq!(
            serde_json::from_value::<CheckRecord>(written).expect("An older check reads"),
            check
        );
    }

    #[test]
    fn a_checks_time_that_is_not_a_whole_number_makes_it_unreadable() {
        for bad in [json!(-1), json!(1.5), json!("12"), json!(null), json!(true)] {
            let item = json!({
                "day": "2026-12-01", "readAt": 1, "requests": 1, "elapsedMs": bad,
                "result": { "outcome": "read", "sailings": 0 },
            });
            assert!(
                serde_json::from_value::<CheckRecord>(item).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_search_id_is_not_empty_and_holds_no_hash() {
        assert_eq!(SearchId::new(""), Err(SearchIdError::Empty));
        assert_eq!(SearchId::new("a#b"), Err(SearchIdError::HoldsHash));
        assert!(serde_json::from_value::<SearchId>(json!("a#b")).is_err());
        assert_eq!(SearchId::new("abc").expect("A real id").as_str(), "abc");
    }
}
