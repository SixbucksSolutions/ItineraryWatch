//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! A check cut off halfway (some writes stored, its check not) is finished by the next check, on
//! the same UTC day or a later one, to the same state as an uninterrupted run, over `DynamoDB` as
//! over `history::MemoryStore`: the scenarios of `crates/history/src/store.rs`'s tests, run over a
//! store wrapped in `CutOff`, which refuses every write after N. For every N, the state after the
//! finished check is compared with an uninterrupted run's, and with the memory store's.
//!
//! Each scenario is written once, over any `history::Store`, and run over a memory store, which
//! needs no `DynamoDB` Local and so checks the scenarios themselves on the host, and over `DynamoDB`
//! Local, where each run makes a table of its own. The `DynamoDB` tests skip without it.

use history::{Check, MemoryStore, RecordError, SailingIdStore, SearchId, record_check};
use sailing::{Date, Sailing, SailingKey};

use crate::common::{
    CutOff, CutOffError, Harness, Snapshot, day, failed, later_in_oranjestad, read as read_check,
    sailing, search, snapshot,
};

/// Three reads of one search: the baseline; A changed, B removed and C new; B listed again and C
/// changed. B's name is a prefix of A's, and C's holds `#`, `|` and `%`.
fn reads() -> Vec<Vec<Sailing>> {
    let a = sailing("Celebrity Eclipse", 10);
    let b = sailing("Celebrity Eclipse II", 10);
    let c = sailing("Odd #1 | 100%", 12);
    vec![
        vec![a.clone(), b.clone()],
        vec![later_in_oranjestad(a.clone()), c.clone()],
        vec![later_in_oranjestad(a), b, later_in_oranjestad(c)],
    ]
}

/// The three sailings' keys.
fn keys() -> Vec<SailingKey> {
    vec![
        sailing("Celebrity Eclipse", 10).key(),
        sailing("Celebrity Eclipse II", 10).key(),
        sailing("Odd #1 | 100%", 12).key(),
    ]
}

fn id() -> SearchId {
    search("cut-off")
}

/// The day check `index` is made on, `attempt` days after its first.
fn day_of(index: usize, attempt: u8) -> Date {
    day(1 + 10 * u8::try_from(index).expect("Few reads") + attempt)
}

/// Read `index`, checked on `on`. Every attempt at one read has the same `read_at`, so that a
/// finished check stores exactly what an uninterrupted one does.
fn read(index: usize, on: Date) -> Check {
    let mut check = read_check(1, reads()[index].clone());
    check.day = on;
    check.read_at = history::UtcSeconds(i64::try_from(index).expect("Few reads") * 1000);
    check
}

/// A failed check on `on`.
fn failed_on(on: Date) -> Check {
    let mut check = failed(1);
    check.day = on;
    check
}

/// One attempt at a check, and after how many writes the store is cut off during it, if it is.
type Step = (Check, Option<usize>);

/// Records every read in order, each on its first day but `index`, made by `steps` instead.
fn run<S: SailingIdStore>(store: &mut CutOff<S>, index: usize, steps: &[Step])
where
    S::Error: 'static,
{
    for each in 0..reads().len() {
        if each != index {
            record_check(store, &id(), &read(each, day_of(each, 0))).expect("The check is stored");
            continue;
        }
        for (check, cut) in steps {
            if let Some(writes) = cut {
                store.cut_off_after(*writes);
            }
            let outcome = record_check(store, &id(), check);
            store.reconnect();
            match (cut, outcome) {
                (Some(_), Err(RecordError::Store(CutOffError::CutOff)) | Ok(_)) | (None, Ok(_)) => {
                }
                (_, other) => panic!("Unexpected outcome {other:?}"),
            }
        }
    }
}

/// The writes check `index` takes when nothing cuts it off.
fn writes_of<S: SailingIdStore>(make: &impl Fn() -> S, index: usize) -> usize
where
    S::Error: 'static,
{
    let mut store = CutOff::new(make());
    for each in 0..index {
        record_check(&mut store, &id(), &read(each, day_of(each, 0))).expect("The check is stored");
    }
    let before = store.writes();
    record_check(&mut store, &id(), &read(index, day_of(index, 0))).expect("The check is stored");
    store.writes() - before
}

/// What a store holds after every read, check `index` made by `steps`.
fn outcome<S: SailingIdStore>(make: &impl Fn() -> S, index: usize, steps: &[Step]) -> Snapshot
where
    S::Error: 'static,
{
    let mut store = CutOff::new(make());
    run(&mut store, index, steps);
    let days: Vec<Date> = (0..reads().len())
        .flat_map(|each| (0..3).map(move |attempt| day_of(each, attempt)))
        .collect();
    snapshot(&store, &[id()], &keys(), &days)
}

