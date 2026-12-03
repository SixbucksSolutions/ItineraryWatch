//! Which adapter reads a cruise line's searches, and a search URL's id through it: the one place
//! the checker function and the day's searches map a URL to its adapter and its id.

use celebrity::CelebrityAdapter;
use history::SearchId;
use norwegian::NorwegianAdapter;
use sailing::{Adapter, CruiseLine, ReadError};

use crate::search_id;

/// The adapter that reads `line`'s searches.
#[must_use]
pub fn adapter_of(line: CruiseLine) -> &'static dyn Adapter {
    match line {
        CruiseLine::Celebrity => &CelebrityAdapter,
        CruiseLine::Norwegian => &NorwegianAdapter,
    }
}

/// The line's name, for a sentence: `Celebrity` or `Norwegian`.
#[must_use]
pub const fn line_name(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "Celebrity",
        CruiseLine::Norwegian => "Norwegian",
    }
}

/// The id of the search at `url` on `line`: [`search_id`] of the canonical form that `line`'s
/// adapter gives.
///
/// # Errors
///
/// The adapter's sentence for a person, when it refuses the URL.
pub fn line_search_id(line: CruiseLine, url: &str) -> Result<SearchId, String> {
    adapter_of(line)
        .canonical_search(url)
        .map(|canonical| search_id(&canonical))
        .map_err(|error| match error {
            ReadError::NotASearch(sentence) => sentence,
            ReadError::Failed(failure) => failure.detail,
        })
}
