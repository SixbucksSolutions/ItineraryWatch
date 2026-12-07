//! The watches and what the notifier keeps about them (E0.6-T01-S03; D2, D9, D92, D96): a watch,
//! a watch's claimed day and its result, the admins' day, and each search's alert state, with the
//! [`WatchStore`] they are kept in and an in-memory [`MemoryWatchStore`].
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate makes no request, uses no AWS SDK and reads no clock: every day and instant comes in
//! as input. `store::DynamoStore` is the table's [`WatchStore`]; `docs/history-table.md` lays
//! its items out.
//!
//! # The design calls
//!
//! - **A v0.6 watch is an item Terry puts himself** (D96), so every record is checked on
//!   read as on build: a [`Watch`] has a non-empty title, one [`Search`] for a cruise line at
//!   most and at least one, and (a v0.6 watch) at least one [`Recipient`]; a search's URL is `https` on its
//!   line's own site; a [`WatchId`] is 1 to 64 of `a` to `z`, `0` to `9` and `-`, **the only form
//!   any code MAY assume**. An unknown field is refused, so that a misspelt `timeZone` is never
//!   read as none.
//! - **A watch is one of two forms, and a read refuses any mix** (E0.7-T01-S03, D104): an
//!   **owned** watch has a `UUIDv4` id, an `owner` and no `recipients`, and emails its owner; a
//!   **v0.6** watch has a slug id, `recipients` and no `owner`. [`Audience`] says which, so that
//!   code cannot take one for the other. Only an owned watch is written by code
//!   ([`OwnedWatchStore`]), conditional on its owner; the notifier still reads a v0.6 watch until
//!   Terry's is moved. **The instance owner's record (`OWNER`, `META`) is gone** (E0.9-T02-S02,
//!   D147 3): the admins, from the `account` crate, are alerted in its place.
//! - **No email address reaches a log, a panic or an answer** (D92). [`EmailAddress`]'s `Debug`
//!   is `EmailAddress(..)`, it has no `Display`, and [`EmailAddress::expose`] is the one way to
//!   the text. A day's result names a recipient by its position in the watch's list, counted from
//!   1, and [`hide_addresses`] takes an address out of an error text SES gave.
//! - **A watch's day is claimed once, and decided only by the one that claimed it**
//!   ([`WatchStore::claim_day`]). The result is written once, on that claim
//!   ([`WatchStore::record_result`]). **A claim with no result is reported, never sent again by
//!   itself.** The admins' day, for the admins' alert emails, is claimed and recorded the same way
//!   ([`WatchStore::claim_owner_day`], [`WatchStore::record_owner_result`]; E0.6-T02-S01), at the
//!   owner's key, which it keeps (E0.9-T02-S02).
//! - **Each watch's item is read on its own** (E0.6-T02-S01, D99): [`WatchStore::watches`] gives
//!   an [`UnreadableWatch`] in the place of a malformed item, so that one bad item never silences
//!   the others.
//! - **A search's alert state is the one `docs/history-table.md`'s "A search's alert state"
//!   gives**, which the `alert` crate decides and this crate stores, with the same JSON
//!   ([`AlertState`]).

mod alert;
mod day;
mod error;
mod memory;
mod owned;
mod records;
mod store;

pub use alert::AlertState;
pub use day::{
    Claim, DayRecord, DayResult, Outcome, OwnerClaim, OwnerDayRecord, ResultWrite, SendResult,
};
pub use error::{EmailAddressError, RecordError, WatchIdError};
pub use memory::{MemoryWatchError, MemoryWatchStore};
pub use owned::{OwnedWatch, OwnedWatchStore, WatchWrite};
pub use records::{
    Audience, EmailAddress, Recipient, Search, UnreadableWatch, Watch, WatchId, is_uuid_v4,
    parse_uuid_v4,
};
pub use store::WatchStore;

/// `text` with each token that holds an `@` replaced by `<address>`, so that an error text that
/// quotes an email address, as SES's can, is safe to store and show (D92).
///
/// A token runs between whitespace, quotes, brackets, commas, semicolons and colons. **The full
/// stops that end a token holding an `@` are kept after `<address>`**, since they end the
/// sentence, not the address: no [`EmailAddress`] ends with one.
#[must_use]
pub fn hide_addresses(text: &str) -> String {
    fn flush(token: &mut String, hidden: &mut String) {
        if token.contains('@') {
            hidden.push_str("<address>");
            let stops = token.len() - token.trim_end_matches('.').len();
            hidden.push_str(&".".repeat(stops));
        } else {
            hidden.push_str(token);
        }
        token.clear();
    }
    let mut hidden = String::with_capacity(text.len());
    let mut token = String::new();
    for character in text.chars() {
        if character.is_whitespace() || "\"'<>()[]{},;:".contains(character) {
            flush(&mut token, &mut hidden);
            hidden.push(character);
        } else {
            token.push(character);
        }
    }
    flush(&mut token, &mut hidden);
    hidden
}
