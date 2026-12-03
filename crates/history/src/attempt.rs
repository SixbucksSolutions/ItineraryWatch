//! A search's attempt on a UTC day (E0.7-T01-S04, D104): claimed with a conditional write before
//! the search is read, so that a check delivered twice never reads a cruise line twice in one day.

use sailing::{CruiseLine, Date};
use serde::{Deserialize, Serialize};

use crate::{SearchId, Store, UtcSeconds};

/// One search's attempt on one UTC day, as stored (`docs/history-table.md`, "A search's attempt").
///
/// **It is claimed before the search is read, and never changed after**: the check that follows
/// it is the commit point, as before (D66), and a read that fails is still recorded as a check
/// (D9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Attempt {
    /// The search's id, as in the item's `pk`.
    pub search: SearchId,
    /// The UTC day, as in the item's `sk`.
    pub day: Date,
    /// The search's cruise line, whose site the read is made on.
    pub cruise_line: CruiseLine,
    /// When the attempt was claimed.
    pub claimed_at: UtcSeconds,
}

/// What [`AttemptStore::claim_attempt`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttemptClaim {
    /// The search's day was free, and is now this caller's to read.
    Claimed,
    /// The search's day was already attempted: the stored attempt, unchanged. **The caller MUST
    /// NOT read the search**, and this is no error.
    AlreadyAttempted(Attempt),
}

/// A history [`Store`] that also keeps each search's attempts: the in-memory
/// [`MemoryStore`](crate::MemoryStore) here, and `store::DynamoStore` over the table.
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **An attempt is claimed at most once for a search and a UTC day**:
///   [`AttemptStore::claim_attempt`] is a conditional write, and only the caller that gets
///   [`AttemptClaim::Claimed`] MAY read the search that day.
/// - **[`AttemptStore::attempt`] MUST be a strongly consistent read**, so that a claim lost reads
///   back the attempt that won it. Whether the day is done is judged by the checks alone
///   (`checker::all_checked`), never by the attempts.
/// - **No read of the history picks an attempt up**: [`Store`]'s reads are of checks, listings,
///   changes and versions only.
pub trait AttemptStore: Store {
    /// Claims `attempt`'s search for its day, if no attempt is stored for them.
    /// [`AttemptClaim::AlreadyAttempted`] carries the stored attempt and writes nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written or read.
    fn claim_attempt(&mut self, attempt: &Attempt) -> Result<AttemptClaim, Self::Error>;

    /// The search's attempt on `day`, if one is stored.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item is not a valid attempt.
    fn attempt(&self, search: &SearchId, day: Date) -> Result<Option<Attempt>, Self::Error>;
}
