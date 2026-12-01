//! `canonical_search`, and a URL that is not a search.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

use norwegian::NorwegianAdapter;
use sailing::{Adapter, ReadError};

use crate::common::{Fake, TERRY_CANONICAL, TERRY_URL};

/// URLs the reader refuses, each for its own reason.
const NOT_SEARCHES: [&str; 6] = [
    "https://example.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14",
    "https://www.ncl.com/cruises?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=3",
    "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15&cabin=INSIDE",
    "not a url",
];

#[test]
fn the_canonical_search_is_the_crates_own() {
    let canonical = NorwegianAdapter
        .canonical_search(TERRY_URL)
        .expect("Terry's search is a search");
    assert_eq!(canonical, TERRY_CANONICAL, "The canonical form");
    assert_eq!(
        canonical,
        norwegian::canonical_search(TERRY_URL).expect("A search"),
        "The same as the crate's canonical_search"
    );
}

#[test]
fn a_url_that_is_not_a_search_is_refused_with_the_crates_sentence() {
    for url in NOT_SEARCHES {
        let sentence = norwegian::canonical_search(url)
            .expect_err("The crate refuses the URL")
            .to_string();
        assert_eq!(
            NorwegianAdapter.canonical_search(url),
            Err(ReadError::NotASearch(sentence)),
            "{url}"
        );
    }
}

#[test]
fn a_url_that_is_not_a_search_is_not_read_and_nothing_is_fetched() {
    for url in NOT_SEARCHES {
        let fake = Fake::new();
        let read = fake.read_url(url);
        assert!(
            matches!(&read.result, Err(ReadError::NotASearch(sentence)) if sentence.starts_with(|first: char| first.is_uppercase())),
            "A sentence that is not a failed read: {url}: {:?}",
            read.result
        );
        assert_eq!(fake.count(), 0, "No request: {url}");
        assert!(read.responses.is_empty(), "No response: {url}");
        assert_eq!(read.dropped_outside_months, 0, "Nothing dropped: {url}");
        assert!(
            matches!(
                NorwegianAdapter.read(url, &fake),
                Err(ReadError::NotASearch(_))
            ),
            "The trait's read refuses it too: {url}"
        );
        assert_eq!(fake.count(), 0, "Still no request: {url}");
    }
}
