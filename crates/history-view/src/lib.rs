//! The history as the rehearsal and the history function return it (E0.4-T03-S02): each search's
//! checks, listings and changes, and each sailing it has listed with its versions, read through the
//! `history` crate's [`Store`], so that one function builds the one JSON shape both return.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **[`history_of`] MUST only read**, and MUST read through four of [`Store`]'s methods only:
//!   [`Store::search_state`], [`Store::checks`], [`Store::changes`] and [`Store::versions`]. Over
//!   `store::DynamoStore` each is a `Query`, so a role that holds `dynamodb:Query` alone MAY run it;
//!   the crate's tests pin the methods it calls.
//! - **It MUST show the history as stored**, with nothing judged or dropped: a listing a check cut
//!   off halfway wrote is shown as it is, and the next check finishes it (the `history` crate's "A
//!   check cut off halfway").
//! - **Its JSON is machine-readable** (D67): days are `YYYY-MM-DD`, an instant is whole seconds since
//!   the epoch, UTC, and a stop's time is `HH:MM`, local to the port. A job summary formats them for
//!   a reader.
//!
//! The JSON, with each list in the store's order (checks by day, listings by sailing, changes by day
//! and then sailing, a sailing's versions by number) and the sailings in key order:
//!
//! ```json
//! {
//!   "searches": [
//!     { "searchUrl": "https://www.celebritycruises.com/cruises?search=...",
//!       "searchId": "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4",
//!       "lastSuccess": "2026-12-02",
//!       "checks": [ { "day": "2026-12-01", "readAt": 1796119200, "requests": 1,
//!                     "result": { "outcome": "read", "sailings": 6 } } ],
//!       "listings": [ { "key": { "cruiseLine": "celebrity", "ship": "Celebrity Eclipse",
//!                                "departure": "2028-01-17" },
//!                       "listed": true, "firstListed": "2026-12-01", "lastListed": "2026-12-02",
//!                       "versionSeen": 2,
//!                       "spans": [ { "first": "2026-12-01", "last": "2026-12-02" } ] } ],
//!       "changes": [ { "day": "2026-12-02", "key": { "...": "..." }, "kind": "changed",
//!                      "before": 1, "after": 2 } ] }
//!   ],
//!   "sailings": [
//!     { "key": { "...": "..." },
//!       "versions": [ { "number": 1, "sailing": { "...": "..." },
//!                       "firstRead": 1796119200, "lastRead": 1796119200 } ] }
//!   ]
//! }
//! ```

use std::collections::BTreeSet;

use history::{Change, CheckRecord, SearchId, Span, Store, Version};
use sailing::{Date, SailingKey};
use serde::Serialize;

/// A search to show: its id, and its URL as configured, which the store does not need to hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchToShow {
    /// The search's id.
    pub id: SearchId,
    /// The search URL, shown beside its history.
    pub url: String,
}

/// The history of some searches, and of every sailing they have listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HistoryView {
    /// Each search's history, in the order asked for.
    pub searches: Vec<SearchHistory>,
    /// Each sailing any of the searches has a listing of, in key order, once each.
    pub sailings: Vec<SailingHistory>,
}

/// One search's history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistory {
    /// The search URL.
    pub search_url: String,
    /// The search's id.
    pub search_id: SearchId,
    /// The day of its last successful check, or `None` before its baseline.
    pub last_success: Option<Date>,
    /// Its checks, oldest day first, failed ones included.
    pub checks: Vec<CheckRecord>,
    /// Its listings, by sailing.
    pub listings: Vec<ListingView>,
    /// Its changes, by day and then by sailing.
    pub changes: Vec<Change>,
}

/// One listing of a sailing by a search, as shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingView {
    /// The sailing.
    pub key: SailingKey,
    /// Whether the search's last successful check listed it.
    pub listed: bool,
    /// The first UTC day the search listed it (D76).
    pub first_listed: Option<Date>,
    /// The last UTC day the search listed it (D76).
    pub last_listed: Option<Date>,
    /// The version the search last saw.
    pub version_seen: u32,
    /// Every span of days it was listed, oldest first.
    pub spans: Vec<Span>,
}

/// One sailing's versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SailingHistory {
    /// The sailing.
    pub key: SailingKey,
    /// Its versions, oldest first.
    pub versions: Vec<Version>,
}

/// The history of `searches`, read from `store`: each search's state, checks and changes, then
/// the versions of every sailing any of them has a listing of, each sailing once.
///
/// # Errors
///
/// The store's error, from the first read that fails.
pub fn history_of<S: Store>(store: &S, searches: &[SearchToShow]) -> Result<HistoryView, S::Error> {
    let mut keys = BTreeSet::new();
    let mut shown = Vec::with_capacity(searches.len());
    for search in searches {
        let state = store.search_state(&search.id)?;
        let listings = state
            .listings
            .into_values()
            .map(|listing| ListingView {
                first_listed: listing.first_listed(),
                last_listed: listing.last_listed(),
                key: listing.key,
                listed: listing.listed,
                version_seen: listing.version_seen,
                spans: listing.spans,
            })
            .collect::<Vec<_>>();
        keys.extend(listings.iter().map(|listing| listing.key.clone()));
        shown.push(SearchHistory {
            search_url: search.url.clone(),
            search_id: search.id.clone(),
            last_success: state.last_success,
            checks: store.checks(&search.id)?,
            listings,
            changes: store.changes(&search.id)?,
        });
    }
    let sailings = keys
        .into_iter()
        .map(|key| {
            let versions = store.versions(&key)?;
            Ok(SailingHistory { key, versions })
        })
        .collect::<Result<Vec<_>, S::Error>>()?;
    Ok(HistoryView {
        searches: shown,
        sailings,
    })
}

#[cfg(test)]
mod tests;
