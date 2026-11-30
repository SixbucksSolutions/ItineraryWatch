//! The history Lambda function's logic (E0.4-T03-S02): each configured search's history, read
//! from the data table, and nothing written.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The searches and the table MUST come from the same configuration as the checker's**,
//!   `ITINERARYWATCH_SEARCHES` and `ITINERARYWATCH_TABLE`, read and checked by
//!   [`checker_lambda::config_from`], and set by the application stack from the same
//!   `checkerSearches` context. **The invocation's payload MUST be ignored.** A missing or
//!   malformed configuration refuses the invocation before any read.
//! - **It MUST only read**: [`history_view::history_of`], whose reads over `store::DynamoStore` are
//!   each a `Query`. Its role MAY call `dynamodb:Query` on the data table and nothing else.
//! - **It makes no request to a cruise line**, and reads no clock.
//!
//! The answer is `history_view`'s JSON ([`history_view::HistoryView`]), the configured searches in
//! their configured order, the same shape the rehearsal returns as its `history`.

use std::fmt;

use checker_lambda::Config;
use history::Store;
use history_view::{HistoryView, SearchToShow, history_of};

/// The searches to show, in the order configured.
#[must_use]
pub fn searches_of(config: &Config) -> Vec<SearchToShow> {
    config
        .searches
        .iter()
        .map(|search| SearchToShow {
            id: search.id.clone(),
            url: search.url.clone(),
        })
        .collect()
}

/// The history could not be read. Its text is a sentence for a person, and holds no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable(pub String);

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The history could not be read: {}", self.0)
    }
}

impl std::error::Error for Unreadable {}

/// Reads every configured search's history from `store`, on the calling thread.
///
/// # Errors
///
/// [`Unreadable`], with the store's sentence, when a read fails.
pub fn read_history<S: Store>(store: &S, config: &Config) -> Result<HistoryView, Unreadable> {
    history_of(store, &searches_of(config)).map_err(|error| Unreadable(error.to_string()))
}

#[cfg(test)]
mod tests;
