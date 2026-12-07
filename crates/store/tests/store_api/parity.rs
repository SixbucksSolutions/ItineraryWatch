//! The store and `history::MemoryStore` return equal values for the same history: the same
//! sequence of `history::record_check` calls is run over each, and every read method is compared
//! after each step. This is the strongest test of the store: `MemoryStore` is the reference that
//! the `history` crate's own tests pin down. These tests run against `DynamoDB` Local, and skip
//! without it.

use history::{Check, MemoryStore, RecordError, SailingIdStore, SearchId, record_check};
use sailing::{Date, Sailing, SailingKey};

use crate::common::{day, failed, later_in_oranjestad, read, sailing, search, snapshot};

/// The sailings of every step: two ships one of which is a prefix of the other, a ship whose name
/// holds every character the sailing key writes another way, and a fourth.
struct Sailings {
    eclipse: Sailing,
    eclipse_two: Sailing,
    odd: Sailing,
    edge: Sailing,
}

impl Sailings {
    fn new() -> Self {
        Self {
            eclipse: sailing("Celebrity Eclipse", 10),
            eclipse_two: sailing("Celebrity Eclipse II", 10),
            odd: sailing("Odd #1 | 100% %23", 12),
            edge: sailing("Celebrity Edge", 14),
        }
    }

    fn keys(&self) -> Vec<SailingKey> {
        vec![
            self.eclipse.key(),
            self.eclipse_two.key(),
            self.odd.key(),
            self.edge.key(),
        ]
    }
}

/// A sailing with its itinerary's title changed: another record of the same sailing.
fn renamed(mut sailing: Sailing) -> Sailing {
    "12 Night Ultimate Southern Caribbean, Renamed".clone_into(&mut sailing.itinerary.title);
    sailing
}

/// Each step: the search it is for, and its check.
///
/// Search one: its baseline; one sailing changed, one removed and one new; a failed check; a
/// sailing listed again; the same record read again; the first record back, which is a change from
/// the version seen; and every sailing removed. Search two shares the sailings, and is read in
/// between.
fn steps(all: &Sailings) -> Vec<(&'static str, Check)> {
    let (x, y, odd, z) = (
        all.eclipse.clone(),
        all.eclipse_two.clone(),
        all.odd.clone(),
        all.edge.clone(),
    );
    let x_later = later_in_oranjestad(x.clone());
    let x_renamed = renamed(x.clone());
    vec![
        (
            "parity-one",
            read(1, vec![x.clone(), y.clone(), odd.clone()]),
        ),
        (
            "parity-one",
            read(2, vec![x_later.clone(), odd.clone(), z.clone()]),
        ),
        ("parity-two", read(2, vec![x_later.clone(), y.clone()])),
        ("parity-one", failed(3)),
        (
            "parity-two",
            read(3, vec![x_later.clone(), y.clone(), odd.clone()]),
        ),
        (
            "parity-one",
            read(4, vec![x_later.clone(), y.clone(), z.clone()]),
        ),
        (
            "parity-one",
            read(5, vec![x_later.clone(), y.clone(), z.clone()]),
        ),
        ("parity-two", read(4, vec![x_renamed])),
        ("parity-one", read(6, vec![x, y, z])),
        ("parity-one", read(7, Vec::new())),
        ("parity-two", failed(5)),
    ]
}

/// The days the snapshots ask each search's check about.
fn days() -> Vec<Date> {
    (1..=9).map(day).collect()
}

/// Runs the steps over both stores, comparing what each returns and holds after each step.
fn run_in_parity<A: SailingIdStore, B: SailingIdStore>(dynamo: &mut A, memory: &mut B) {
    let all = Sailings::new();
    let (one, two) = (search("parity-one"), search("parity-two"));
    let searches = [one, two];
    let (keys, days) = (all.keys(), days());
    assert_eq!(
        snapshot(dynamo, &searches, &keys, &days),
        snapshot(memory, &searches, &keys, &days),
        "Two empty stores hold alike"
    );
    for (index, (name, check)) in steps(&all).iter().enumerate() {
        let id = search(name);
        let from_dynamo = record_check(dynamo, &id, check)
            .unwrap_or_else(|why| panic!("Step {index}: the store under test refused: {why}"));
        let from_memory = record_check(memory, &id, check)
            .unwrap_or_else(|why| panic!("Step {index}: the reference refused: {why}"));
        assert_eq!(
            from_dynamo, from_memory,
            "Step {index} ({name}, day {}) reports the same changes",
            check.day
        );
        assert_eq!(
            snapshot(dynamo, &searches, &keys, &days),
            snapshot(memory, &searches, &keys, &days),
            "After step {index} ({name}, day {}) the stores hold alike",
            check.day
        );
    }
}

#[test]
fn the_same_checks_leave_the_same_history_in_both_stores_after_each_step() {
    let harness = start!();
    let mut dynamo = harness.store();
    run_in_parity(&mut dynamo, &mut MemoryStore::new());
}

/// What `record_check` refused with, in a form that two stores' errors share.
fn refusal<E: std::error::Error>(
    outcome: Result<Vec<history::Change>, RecordError<E>>,
) -> (&'static str, Date, Option<Date>) {
    match outcome {
        Err(RecordError::AlreadyChecked { day }) => ("already checked", day, None),
        Err(RecordError::NotAfterLastSuccess { day, last_success }) => {
            ("not after the last success", day, Some(last_success))
        }
        other => panic!("Expected a refusal, found {other:?}"),
    }
}

/// The test's own steps, run over two in-memory stores, so that a mistake in the steps or in the
/// snapshot shows on the host, where `DynamoDB` Local is not there.
#[test]
fn the_steps_are_accepted_and_two_memory_stores_hold_alike() {
    run_in_parity(&mut MemoryStore::new(), &mut MemoryStore::new());
}

#[test]
fn both_stores_refuse_a_day_checked_or_not_after_the_last_success_and_write_nothing() {
    let harness = start!();
    let mut dynamo = harness.store();
    let mut memory = MemoryStore::new();
    run_in_parity(&mut dynamo, &mut memory);
    let all = Sailings::new();
    let (keys, days) = (all.keys(), days());
    let searches: [SearchId; 2] = [search("parity-one"), search("parity-two")];
    let before = snapshot(&dynamo, &searches, &keys, &days);

    // Search one's day 7 is checked; search two's last success is day 4, and day 1 is free.
    for (name, check) in [
        ("parity-one", read(7, vec![all.eclipse.clone()])),
        ("parity-one", failed(7)),
        ("parity-two", read(1, vec![all.eclipse.clone()])),
        ("parity-two", failed(3)),
    ] {
        let id = search(name);
        let from_dynamo = refusal(record_check(&mut dynamo, &id, &check));
        let from_memory = refusal(record_check(&mut memory, &id, &check));
        assert_eq!(from_dynamo, from_memory, "Search {name}, day {}", check.day);
    }
    assert_eq!(
        snapshot(&dynamo, &searches, &keys, &days),
        before,
        "A refusal writes nothing"
    );
    assert_eq!(
        snapshot(&dynamo, &searches, &keys, &days),
        snapshot(&memory, &searches, &keys, &days)
    );
}
