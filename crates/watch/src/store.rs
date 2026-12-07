//! The store the watches are kept in.

use history::{SearchId, UtcSeconds};
use sailing::Date;

use crate::{
    AlertState, Claim, DayResult, OwnerClaim, ResultWrite, UnreadableWatch, Watch, WatchId,
};

/// Where the watches, the days' claims and the searches' alert states are kept: the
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
/// - **The admins' day is claimed and recorded as a watch's is** ([`WatchStore::claim_owner_day`],
///   [`WatchStore::record_owner_result`]), with the same conditional writes, so that the admins'
///   alert emails go at most once a UTC day. **It keeps the owner's names and key**, `OWNER`,
///   `DAY#<YYYY-MM-DD>`, so that the days recorded before E0.9-T02-S02 keep their meaning
///   (D147); the owner's own item is no longer read.
/// - **Each watch's item is read on its own** ([`WatchStore::watches`]): an item that is not a
///   valid watch is an [`UnreadableWatch`] in its place, never an error of the whole read (D99).
/// - **No method returns, and no error holds, an email address in text** (D92).
pub trait WatchStore {
    /// Why a read or a write failed.
    type Error: std::error::Error;

    /// Every watch's item, in the order of its id as stored, each read on its own: a [`Watch`], or
    /// an [`UnreadableWatch`] for an item that is not a valid one, so that one malformed item
    /// never hides the others (D99).
    ///
    /// # Errors
    ///
    /// When the store cannot be read at all.
    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, Self::Error>;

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

    /// Claims the admins' UTC `day` at `claimed_at`, if it is not claimed: the one write that lets
    /// a notifier send the day's alert emails. [`OwnerClaim::AlreadyClaimed`] carries the stored
    /// record and writes nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written or read.
    fn claim_owner_day(
        &mut self,
        day: Date,
        claimed_at: UtcSeconds,
    ) -> Result<OwnerClaim, Self::Error>;

    /// Writes `result` on the admins' claim for `day`, only if the claim exists and holds no
    /// result: [`ResultWrite::NoClaim`] or [`ResultWrite::AlreadyRecorded`] write nothing.
    ///
    /// # Errors
    ///
    /// When the store cannot be written or read.
    fn record_owner_result(
        &mut self,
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