/// The scenario's expected state, which the store and the memory store MUST agree on, and each
/// state after a cut-off: the store's own uninterrupted run is the reference for every cut.
fn check_scenario<S: SailingIdStore>(
    make: &impl Fn() -> S,
    name: &str,
    uninterrupted: &dyn Fn(usize) -> Vec<Step>,
    cut_off: &dyn Fn(usize, usize) -> Vec<Step>,
) where
    S::Error: 'static,
{
    for index in 0..reads().len() {
        let expected = outcome(make, index, &uninterrupted(index));
        let reference = outcome(&MemoryStore::new, index, &uninterrupted(index));
        assert_eq!(
            expected, reference,
            "{name}: check {index} uninterrupted leaves the store as the memory store"
        );
        let total = writes_of(make, index);
        assert_eq!(
            total,
            writes_of(&MemoryStore::new, index),
            "{name}: check {index} takes as many writes as the memory store's"
        );
        assert!(total > 1, "{name}: check {index} takes several writes");
        for cut in 0..total {
            let got = outcome(make, index, &cut_off(index, cut));
            assert_eq!(
                got, expected,
                "{name}: check {index} cut after {cut} writes"
            );
        }
    }
}

fn same_day<S: SailingIdStore>(make: &impl Fn() -> S)
where
    S::Error: 'static,
{
    check_scenario(
        make,
        "Finished the same day",
        &|index| vec![(read(index, day_of(index, 0)), None)],
        &|index, cut| {
            vec![
                (read(index, day_of(index, 0)), Some(cut)),
                (read(index, day_of(index, 0)), None),
            ]
        },
    );
}

fn later_day<S: SailingIdStore>(make: &impl Fn() -> S)
where
    S::Error: 'static,
{
    check_scenario(
        make,
        "Finished a later day",
        &|index| vec![(read(index, day_of(index, 1)), None)],
        &|index, cut| {
            vec![
                (read(index, day_of(index, 0)), Some(cut)),
                (read(index, day_of(index, 1)), None),
            ]
        },
    );
}

fn after_a_failed_check<S: SailingIdStore>(make: &impl Fn() -> S)
where
    S::Error: 'static,
{
    check_scenario(
        make,
        "Finished after a failed check",
        &|index| {
            vec![
                (failed_on(day_of(index, 0)), None),
                (read(index, day_of(index, 1)), None),
            ]
        },
        &|index, cut| {
            vec![
                (read(index, day_of(index, 0)), Some(cut)),
                (failed_on(day_of(index, 0)), None),
                (read(index, day_of(index, 1)), None),
            ]
        },
    );
}

/// A check cut off twice, at every pair of points, is finished by the third. Only the checks that
/// report changes are cut, which are the ones with something to finish twice.
fn cut_twice<S: SailingIdStore>(make: &impl Fn() -> S)
where
    S::Error: 'static,
{
    for index in 1..reads().len() {
        let expected = outcome(make, index, &[(read(index, day_of(index, 2)), None)]);
        let total = writes_of(make, index);
        for first in 0..total {
            for second in 0..total {
                let got = outcome(
                    make,
                    index,
                    &[
                        (read(index, day_of(index, 0)), Some(first)),
                        (read(index, day_of(index, 1)), Some(second)),
                        (read(index, day_of(index, 2)), None),
                    ],
                );
                // A retry finds the ids the first attempt made, so it takes fewer writes than a
                // whole check, and a cut after all of them cuts nothing: its check is stored, and
                // the outcome MUST be that of a second attempt not cut at all.
                if got.has_check(day_of(index, 1)) {
                    let uncut = outcome(
                        make,
                        index,
                        &[
                            (read(index, day_of(index, 0)), Some(first)),
                            (read(index, day_of(index, 1)), None),
                            (read(index, day_of(index, 2)), None),
                        ],
                    );
                    assert_eq!(
                        got, uncut,
                        "Check {index} cut after {first}, then not cut by {second} writes"
                    );
                    continue;
                }
                assert_eq!(
                    got, expected,
                    "Check {index} cut after {first}, then {second} writes"
                );
            }
        }
    }
}

// The same scenarios over the memory store, which need no DynamoDB Local.

#[test]
fn a_memory_store_finishes_a_check_cut_off_anywhere_the_same_day() {
    same_day(&MemoryStore::new);
}

#[test]
fn a_memory_store_finishes_a_check_cut_off_anywhere_on_a_later_day() {
    later_day(&MemoryStore::new);
}

#[test]
fn a_memory_store_finishes_a_check_cut_off_before_a_failed_check() {
    after_a_failed_check(&MemoryStore::new);
}

#[test]
fn a_memory_store_finishes_a_check_cut_off_twice() {
    cut_twice(&MemoryStore::new);
}

// The same scenarios over DynamoDB Local, a table for each run.

/// A store over a table of the harness's own.
fn dynamo(harness: &Harness) -> impl Fn() -> store::DynamoStore + '_ {
    || harness.store()
}

#[test]
fn a_dynamodb_store_finishes_a_check_cut_off_anywhere_the_same_day() {
    let harness = start!();
    same_day(&dynamo(&harness));
}

#[test]
fn a_dynamodb_store_finishes_a_check_cut_off_anywhere_on_a_later_day() {
    let harness = start!();
    later_day(&dynamo(&harness));
}

#[test]
fn a_dynamodb_store_finishes_a_check_cut_off_before_a_failed_check() {
    let harness = start!();
    after_a_failed_check(&dynamo(&harness));
}

#[test]
fn a_dynamodb_store_finishes_a_check_cut_off_twice() {
    let harness = start!();
    cut_twice(&dynamo(&harness));
}
