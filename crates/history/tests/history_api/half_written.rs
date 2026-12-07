//! A check cut off halfway (some writes stored, its check not) is finished by the next check, on
//! the same UTC day or a later one, without a duplicate version and without a duplicate or lost
//! change. The check record is always the last write, and every write before it is safe to repeat.

use std::collections::BTreeMap;

use history::{
    Change, Check, MemoryError, MemoryStore, RecordError, SearchId, SearchState, Store, Version,
    Write, compare, record_check, seen_versions_to_read,
};
use sailing::{Sailing, SailingKey};

use crate::common::{
    Digest, change, changes, day, digest, failed, later_in_oranjestad, listing, read, record,
    search, span, store_after, ten_am, versions, w, x, y, z,
};
use history::ChangeKind;

/// A store before a check, the check, and the searches whose history to compare.
struct Scenario {
    name: &'static str,
    prior: MemoryStore,
    search: SearchId,
    attempt: Check,
    searches: Vec<SearchId>,
}

fn solo(name: &'static str, earlier: &[Check], attempt: Check) -> Scenario {
    let id = search("half");
    Scenario {
        name,
        prior: store_after(&id, earlier),
        search: id.clone(),
        attempt,
        searches: vec![id],
    }
}

fn scenarios() -> Vec<Scenario> {
    let mut all = vec![
        solo("a baseline", &[], read(1, vec![x(), y(), z()])),
        solo("an empty baseline", &[], read(1, Vec::new())),
        solo(
            "a new sailing",
            &[read(1, vec![x()])],
            read(2, vec![x(), y()]),
        ),
        solo(
            "a changed sailing",
            &[read(1, vec![x(), y()])],
            read(2, vec![later_in_oranjestad(x()), y()]),
        ),
        solo(
            "a removed sailing",
            &[read(1, vec![x(), y()])],
            read(2, vec![x()]),
        ),
        solo(
            "a sailing listed again",
            &[read(1, vec![x()]), read(2, Vec::new())],
            read(3, vec![x()]),
        ),
        solo(
            "a sailing listed again, changed",
            &[read(1, vec![x()]), read(2, Vec::new())],
            read(3, vec![later_in_oranjestad(x())]),
        ),
        solo(
            "new, changed and removed at once",
            &[read(1, vec![x(), y(), z()])],
            read(2, vec![later_in_oranjestad(x()), z(), w()]),
        ),
        solo(
            "the same record again",
            &[read(1, vec![x()])],
            read(2, vec![x()]),
        ),
        solo(
            "a check after a failed one",
            &[read(1, vec![x(), y()]), failed(2)],
            read(3, vec![later_in_oranjestad(x()), z()]),
        ),
        solo("a failed check", &[read(1, vec![x()])], failed(2)),
        solo(
            "every sailing removed",
            &[read(1, vec![x(), y()])],
            read(2, Vec::new()),
        ),
    ];
    let (a, b) = (search("half-a"), search("half-b"));
    let mut shared = MemoryStore::new();
    record(&mut shared, &a, &read(1, vec![x()]));
    record(&mut shared, &b, &read(1, vec![x()]));
    record(&mut shared, &a, &read(2, vec![later_in_oranjestad(x())]));
    all.push(Scenario {
        name: "a shared sailing another search already stored",
        prior: shared,
        search: b.clone(),
        attempt: read(2, vec![later_in_oranjestad(x())]),
        searches: vec![a, b],
    });
    all
}

fn digests(store: &MemoryStore, scenario: &Scenario) -> Vec<Digest> {
    scenario
        .searches
        .iter()
        .map(|id| digest(store, id))
        .collect()
}

fn without_times(digests: Vec<Digest>) -> Vec<Digest> {
    digests
        .into_iter()
        .map(Digest::without_read_times)
        .collect()
}

/// The same check read on another day: the same outcome, read at 10:00 UTC that day.
fn on_day(check: &Check, of_month: u8) -> Check {
    Check {
        day: day(of_month),
        read_at: ten_am(of_month),
        requests: check.requests,
        elapsed_ms: None,
        outcome: check.outcome.clone(),
    }
}

