//! The day's searches and their attempts (E0.7-T01-S04, D104): every distinct search the watches
//! hold, an attempt's claim before a search is read, and whether the day's last search is done.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The day's searches are every distinct search the watches hold, by id** ([`days_searches`]),
//!   read afresh from the watches each time, with no configured limit. Each carries its id, its
//!   cruise line and its URL. A watch's URL its line's adapter refuses, and a watch's item that
//!   cannot be read, are reported beside them ([`DaysSearches::refused`],
//!   [`DaysSearches::unreadable`]), and MUST NOT stop the others.
//! - **Two watches holding one search under two URLs are one search, under its one id**, and the
//!   URL kept is the least of them in byte order: a choice that depends on no watch's id or order,
//!   and that changes only when that URL leaves every watch. Either URL reads the same search, since
//!   the adapter reads them as one (`docs/history-table.md`), and the id, and so the history, is
//!   the same whichever is kept.
//! - **A search's attempt MUST be claimed before it is read** ([`claim_attempt`]), once a UTC day:
//!   a claim lost is no error, and the search MUST NOT be read again that day. The check follows
//!   it, refused as before when the day is already checked, and its check item is still the commit
//!   point (D66); a failed read is recorded as a check (D9).
//! - **The day is done when every one of its searches has its check for the day stored**
//!   ([`all_checked`]), so that the notifier, which the check that finds it done invokes, follows
//!   the day's last check. An attempt does not count: it only stops a second read. Its rustdoc
//!   says why, and what two checks finishing at once do.

use history::{Attempt, AttemptClaim, AttemptStore, SearchId, Store};
use sailing::{CruiseLine, Date};
use watch::{UnreadableWatch, Watch, WatchStore};

use crate::Clock;
use crate::lines::{line_name, line_search_id};

/// One of the day's searches: its id, its cruise line and the URL it is read by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DaySearch {
    /// The search's id: [`search_id`](crate::search_id) of its adapter's canonical form.
    pub id: SearchId,
    /// The search's cruise line.
    pub cruise_line: CruiseLine,
    /// The URL it is read by: of the watches' URLs for the search, the least in byte order.
    pub url: String,
}

/// A watch's search URL that its line's adapter refuses, so that it is not among the day's
/// searches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedSearch {
    /// The watch's id, as its `Display` writes it. **A watch is named by its id, never by an
    /// address.**
    pub watch: String,
    /// The search's cruise line.
    pub cruise_line: CruiseLine,
    /// Why, as a sentence, with every word that holds an `@` hidden (D92).
    pub why: String,
}

/// The day's searches, and what the watches hold that is not one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DaysSearches {
    /// Every distinct search, in the order of its id.
    pub searches: Vec<DaySearch>,
    /// Each URL refused, in the order the watches were read and their searches stored.
    pub refused: Vec<RefusedSearch>,
    /// Each watch's item that could not be read, in the order the watches were read.
    pub unreadable: Vec<UnreadableWatch>,
}

impl DaysSearches {
    /// The search with the id `id`, if it is one of the day's.
    #[must_use]
    pub fn search(&self, id: &SearchId) -> Option<&DaySearch> {
        self.searches
            .binary_search_by(|search| search.id.cmp(id))
            .ok()
            .map(|at| &self.searches[at])
    }
}

/// Every distinct search the watches in `watches` hold, read afresh: each with its id, line and
/// URL, in the order of its id, beside each URL its line's adapter refuses and each watch's item
/// that cannot be read, neither of which stops the rest.
///
/// It reads only a watch's id and searches, each search's line and URL, so it is the same for a
/// watch of v0.6's form and an owned one.
///
/// # Errors
///
/// When the watches cannot be read at all. One unreadable item is not an error.
pub fn days_searches<W: WatchStore>(watches: &W) -> Result<DaysSearches, W::Error> {
    Ok(days_searches_of(&watches.watches()?))
}

