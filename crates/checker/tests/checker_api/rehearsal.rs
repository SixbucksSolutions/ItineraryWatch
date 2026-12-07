//! The rehearsal, end to end: the four recorded-and-derived responses of
//! `fixtures/celebrity/rehearsal/`, each checked through `check_search` on its own UTC day, as
//! the epic's demo runs them: a baseline, one change of each kind, a failed read that adds
//! nothing, and the same results again.

use history::{ChangeKind, CheckRecord, CheckResult, Span};
use sailing::FailureReason;

use crate::common::{
    Rehearsal, ascent, by_sailing, change, day, eclipse, rehearsal_keys, sailing_in, ten_am,
};

const STEP_1: &str = "rehearsal/step-1-baseline.json";
const STEP_2: &str = "rehearsal/step-2-changed-added-removed.json";

#[test]
fn step_1_is_a_baseline_of_six_sailings_with_no_change() {
    let (rehearsal, steps) = Rehearsal::through(1);
    let checked = &steps[0];

    assert_eq!(checked.changes, Vec::new(), "A baseline reports nothing");
    assert_eq!(
        checked.record,
        CheckRecord {
            day: day(1),
            read_at: ten_am(1),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 6 },
        }
    );
    assert_eq!(rehearsal.checks(), vec![checked.record.clone()]);
    assert_eq!(rehearsal.changes(), Vec::new());
    assert_eq!(rehearsal.state().last_success, Some(day(1)));
    assert_eq!(rehearsal.state().listings.len(), 6);
    for key in [
        eclipse(17),
        eclipse(5),
        ascent(24),
        ascent(3),
        ascent(14),
        eclipse(29),
    ] {
        let versions = rehearsal.versions(&key);
        assert_eq!(versions.len(), 1, "{key:?} has one version");
        assert_eq!(versions[0].number, 1);
        assert_eq!(versions[0].sailing, sailing_in(STEP_1, &key));
        assert_eq!(versions[0].first_read, ten_am(1));
        assert_eq!(versions[0].last_read, ten_am(1));
        let listing = &rehearsal.state().listings[&key];
        assert!(listing.listed, "{key:?} is listed");
        assert_eq!(listing.version_seen, 1);
        assert_eq!(
            listing.spans,
            vec![Span {
                first: day(1),
                last: day(1)
            }]
        );
    }
}

#[test]
fn step_2_reports_one_changed_one_new_and_one_removed() {
    let (rehearsal, steps) = Rehearsal::through(2);
    let checked = &steps[1];

    let expected = vec![
        change(2, &eclipse(5), ChangeKind::Removed, Some(1), None),
        change(2, &eclipse(8), ChangeKind::New, None, Some(1)),
        change(2, &eclipse(17), ChangeKind::Changed, Some(1), Some(2)),
    ];
    assert_eq!(by_sailing(checked.changes.clone()), expected);
    assert_eq!(
        rehearsal.changes(),
        expected,
        "The store holds what was reported"
    );
    assert_eq!(
        checked.record,
        CheckRecord {
            day: day(2),
            read_at: ten_am(2),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 6 },
        }
    );
    assert_eq!(rehearsal.checks().len(), 2);
    assert_eq!(rehearsal.checks()[1], checked.record);
    assert_eq!(rehearsal.state().last_success, Some(day(2)));
}

