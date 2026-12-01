//! The history function's tests, over `history::MemoryStore` only: no network and no AWS.

use std::collections::BTreeMap;

use checker_lambda::{Config, Refused, SEARCHES_VARIABLE, TABLE_VARIABLE, config_from};
use history::{Check, MemoryError, MemoryStore, Outcome, UtcSeconds, record_check};
use sailing::{Date, Failure, FailureReason};

use crate::{Unreadable, read_history, searches_of};

/// Terry's search (D2), the default the stack configures.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// Terry's Norwegian search for the same trip (docs/epics/v0.5.md).
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// Another Celebrity search, with filters of its own.
const OTHER: &str = "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";

fn config(urls: &[&str]) -> Result<Config, Refused> {
    let searches = serde_json::to_string(urls).expect("JSON");
    let map: BTreeMap<&str, String> = [
        (SEARCHES_VARIABLE, searches),
        (TABLE_VARIABLE, "itinerarywatch-data".to_owned()),
    ]
    .into_iter()
    .collect();
    config_from(|name| map.get(name).cloned())
}

#[test]
fn it_shows_the_configured_searches_in_order() {
    let config = config(&[OTHER, TERRY]).expect("Configured");
    let shown = searches_of(&config);
    let urls: Vec<&str> = shown.iter().map(|search| search.url.as_str()).collect();
    assert_eq!(urls, [OTHER, TERRY]);
    assert_eq!(
        shown[1].id.as_str(),
        "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4"
    );
}

#[test]
fn it_shows_every_configured_search_norwegians_included() {
    let config = config(&[TERRY, NORWEGIAN]).expect("Both of Terry's searches");
    let shown = searches_of(&config);
    let urls: Vec<&str> = shown.iter().map(|search| search.url.as_str()).collect();
    assert_eq!(urls, [TERRY, NORWEGIAN]);
    let view = read_history(&MemoryStore::new(), &config).expect("Readable");
    assert_eq!(view.searches.len(), 2);
}

#[test]
fn it_reads_each_searchs_history_from_the_store() {
    let config = config(&[TERRY, OTHER]).expect("Configured");
    let mut store = MemoryStore::new();
    let check = Check {
        day: Date::new(2026, 12, 1).expect("A real date"),
        read_at: UtcSeconds(1_796_119_200),
        requests: 1,
        outcome: Outcome::Failed(Failure {
            reason: FailureReason::Refused,
            detail: "Akamai refused the request".to_owned(),
        }),
    };
    record_check(&mut store, &config.searches[0].id, &check).expect("Recorded");
    let view = read_history(&store, &config).expect("Readable");
    assert_eq!(view.searches.len(), 2);
    assert_eq!(view.searches[0].checks.len(), 1);
    assert_eq!(view.searches[1].checks.len(), 0);
    assert_eq!(view.sailings.len(), 0);
}

#[test]
fn a_store_that_fails_is_unreadable_with_its_sentence() {
    assert_eq!(
        Unreadable(MemoryError::CutOff.to_string()).to_string(),
        format!("The history could not be read: {}", MemoryError::CutOff)
    );
}

#[test]
fn a_bad_configuration_is_refused_before_any_read() {
    assert!(config(&[]).is_err());
    // A Norwegian URL its adapter refuses: it has no `destinations`, `dates` or `durations`.
    assert!(config(&["https://www.ncl.com/vacations"]).is_err());
    assert!(config(&["https://www.royalcaribbean.com/cruises?search=nights:7"]).is_err());
}
