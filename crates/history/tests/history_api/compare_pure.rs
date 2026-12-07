//! The pure comparison, `compare`, called directly: its writes, their order, and the check last.

use std::collections::BTreeMap;

use history::{
    Change, ChangeKind, Check, CheckRecord, CheckResult, CompareError, Listing, SearchState,
    Version, Write, compare,
};
use sailing::SailingKey;

use crate::common::{
    change, day, failed, later_in_oranjestad, read, search, span, ten_am, unreachable_failure, w,
    x, y, z,
};

fn version(number: u32, sailing: sailing::Sailing, first: u8, last: u8) -> Version {
    Version {
        number,
        sailing,
        first_read: ten_am(first),
        last_read: ten_am(last),
    }
}

fn listed(sailing: &sailing::Sailing, version_seen: u32, first: u8, last: u8) -> Listing {
    Listing {
        key: sailing.key(),
        version_seen,
        spans: vec![span(first, last)],
        listed: true,
        last_change: None,
    }
}

/// A state after one successful check, on day 1, listing each sailing at version 1.
fn state_after_day_one(sailings: &[sailing::Sailing]) -> SearchState {
    SearchState {
        last_success: Some(day(1)),
        listings: sailings
            .iter()
            .map(|s| (s.key(), listed(s, 1, 1, 1)))
            .collect(),
    }
}

fn latest_of(versions: Vec<Version>) -> BTreeMap<SailingKey, Version> {
    versions.into_iter().map(|v| (v.sailing.key(), v)).collect()
}

fn changes_in(writes: &[Write]) -> Vec<Change> {
    writes
        .iter()
        .filter_map(|write| match write {
            Write::Change(change) => Some(change.clone()),
            _ => None,
        })
        .collect()
}

fn versions_in(writes: &[Write]) -> Vec<Version> {
    writes
        .iter()
        .filter_map(|write| match write {
            Write::Version(version) => Some(version.clone()),
            _ => None,
        })
        .collect()
}

