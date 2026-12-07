//! The sailing history and its comparison (E0.4-T01-S01; D10, D11, D66): from a search's stored
//! state, the latest versions of the sailings a check read and the check's outcome, to the writes
//! that record the check, the changes it reports among them.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate makes no request, uses no AWS SDK and reads no clock: every day and instant comes in
//! as input. [`compare`] is pure; [`record_check`] runs it over a [`Store`], of which
//! [`MemoryStore`] is the in-memory one and T02's `DynamoDB` store the other. **A store's reads of
//! a search's state and of versions MUST be strongly consistent** ([`Store`] says why).
//!
//! # The design calls (docs/epics/v0.4.md)
//!
//! - **A sailing gets a new [`Version`] when its record differs from its latest version**, by the
//!   `sailing` crate's equality (D10). The same record read again only moves the latest version's
//!   `last_read`.
//! - **Change is judged per search, against the version that search last saw**
//!   ([`Listing::version_seen`]), not against the latest version alone. Two searches listing one
//!   sailing each report its change once, whichever read it first.
//! - **A sailing is changed for a search only when its record differs, by content, from the
//!   version that search last saw** (D75). A record that goes A, B, then A again is three
//!   versions, but a search that saw A and reads A reports no change, and its listing moves to the
//!   version read without one. [`record_check`] reads the seen version, where it is not the
//!   latest, for [`compare`], which never guesses: without it, it returns a [`CompareError`].
//! - **A search's first successful check is its baseline**: its sailings' versions and listings
//!   are stored, and no change is reported.
//! - **A sailing listed, then not, then listed again is [`ChangeKind::New`] again** (D6), and its
//!   listing keeps both [`Span`]s.
//! - **A failed check stores its [`CheckRecord`] and nothing else** (D9, D10). The last successful
//!   check stays the one the next is compared with.
//! - **At most one check per search per UTC day.** The check is written last, only if none exists
//!   for its day, and is the commit point.
//! - **Every sailing a read check lists has one id, a random `UUIDv4` made the first time a search
//!   lists it** (E0.8-T06-S01; D140, D143): [`record_check`] makes each one that is missing,
//!   through [`ensure_sailing_id`], before the check's other writes. [`SailingIds`] and
//!   [`SailingIdStore`] are a store's reads and writes of it, and [`sailing_by_id`] the read of a
//!   sailing by its id.
//!
//! # A check cut off halfway
//!
//! **Every write before the check MUST be safe to repeat, so that a check cut off halfway, some of
//! its writes stored and its check not, is finished by the next one, on the same UTC day or a
//! later one, without a duplicate version or change.** Three rules make it so.
//!
//! **1. A search's state is judged as of its last stored successful check, its committed state,
//! never as the half-written check left it.** [`SearchState::last_success`] is that check's day.
//! A check cut off halfway can only have done three things to a listing: extended its last span
//! past that day, opened a new span after it, or rewritten it with a [`Listing::last_change`]
//! dated after it. So [`compare`] recovers the committed listing exactly: it drops each span that
//! starts after that day and ends the last kept one on it at the latest; the sailing was listed
//! then exactly when a kept span ends on that day; and the version it had seen is the pending
//! change's `before` when there is one, the stored `version_seen` otherwise. A listing with no
//! span left was only ever written by an unfinished check, as a half-written baseline's are.
//!
//! **2. A change is the net change from the committed state to this check's read, and the listing
//! carries it.** `before` is the version the search had seen if it listed the sailing at its last
//! successful check, and `after` the version it reads now if it lists it now; a listed sailing is
//! changed only when the two records differ (D75). A listing that moves to a version with the same
//! record as the committed one, with no change, MAY be read back as committed by a later retry:
//! judging against either gives the same answer, since their records are equal. A change whose
//! listing's `last_change` is dated after `last_success` is pending: some check wrote it and was
//! cut off. Rule 1 already measures from before it, so the net change replaces it rather than
//! adding to it.
//!
//! **The sailings' ids are made before any of the writes below**, each safe to repeat: an id item,
//! once stored, is read and kept, and a lookup left by a writer cut off before its id item never
//! resolves ([`sailing_by_id`]). A sailing listed by a cut-off check that made its id keeps it.
//!
//! **3. For each sailing, in key order, the writes are: its [`Write::Version`]; a
//! [`Write::RetractChange`] of the pending change, if there is one and it is dated another day or
//! there is no net change; its [`Write::Listing`], holding the net change as its `last_change`, or
//! a [`Write::RetractListing`]; and last its [`Write::Change`]. The [`Write::Check`] follows every
//! sailing's writes.** Each is a whole put or a delete, by a key the check's facts fix:
//!
//! - **The version.** A new version's number is one more than the latest, read consistently, and
//!   it is written only when the record differs from the latest. Cut off after it, the next check
//!   finds that version latest and equal to its read, and only moves its `last_read`: never a
//!   second version for one record. Two records read on two attempts are two versions, as they
//!   are two records.
//! - **The retraction.** Cut off after it, the listing still names the pending change, so the next
//!   check retracts it again, which does nothing, and goes on.
//! - **The listing.** Cut off after it, the change may not be stored, but the listing names it as
//!   pending, dated this check's day, with the committed `before`. The next check on the same day
//!   computes the same net change, and puts it under the same key; one on a later day retracts it
//!   from this day and puts the net change under its own. Either way one change, never two, and
//!   none lost.
//! - **The change.** Its key is the search, the check's day and the sailing, so a check on the same
//!   day puts the same item again. A check on a later day retracts it, by rule 3's order, before it
//!   puts its own: **a change is stored under the day of the check that commits it**, and a day
//!   whose check was cut off keeps no change of its own.
//!
//! A failed check after a cut-off one writes only its check, which leaves `last_success` as it
//! was, so every pending write stays pending until a successful check finishes it. **A check's day
//! MUST be after the search's last successful check's**, since rule 1 dates the committed state by
//! it; [`record_check`] refuses any other.
//!
//! What a cut-off check stored that rule 1 cannot recover is kept: a version it created and its
//! `last_read` are true reads of the sailing, shared by every search, and the history MUST NOT be
//! discarded (D10). A listing's `version_seen` while the sailing is not listed is that of the last
//! read that listed it, which MAY be a cut-off check's.

mod attempt;
mod compare;
mod memory;
mod sailing_ids;
mod store;
mod types;

pub use attempt::{Attempt, AttemptClaim, AttemptStore};
pub use compare::{CompareError, check_record, compare, seen_versions_to_read};
pub use memory::{IdRace, MemoryError, MemoryStore};
pub use sailing_ids::{EnsuredId, SailingIdStore, SailingIds, ensure_sailing_id, sailing_by_id};
pub use store::{RecordError, Store, record_check};
/// A sailing's id's type, so that every store and reader of the id names the one `uuid` crate's.
pub use uuid::Uuid;

pub use types::{
    Change, ChangeKind, Check, CheckRecord, CheckResult, Listing, Outcome, SearchId, SearchIdError,
    SearchState, Span, UtcSeconds, Version, Write,
};