/// How many writes a check makes on the scenario's store, its check record included.
fn total_writes(scenario: &Scenario) -> usize {
    let mut store = scenario.prior.clone();
    let before = store.writes();
    record(&mut store, &scenario.search, &scenario.attempt);
    store.writes() - before
}

fn day_of_month(check: &Check) -> u8 {
    check.day.day()
}

/// Cuts the check off after `writes` writes and asserts it stopped there with no check stored.
fn cut_off(store: &mut MemoryStore, scenario: &Scenario, check: &Check, writes: usize) {
    store.cut_off_after(writes);
    let outcome = record_check(store, &scenario.search, check);
    assert!(
        matches!(outcome, Err(RecordError::Store(MemoryError::CutOff))),
        "{}: after {writes} writes, got {outcome:?}",
        scenario.name
    );
    store.reconnect();
    assert_eq!(
        store
            .check(&scenario.search, check.day)
            .expect("The check reads"),
        None,
        "{}: after {writes} writes, no check is stored",
        scenario.name
    );
}

#[test]
fn the_check_record_is_the_last_write_and_the_only_one_that_commits() {
    for scenario in scenarios() {
        let total = total_writes(&scenario);
        assert!(total >= 1, "{}", scenario.name);
        for writes in 0..total {
            let mut store = scenario.prior.clone();
            cut_off(&mut store, &scenario, &scenario.attempt, writes);
            assert_eq!(store.writes(), scenario.prior.writes() + writes);
        }
    }
}

/// The versions the scenario's search saw that are not the latest, read from its store (D75).
fn seen_of(
    scenario: &Scenario,
    state: &SearchState,
    latest: &BTreeMap<SailingKey, Version>,
) -> BTreeMap<SailingKey, Version> {
    seen_versions_to_read(state, latest, &scenario.attempt)
        .into_iter()
        .filter_map(|(key, number)| {
            let version = scenario
                .prior
                .version(&key, number)
                .expect("A version reads");
            version.map(|version| (key, version))
        })
        .collect()
}

#[test]
fn compare_puts_the_check_last_and_nowhere_else() {
    for scenario in scenarios() {
        let state = scenario
            .prior
            .search_state(&scenario.search)
            .expect("The state reads");
        let keys: Vec<_> = match &scenario.attempt.outcome {
            history::Outcome::Read(sailings) => sailings.iter().map(Sailing::key).collect(),
            history::Outcome::Failed(_) => Vec::new(),
        };
        let latest = scenario
            .prior
            .latest_versions(&keys)
            .expect("Versions read");
        let writes = compare(
            &scenario.search,
            &state,
            &latest,
            &seen_of(&scenario, &state, &latest),
            &scenario.attempt,
        )
        .expect("Compared");
        let last = writes.len() - 1;
        for (index, write) in writes.iter().enumerate() {
            assert_eq!(
                matches!(write, Write::Check(_)),
                index == last,
                "{}: write {index}",
                scenario.name
            );
        }
    }
}

#[test]
fn every_write_before_the_check_is_safe_to_repeat() {
    for scenario in scenarios() {
        let state = scenario
            .prior
            .search_state(&scenario.search)
            .expect("The state reads");
        let keys: Vec<_> = match &scenario.attempt.outcome {
            history::Outcome::Read(sailings) => sailings.iter().map(Sailing::key).collect(),
            history::Outcome::Failed(_) => Vec::new(),
        };
        let latest = scenario
            .prior
            .latest_versions(&keys)
            .expect("Versions read");
        let writes = compare(
            &scenario.search,
            &state,
            &latest,
            &seen_of(&scenario, &state, &latest),
            &scenario.attempt,
        )
        .expect("Compared");

        let mut once = scenario.prior.clone();
        let mut repeated = scenario.prior.clone();
        let mut each_twice = scenario.prior.clone();
        for write in &writes {
            if let Write::Check(record) = write {
                assert!(once.put_check_if_absent(&scenario.search, record).unwrap());
                assert!(
                    repeated
                        .put_check_if_absent(&scenario.search, record)
                        .unwrap()
                );
                assert!(
                    each_twice
                        .put_check_if_absent(&scenario.search, record)
                        .unwrap()
                );
            } else {
                once.put(&scenario.search, write).unwrap();
                each_twice.put(&scenario.search, write).unwrap();
                each_twice.put(&scenario.search, write).unwrap();
            }
        }
        // The whole sequence, up to the check, again.
        for write in writes.iter().filter(|w| !matches!(w, Write::Check(_))) {
            repeated.put(&scenario.search, write).unwrap();
        }
        let expected = digests(&once, &scenario);
        assert_eq!(
            digests(&repeated, &scenario),
            expected,
            "{}: sequence twice",
            scenario.name
        );
        assert_eq!(
            digests(&each_twice, &scenario),
            expected,
            "{}: each twice",
            scenario.name
        );
    }
}