/// The same as [`days_searches`], over watches a caller has already read, so that a route which
/// needs both the watches and their searches makes the one `Query` of `WATCHES` (E0.12-T02-S03,
/// D247).
#[must_use]
pub fn days_searches_of(watches: &[Result<Watch, UnreadableWatch>]) -> DaysSearches {
    let mut day = DaysSearches::default();
    for watch in watches {
        let watch = match watch {
            Ok(watch) => watch,
            Err(unreadable) => {
                day.unreadable.push(unreadable.clone());
                continue;
            }
        };
        for search in watch.searches() {
            let (line, url) = (search.cruise_line(), search.url());
            match line_search_id(line, url) {
                Ok(id) => match day.searches.binary_search_by(|kept| kept.id.cmp(&id)) {
                    Ok(at) => {
                        let kept = &mut day.searches[at];
                        if url < kept.url.as_str() {
                            url.clone_into(&mut kept.url);
                        }
                    }
                    Err(at) => day.searches.insert(
                        at,
                        DaySearch {
                            id,
                            cruise_line: line,
                            url: url.to_owned(),
                        },
                    ),
                },
                Err(sentence) => day.refused.push(RefusedSearch {
                    watch: watch.id().to_string(),
                    cruise_line: line,
                    why: watch::hide_addresses(&format!(
                        "It is not a search the {} adapter can read: {sentence}",
                        line_name(line)
                    )),
                }),
            }
        }
    }
    day
}

/// Claims `search`'s attempt on the UTC day `day`, at the time `clock` reads, before it is read.
/// [`AttemptClaim::AlreadyAttempted`] is no error: the day was attempted already, nothing was
/// written, and **the search MUST NOT be read**.
///
/// # Errors
///
/// When the store cannot be written or read.
pub fn claim_attempt<S: AttemptStore>(
    store: &mut S,
    search: &DaySearch,
    day: Date,
    clock: &dyn Clock,
) -> Result<AttemptClaim, S::Error> {
    store.claim_attempt(&Attempt {
        search: search.id.clone(),
        day,
        cruise_line: search.cruise_line,
        claimed_at: clock.now(),
    })
}

/// Whether every one of `searches` is done on the UTC day `day`: true only when each has **its
/// check for `day` stored**, the commit point (D66), a read or a failed read (D9). True for no
/// search at all. **An attempt does not count**: it exists only to stop a second read.
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **Why the check, not the claim:** the lines are checked in parallel, so one line's check MAY
///   finish while another's read, claimed before it, is still running. Counting claims would then
///   invoke the notifier before that read is stored, and the notifier, which decides a watch's day
///   once (D96), would count it not checked. The check item is written last, so a search whose
///   check is stored is finished, whether or not its attempt was claimed: **a check made by hand,
///   with no claim, counts.**
/// - **The caller MUST call it after its own check is stored, with the day's searches read
///   afresh** ([`days_searches`]), and the store's reads are consistent. Then of two checks
///   finishing at once, the later to read sees both checks stored, so at least one finds the day
///   done; both MAY, and both invoke the notifier, which sends nothing twice (D96).
/// - **A search whose attempt stored no check**, because the store failed or the invocation
///   stopped, keeps the day from being done: the notifier's backstop schedule decides the day,
///   and counts that search not checked.
/// - **A search added to a watch mid-day** is among the searches read afresh, so the day is not
///   done until its own check, queued when it was added, is stored. One added after the day was
///   found done makes its check find the day done again, and the notifier sends nothing twice; the
///   search's first check is its baseline (D66), and it is in the next day's summary.
///
/// It reads each search's check with one `GetItem`, and stops at the first that is not stored.
///
/// # Errors
///
/// When the store cannot be read.
pub fn all_checked<S: Store>(
    store: &S,
    day: Date,
    searches: &[DaySearch],
) -> Result<bool, S::Error> {
    for search in searches {
        if store.check(&search.id, day)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
