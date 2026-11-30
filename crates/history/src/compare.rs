//! The comparison (D11, D66): pure, with no I/O and no clock.

use std::collections::BTreeMap;

use sailing::SailingKey;

use crate::{Check, SearchId, SearchState, Version, Write};

/// Compares one check of a search with what is stored, and returns the writes that record it, in
/// the order they MUST be applied, the check last.
///
/// `latest` holds the latest stored version of each sailing the check read; a sailing with none
/// yet is absent. `check.day` MUST be later than `state.last_success`;
/// [`record_check`](crate::record_check) refuses any other.
///
/// The crate's documentation says what each write is for and why their order and keys make a
/// check cut off halfway safe to finish.
#[must_use]
pub fn compare(
    search: &SearchId,
    state: &SearchState,
    latest: &BTreeMap<SailingKey, Version>,
    check: &Check,
) -> Vec<Write> {
    let _ = (search, state, latest, check);
    todo!()
}
