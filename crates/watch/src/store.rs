//! The store the watches are kept in.

use history::{SearchId, UtcSeconds};
use sailing::Date;

use crate::{AlertState, Claim, DayResult, Owner, ResultWrite, Watch, WatchId};

/// Where the watches, the owner, the days' claims and the searches' alert states are kept: the
/// in-memory [`MemoryWatchStore`](crate::MemoryWatchStore) here, and `store::DynamoStore` over
/// the table (`docs/history-table.md`).
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **Every read MUST be strongly consistent** (for `DynamoDB`, `ConsistentRead`): a second run
///   on a day MUST see the first's claim and result, and a day's decision MUST see the state the
///   day before left.
/// - **A watch's day is claimed at most once**: [`WatchStore::claim_day`] is a conditional
///   write. Only the caller that gets [`Claim::Claimed`] decides the day.
/// - **A result is written once**, only on a claim that has none ([`WatchStore::record_result`]).
/// - **No method returns, and no error holds, an email address in text** (D92).
pub trait WatchStore {
    /// Why a read or a write failed.
    type Error: std::error::Error;

    /// Every watch, in the order of its id.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or a watch's item cannot be read as one.
    fn watches(&self) -> Result<Vec<Watch>, Self::Error>;

    /// The instance's owner, if one is stored.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item cannot be read as an owner.
    fn owner(&self) -> Result<Option<Owner>, Self::Error>;

    /// Claims the watch's UTC `day` at `claimed_at`, if it is not claimed: the one write that
    /// lets a notifier decide the day. [`Claim::AlreadyClaimed`] carries the stored record and
    /// writes nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written or read.
    fn claim_day(
        &mut self,
        watch: &WatchId,
        day: Date,
        claimed_at: UtcSeconds,
    ) -> Result<Claim, Self::Error>;

    /// Writes `result` on the watch's claim for `day`, only if the claim exists and holds no
    /// result: [`ResultWrite::NoClaim`] or [`ResultWrite::AlreadyRecorded`] write nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written or read.
    fn record_result(
        &mut self,
        watch: &WatchId,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, Self::Error>;

    /// The search's alert state, if one is stored. **None is a healthy search** (`docs/history-table.md`).
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item is not a valid state.
    fn alert_state(&self, search: &SearchId) -> Result<Option<AlertState>, Self::Error>;

    /// Stores the search's alert state, whole, replacing any.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn put_alert_state(&mut self, search: &SearchId, state: &AlertState)
    -> Result<(), Self::Error>;
}