#[test]
fn a_check_cut_off_anywhere_is_finished_by_the_same_check_on_the_same_day() {
    for scenario in scenarios() {
        let mut clean = scenario.prior.clone();
        let clean_changes = record(&mut clean, &scenario.search, &scenario.attempt);
        let total = total_writes(&scenario);
        for writes in 0..total {
            let mut store = scenario.prior.clone();
            cut_off(&mut store, &scenario, &scenario.attempt, writes);

            let reported = record(&mut store, &scenario.search, &scenario.attempt);

            assert_eq!(
                digests(&store, &scenario),
                digests(&clean, &scenario),
                "{}: cut off after {writes} of {total} writes",
                scenario.name
            );
            assert_eq!(
                reported, clean_changes,
                "{}: cut off after {writes} writes: no change lost or doubled",
                scenario.name
            );
        }
    }
}

#[test]
fn a_check_cut_off_twice_is_still_finished_once() {
    for scenario in scenarios() {
        let mut clean = scenario.prior.clone();
        let clean_changes = record(&mut clean, &scenario.search, &scenario.attempt);
        let total = total_writes(&scenario);
        for first in 0..total {
            for second in 0..total {
                let mut store = scenario.prior.clone();
                cut_off(&mut store, &scenario, &scenario.attempt, first);
                // The second cut MAY come after the last write the retry needs: then the retry
                // completes, and there is nothing more to finish.
                store.cut_off_after(second);
                let second_try = record_check(&mut store, &scenario.search, &scenario.attempt);
                store.reconnect();
                if second_try.is_ok() {
                    assert_eq!(
                        digests(&store, &scenario),
                        digests(&clean, &scenario),
                        "{}: cut off after {first}, then finished",
                        scenario.name
                    );
                    continue;
                }

                let reported = record(&mut store, &scenario.search, &scenario.attempt);

                assert_eq!(
                    digests(&store, &scenario),
                    digests(&clean, &scenario),
                    "{}: cut off after {first}, then {second}",
                    scenario.name
                );
                assert_eq!(reported, clean_changes, "{}", scenario.name);
            }
        }
    }
}

#[test]
fn a_check_cut_off_anywhere_is_finished_by_the_next_days_check() {
    for scenario in scenarios() {
        let later = on_day(&scenario.attempt, day_of_month(&scenario.attempt) + 1);
        let mut clean = scenario.prior.clone();
        let clean_changes = record(&mut clean, &scenario.search, &later);
        let total = total_writes(&scenario);
        for writes in 0..total {
            let mut store = scenario.prior.clone();
            cut_off(&mut store, &scenario, &scenario.attempt, writes);

            let reported = record(&mut store, &scenario.search, &later);

            assert_eq!(
                without_times(digests(&store, &scenario)),
                without_times(digests(&clean, &scenario)),
                "{}: cut off after {writes} of {total} writes, finished a day later",
                scenario.name
            );
            assert_eq!(
                reported, clean_changes,
                "{}: cut off after {writes} writes: no change lost or doubled",
                scenario.name
            );
        }
    }
}

#[test]
fn a_failed_check_between_a_cut_off_check_and_its_retry_changes_nothing() {
    for scenario in scenarios() {
        let first = day_of_month(&scenario.attempt);
        let failure = failed(first + 1);
        let retry = on_day(&scenario.attempt, first + 2);
        let mut clean = scenario.prior.clone();
        record(&mut clean, &scenario.search, &failure);
        let clean_changes = record(&mut clean, &scenario.search, &retry);
        let total = total_writes(&scenario);
        for writes in 0..total {
            let mut store = scenario.prior.clone();
            cut_off(&mut store, &scenario, &scenario.attempt, writes);

            record(&mut store, &scenario.search, &failure);
            let reported = record(&mut store, &scenario.search, &retry);

            assert_eq!(
                without_times(digests(&store, &scenario)),
                without_times(digests(&clean, &scenario)),
                "{}: cut off after {writes} of {total} writes",
                scenario.name
            );
            assert_eq!(reported, clean_changes, "{}", scenario.name);
        }
    }
}