#[test]
fn step_2_stores_the_changed_sailings_second_version_and_the_new_ones_first() {
    let (rehearsal, _) = Rehearsal::through(2);

    let changed = rehearsal.versions(&eclipse(17));
    assert_eq!(changed.len(), 2);
    assert_eq!(changed[0].sailing, sailing_in(STEP_1, &eclipse(17)));
    assert_eq!(changed[1].number, 2);
    assert_eq!(changed[1].sailing, sailing_in(STEP_2, &eclipse(17)));
    assert_ne!(changed[0].sailing, changed[1].sailing);
    assert_eq!(
        (changed[0].first_read, changed[0].last_read),
        (ten_am(1), ten_am(1))
    );
    assert_eq!(
        (changed[1].first_read, changed[1].last_read),
        (ten_am(2), ten_am(2))
    );

    let added = rehearsal.versions(&eclipse(8));
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].number, 1);
    assert_eq!(added[0].sailing, sailing_in(STEP_2, &eclipse(8)));
    assert_eq!(
        (added[0].first_read, added[0].last_read),
        (ten_am(2), ten_am(2))
    );

    // The removed sailing keeps its version, last read at step 1, and is no longer listed.
    let removed = rehearsal.versions(&eclipse(5));
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].last_read, ten_am(1));
    let state = rehearsal.state();
    assert!(!state.listings[&eclipse(5)].listed);
    assert_eq!(state.listings[&eclipse(5)].last_listed(), Some(day(1)));
    assert!(state.listings[&eclipse(8)].listed);
    assert_eq!(state.listings[&eclipse(8)].first_listed(), Some(day(2)));
    assert_eq!(state.listings[&eclipse(17)].version_seen, 2);

    // The four sailings the same in both are one version each, read again on step 2.
    for key in [ascent(24), ascent(3), ascent(14), eclipse(29)] {
        let versions = rehearsal.versions(&key);
        assert_eq!(versions.len(), 1, "{key:?} is one version");
        assert_eq!(
            (versions[0].first_read, versions[0].last_read),
            (ten_am(1), ten_am(2)),
            "{key:?} is read again, not stored again"
        );
    }
}

#[test]
fn step_3_is_a_failed_check_of_another_market_that_stores_nothing_else() {
    let (mut rehearsal, _) = Rehearsal::through(2);
    let before = rehearsal.digest();

    let checked = rehearsal.step(3);

    assert_eq!(checked.changes, Vec::new());
    assert_eq!(checked.record.day, day(3));
    assert_eq!(checked.record.read_at, ten_am(3));
    assert_eq!(checked.record.requests, 1);
    assert_eq!(
        checked.record.result.failure_reason(),
        Some(FailureReason::OtherMarket)
    );
    let after = rehearsal.digest();
    assert_eq!(after.writes, before.writes + 1, "One write: the check");
    let mut expected_checks = before.checks.clone();
    expected_checks.push(checked.record.clone());
    assert_eq!(after.checks, expected_checks);
    assert_eq!(after.changes, before.changes);
    assert_eq!(after.state, before.state, "No listing moved");
    assert_eq!(after.versions, before.versions, "No version was written");
    assert_eq!(rehearsal.state().last_success, Some(day(2)));
}

#[test]
fn step_4_reads_step_2s_results_again_and_reports_no_change() {
    let (rehearsal, steps) = Rehearsal::through(4);
    let checked = &steps[3];

    assert_eq!(checked.changes, Vec::new());
    assert_eq!(
        checked.record,
        CheckRecord {
            day: day(4),
            read_at: ten_am(4),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 6 },
        }
    );
    assert_eq!(rehearsal.changes().len(), 3, "Only step 2's three changes");
    assert!(
        rehearsal
            .changes()
            .iter()
            .all(|change| change.day == day(2))
    );
    assert_eq!(rehearsal.state().last_success, Some(day(4)));
}

#[test]
fn after_step_4_the_changed_sailing_has_two_versions_and_the_others_one() {
    let (rehearsal, _) = Rehearsal::through(4);

    for key in rehearsal_keys() {
        let expected = if key == eclipse(17) { 2 } else { 1 };
        assert_eq!(rehearsal.versions(&key).len(), expected, "{key:?}");
    }
    assert_eq!(rehearsal.versions(&eclipse(17))[1].last_read, ten_am(4));
    assert_eq!(rehearsal.versions(&eclipse(17))[1].first_read, ten_am(2));
    assert_eq!(rehearsal.versions(&eclipse(8))[0].last_read, ten_am(4));
    assert_eq!(rehearsal.versions(&eclipse(5))[0].last_read, ten_am(1));
    assert!(!rehearsal.state().listings[&eclipse(5)].listed);
    assert!(rehearsal.state().listings[&ascent(24)].listed);
}

#[test]
fn every_step_stores_the_check_it_returns() {
    let (rehearsal, steps) = Rehearsal::through(4);
    let stored = rehearsal.checks();
    assert_eq!(stored.len(), 4);
    for (number, (stored, checked)) in (1_u8..).zip(stored.iter().zip(&steps)) {
        assert_eq!(stored, &checked.record, "Step {number}");
        assert_eq!(stored.day, day(number));
        assert_eq!(stored.read_at, ten_am(number));
        assert_eq!(stored.requests, 1);
    }
    assert!(steps.iter().all(|checked| checked.search == rehearsal.id));
}
