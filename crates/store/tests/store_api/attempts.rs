//! A search's attempts (E0.7-T01-S04, D104): claimed once a UTC day with a conditional write
//! before the search is read, a second claim lost with no error, and never picked up by a read of
//! the history, over the layout in `docs/history-table.md`. The tests run against `DynamoDB`
//! Local, and skip without it.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use history::{
    Attempt, AttemptClaim, AttemptStore, ChangeKind, MemoryStore, Store, UtcSeconds, Write,
};
use sailing::CruiseLine;

use crate::common::{change, day, key, listing, read_record, search, snapshot, span};

fn attempt(id: &str, of_month: u8, claimed_at: i64) -> Attempt {
    Attempt {
        search: search(id),
        day: day(of_month),
        cruise_line: CruiseLine::Celebrity,
        claimed_at: UtcSeconds(claimed_at),
    }
}

#[test]
fn an_attempt_is_claimed_once_and_a_second_claim_is_lost_with_the_stored_one() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let first = attempt("one", 3, 100);
    assert_eq!(store.attempt(&search("one"), day(3)).expect("Reads"), None);
    assert_eq!(
        store.claim_attempt(&first).expect("Claimed"),
        AttemptClaim::Claimed
    );
    assert_eq!(
        store.attempt(&search("one"), day(3)).expect("Reads"),
        Some(first.clone())
    );
    // A second delivery later the same day loses, writes nothing, and is told what is stored.
    assert_eq!(
        store
            .claim_attempt(&attempt("one", 3, 200))
            .expect("No error"),
        AttemptClaim::AlreadyAttempted(first.clone())
    );
    assert_eq!(
        store.attempt(&search("one"), day(3)).expect("Reads"),
        Some(first)
    );
    assert_eq!(
        harness.keys(&table),
        [("SEARCH#one".to_owned(), "ATTEMPT#2026-12-03".to_owned())]
    );
}

#[test]
fn an_attempt_is_claimed_for_each_search_and_each_utc_day() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    for claim in [
        attempt("one", 3, 1),
        attempt("one", 4, 2),
        attempt("two", 3, 3),
    ] {
        assert_eq!(
            store.claim_attempt(&claim).expect("Claimed"),
            AttemptClaim::Claimed
        );
    }
    let mut expected: Vec<(String, String)> = [
        ("SEARCH#one", "ATTEMPT#2026-12-03"),
        ("SEARCH#one", "ATTEMPT#2026-12-04"),
        ("SEARCH#two", "ATTEMPT#2026-12-03"),
    ]
    .into_iter()
    .map(|(pk, sk)| (pk.to_owned(), sk.to_owned()))
    .collect();
    expected.sort();
    assert_eq!(harness.keys(&table), expected);
    assert_eq!(store.attempt(&search("two"), day(4)).expect("Reads"), None);
}

#[test]
fn an_attempt_holds_the_documented_attributes() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let mut claim = attempt("one", 3, 1_796_292_000);
    claim.cruise_line = CruiseLine::Norwegian;
    store.claim_attempt(&claim).expect("Claimed");
    let items = harness.scan(&table);
    let s = |text: &str| AttributeValue::S(text.to_owned());
    assert_eq!(
        items,
        [HashMap::from([
            ("pk".to_owned(), s("SEARCH#one")),
            ("sk".to_owned(), s("ATTEMPT#2026-12-03")),
            ("search".to_owned(), s("one")),
            ("day".to_owned(), s("2026-12-03")),
            ("cruiseLine".to_owned(), s("norwegian")),
            (
                "claimedAt".to_owned(),
                AttributeValue::N("1796292000".to_owned())
            ),
        ])]
    );
}

#[test]
fn an_attempt_item_that_breaks_its_keys_is_unreadable() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let s = |text: &str| AttributeValue::S(text.to_owned());
    // Put behind the store's back: its day is not its key's.
    harness.put_item(
        &table,
        HashMap::from([
            ("pk".to_owned(), s("SEARCH#one")),
            ("sk".to_owned(), s("ATTEMPT#2026-12-03")),
            ("search".to_owned(), s("one")),
            ("day".to_owned(), s("2026-12-04")),
            ("cruiseLine".to_owned(), s("celebrity")),
            ("claimedAt".to_owned(), AttributeValue::N("1".to_owned())),
        ]),
    );
    assert!(store.attempt(&search("one"), day(3)).is_err());
    // A claim on it is still lost, writing nothing, and the stored item is refused.
    assert!(store.claim_attempt(&attempt("one", 3, 2)).is_err());
}

#[test]
fn an_attempt_item_is_never_read_as_part_of_a_searchs_history() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let id = search("one");
    let sailing_key = key("Ship", 10);
    store
        .put_check_if_absent(&id, &read_record(1, 1))
        .expect("The check is stored");
    store
        .put(
            &id,
            &Write::Listing(listing(&sailing_key, 1, vec![span(1, 1)], true, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &id,
            &Write::Change(change(1, &sailing_key, ChangeKind::New, None, Some(1))),
        )
        .expect("The change is stored");
    let days = [day(1), day(2), day(3)];
    let before = snapshot(
        &store,
        std::slice::from_ref(&id),
        std::slice::from_ref(&sailing_key),
        &days,
    );
    for of_month in [1, 2, 3] {
        store
            .claim_attempt(&attempt("one", of_month, 1))
            .expect("Claimed");
    }
    assert_eq!(harness.keys(&table).len(), 6);
    let after = snapshot(&store, std::slice::from_ref(&id), &[sailing_key], &days);
    assert_eq!(before, after);
    // And the history reads exactly what the in-memory store reads for the same writes.
    let mut memory = MemoryStore::new();
    memory
        .put_check_if_absent(&id, &read_record(1, 1))
        .expect("Stored");
    for of_month in [1, 2, 3] {
        memory
            .claim_attempt(&attempt("one", of_month, 1))
            .expect("Claimed");
    }
    assert_eq!(
        store.checks(&id).expect("Checks"),
        memory.checks(&id).expect("Checks")
    );
    assert_eq!(
        store.attempt(&id, day(2)).expect("Reads"),
        memory.attempt(&id, day(2)).expect("Reads")
    );
    // The rehearsal's step 1 empties attempts too.
    assert_eq!(store.delete_every_item().expect("Emptied"), 6);
}