/// A search with sailing x listed on day 1, and a check of day 3 cut off after `writes`.
fn changed_then_cut_off(writes: usize) -> (MemoryStore, SearchId, Check) {
    let id = search("half");
    let mut store = store_after(&id, &[read(1, vec![x()])]);
    let attempt = read(3, vec![later_in_oranjestad(x())]);
    store.cut_off_after(writes);
    assert!(record_check(&mut store, &id, &attempt).is_err());
    store.reconnect();
    (store, id, attempt)
}

#[test]
fn a_change_a_cut_off_check_wrote_moves_to_the_day_of_the_check_that_finishes_it() {
    let total = {
        let mut store = store_after(&search("half"), &[read(1, vec![x()])]);
        let before = store.writes();
        record(
            &mut store,
            &search("half"),
            &read(3, vec![later_in_oranjestad(x())]),
        );
        store.writes() - before
    };
    for writes in 0..total {
        let (mut store, id, _) = changed_then_cut_off(writes);

        let reported = record(&mut store, &id, &read(4, vec![later_in_oranjestad(x())]));

        let expected: Vec<Change> = vec![change(4, &x(), ChangeKind::Changed, Some(1), Some(2))];
        assert_eq!(reported, expected, "Cut off after {writes}");
        assert_eq!(changes(&store, &id), expected, "Cut off after {writes}");
        assert_eq!(versions(&store, &x()).len(), 2, "Cut off after {writes}");
        assert_eq!(listing(&store, &id, &x()).spans, vec![span(1, 4)]);
    }
}

#[test]
fn a_record_that_changed_again_before_the_retry_is_one_change_with_every_version_kept() {
    let total = {
        let mut store = store_after(&search("half"), &[read(1, vec![x()])]);
        let before = store.writes();
        record(
            &mut store,
            &search("half"),
            &read(3, vec![later_in_oranjestad(x())]),
        );
        store.writes() - before
    };
    let mut third = later_in_oranjestad(x());
    "Another title".clone_into(&mut third.itinerary.title);
    for writes in 0..total {
        let (mut store, id, _) = changed_then_cut_off(writes);

        let reported = record(&mut store, &id, &read(4, vec![third.clone()]));

        // The version the cut-off check stored is a true read and MUST be kept (D10), so the
        // retry's record is version 3 if that was stored, and version 2 if not.
        let stored = versions(&store, &x());
        let newest = u32::try_from(stored.len()).expect("A few versions");
        assert!((2..=3).contains(&newest), "Cut off after {writes}");
        assert_eq!(stored[0].sailing, x());
        assert_eq!(stored[stored.len() - 1].sailing, third);
        let expected = vec![change(4, &x(), ChangeKind::Changed, Some(1), Some(newest))];
        assert_eq!(reported, expected, "Cut off after {writes}");
        assert_eq!(changes(&store, &id), expected, "Cut off after {writes}");
    }
}

#[test]
fn a_record_read_back_to_the_one_the_search_saw_is_no_change_after_a_cut_off_check() {
    // The cut-off check read a changed record; the retry reads the original again, which is what
    // the search saw at its last successful check. Its days did not differ (D6).
    let total = {
        let mut store = store_after(&search("half"), &[read(1, vec![x()])]);
        let before = store.writes();
        record(
            &mut store,
            &search("half"),
            &read(3, vec![later_in_oranjestad(x())]),
        );
        store.writes() - before
    };
    for writes in 0..total {
        let (mut store, id, _) = changed_then_cut_off(writes);

        let reported = record(&mut store, &id, &read(4, vec![x()]));

        assert_eq!(reported, Vec::new(), "Cut off after {writes}");
        assert_eq!(changes(&store, &id), Vec::new(), "Cut off after {writes}");
    }
}