fn listings_in(writes: &[Write]) -> Vec<Listing> {
    writes
        .iter()
        .filter_map(|write| match write {
            Write::Listing(listing) => Some(listing.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_baseline_writes_versions_and_listings_and_no_change() {
    let writes = compare(
        &search("s"),
        &SearchState::default(),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &read(1, vec![x(), y()]),
    )
    .expect("Compared");

    assert_eq!(changes_in(&writes), Vec::new());
    let mut expected_versions = vec![version(1, x(), 1, 1), version(1, y(), 1, 1)];
    expected_versions.sort_by_key(|v| v.sailing.key());
    assert_eq!(versions_in(&writes), expected_versions);
    let mut expected_listings = vec![listed(&x(), 1, 1, 1), listed(&y(), 1, 1, 1)];
    expected_listings.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(listings_in(&writes), expected_listings);
    assert_eq!(
        writes.last(),
        Some(&Write::Check(CheckRecord {
            day: day(1),
            read_at: ten_am(1),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 2 },
        }))
    );
}

#[test]
fn a_failed_check_is_its_check_record_alone() {
    let writes = compare(
        &search("s"),
        &state_after_day_one(&[x()]),
        &BTreeMap::new(),
        &BTreeMap::new(),
        &failed(2),
    )
    .expect("Compared");

    assert_eq!(
        writes,
        vec![Write::Check(CheckRecord {
            day: day(2),
            read_at: ten_am(2),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Failed(unreachable_failure()),
        })]
    );
}

#[test]
fn the_check_is_the_only_check_and_the_last_write() {
    let state = state_after_day_one(&[x(), y(), z()]);
    let latest = latest_of(vec![
        version(1, x(), 1, 1),
        version(1, y(), 1, 1),
        version(1, z(), 1, 1),
    ]);
    let check: Check = read(2, vec![later_in_oranjestad(x()), z(), w()]);

    let writes =
        compare(&search("s"), &state, &latest, &BTreeMap::new(), &check).expect("Compared");

    let checks: Vec<usize> = writes
        .iter()
        .enumerate()
        .filter(|(_, write)| matches!(write, Write::Check(_)))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(checks, vec![writes.len() - 1]);
    assert!(writes.len() > 1);
}

#[test]
fn compare_is_pure_the_same_input_gives_the_same_writes() {
    let state = state_after_day_one(&[x(), y()]);
    let latest = latest_of(vec![version(1, x(), 1, 1), version(1, y(), 1, 1)]);
    let check = read(2, vec![later_in_oranjestad(x())]);

    assert_eq!(
        compare(&search("s"), &state, &latest, &BTreeMap::new(), &check),
        compare(&search("s"), &state, &latest, &BTreeMap::new(), &check)
    );
}

#[test]
fn the_same_record_moves_only_the_latest_versions_last_read() {
    let state = state_after_day_one(&[x()]);
    let latest = latest_of(vec![version(1, x(), 1, 1)]);

    let writes = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::new(),
        &read(3, vec![x()]),
    )
    .expect("Compared");

    assert_eq!(versions_in(&writes), vec![version(1, x(), 1, 3)]);
    assert_eq!(changes_in(&writes), Vec::new());
}

#[test]
fn a_record_that_differs_from_the_latest_is_a_new_version_one_higher() {
    let state = state_after_day_one(&[x()]);
    let latest = latest_of(vec![version(1, x(), 1, 1)]);
    let changed = later_in_oranjestad(x());

    let writes = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::new(),
        &read(3, vec![changed.clone()]),
    )
    .expect("Compared");

    assert_eq!(versions_in(&writes), vec![version(2, changed, 3, 3)]);
    assert_eq!(
        changes_in(&writes),
        vec![change(3, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
}

#[test]
fn a_change_is_judged_against_the_version_the_search_saw_not_the_latest() {
    // Another search already stored version 2, and this one last saw version 1.
    let changed = later_in_oranjestad(x());
    let state = state_after_day_one(&[x()]);
    let latest = latest_of(vec![version(2, changed.clone(), 2, 2)]);

    let writes = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::from([(x().key(), version(1, x(), 1, 1))]),
        &read(3, vec![changed.clone()]),
    )
    .expect("Compared");

    assert_eq!(versions_in(&writes), vec![version(2, changed, 2, 3)]);
    assert_eq!(
        changes_in(&writes),
        vec![change(3, &x(), ChangeKind::Changed, Some(1), Some(2))]
    );
    let new_listings = listings_in(&writes);
    assert_eq!(new_listings.len(), 1);
    assert_eq!(new_listings[0].version_seen, 2);
    assert_eq!(new_listings[0].spans, vec![span(1, 3)]);
}

#[test]
fn a_sailing_the_search_no_longer_reads_is_removed_without_a_version() {
    let state = state_after_day_one(&[x(), y()]);
    let latest = latest_of(vec![version(1, y(), 1, 1)]);

    let writes = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::new(),
        &read(2, vec![y()]),
    )
    .expect("Compared");

    assert_eq!(
        changes_in(&writes),
        vec![change(2, &x(), ChangeKind::Removed, Some(1), None)]
    );
    assert_eq!(versions_in(&writes).len(), 1);
    let removed: Vec<Listing> = listings_in(&writes)
        .into_iter()
        .filter(|l| l.key == x().key())
        .collect();
    assert_eq!(removed.len(), 1);
    assert!(!removed[0].listed);
    assert_eq!(removed[0].spans, vec![span(1, 1)]);
}

#[test]
fn a_sailing_with_an_unlisted_listing_that_is_read_again_is_new() {
    let mut gone = listed(&x(), 1, 1, 1);
    gone.listed = false;
    let state = SearchState {
        last_success: Some(day(2)),
        listings: BTreeMap::from([(x().key(), gone)]),
    };
    let latest = latest_of(vec![version(1, x(), 1, 1)]);

    let writes = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::new(),
        &read(3, vec![x()]),
    )
    .expect("Compared");

    assert_eq!(
        changes_in(&writes),
        vec![change(3, &x(), ChangeKind::New, None, Some(1))]
    );
    let new_listings = listings_in(&writes);
    assert_eq!(new_listings.len(), 1);
    assert!(new_listings[0].listed);
    assert_eq!(new_listings[0].spans, vec![span(1, 1), span(3, 3)]);
}

#[test]
fn no_change_is_reported_before_a_baseline_even_for_a_sailing_with_versions() {
    // Another search stored version 1 and 2 of the sailing; this search has never succeeded.
    let latest = latest_of(vec![version(2, later_in_oranjestad(x()), 2, 2)]);

    let writes = compare(
        &search("s"),
        &SearchState::default(),
        &latest,
        &BTreeMap::new(),
        &read(3, vec![later_in_oranjestad(x())]),
    )
    .expect("Compared");

    assert_eq!(changes_in(&writes), Vec::new());
    assert_eq!(listings_in(&writes)[0].version_seen, 2);
}

#[test]
fn a_seen_version_that_is_not_the_latest_and_not_given_is_an_error_not_a_guess() {
    // The search saw version 1; the latest is version 2, and version 1's record is not given.
    let changed = later_in_oranjestad(x());
    let state = state_after_day_one(&[x()]);
    let latest = latest_of(vec![version(2, changed.clone(), 2, 2)]);

    let compared = compare(
        &search("s"),
        &state,
        &latest,
        &BTreeMap::new(),
        &read(3, vec![changed]),
    );

    assert_eq!(
        compared,
        Err(CompareError::SeenVersionMissing {
            key: x().key(),
            number: 1,
        })
    );
}
