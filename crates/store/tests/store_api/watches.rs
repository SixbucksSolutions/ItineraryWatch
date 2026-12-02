//! The watch items (E0.6-T01-S03, D96): the watches and the owner Terry puts in, a watch's day
//! claimed once and its result written once, and a search's alert state, over the layout in
//! `docs/history-table.md`. The watch and owner items are put behind the store's back, as Terry's
//! `put-item` does, so that the layout is held to the document. The tests run against `DynamoDB`
//! Local, and skip without it.

use std::collections::HashMap;

use aws_sdk_dynamodb::types::AttributeValue;
use history::{Store, UtcSeconds};
use sailing::CruiseLine;
use watch::{
    AlertState, Audience, Claim, DayResult, Outcome, OwnerClaim, ResultWrite, SendResult, WatchId,
    WatchStore,
};

use crate::common::{change, date, day, key, listing, read_record, search, span};

type Item = HashMap<String, AttributeValue>;

fn s(text: &str) -> AttributeValue {
    AttributeValue::S(text.to_owned())
}

fn map(fields: &[(&str, AttributeValue)]) -> AttributeValue {
    AttributeValue::M(
        fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
    )
}

/// A watch's item as the document lays it out, with a Celebrity search and two recipients.
fn watch_item(id: &str) -> Item {
    HashMap::from([
        ("pk".to_owned(), s("WATCHES")),
        ("sk".to_owned(), s(&format!("WATCH#{id}"))),
        ("id".to_owned(), s(id)),
        ("title".to_owned(), s(&format!("Watch {id}"))),
        (
            "searches".to_owned(),
            AttributeValue::L(vec![map(&[
                ("cruiseLine", s("celebrity")),
                (
                    "url",
                    s("https://www.celebritycruises.com/cruises?search=nights:9~11"),
                ),
            ])]),
        ),
        (
            "recipients".to_owned(),
            AttributeValue::L(vec![
                map(&[
                    ("email", s("one@example.com")),
                    ("timeZone", s("Europe/Berlin")),
                ]),
                map(&[("email", s("two@example.com"))]),
            ]),
        ),
    ])
}

fn owner_item() -> Item {
    HashMap::from([
        ("pk".to_owned(), s("OWNER")),
        ("sk".to_owned(), s("META")),
        ("email".to_owned(), s("owner@example.com")),
        ("timeZone".to_owned(), s("Australia/Sydney")),
    ])
}

fn id(text: &str) -> WatchId {
    WatchId::new(text).expect("A real id")
}

fn sent() -> DayResult {
    DayResult::new(
        Outcome::Sent,
        Some("Subject".to_owned()),
        vec![SendResult::succeeded(1), SendResult::failed(2, "Throttled")],
    )
    .expect("A result")
}

fn quiet() -> DayResult {
    DayResult::new(Outcome::Quiet, None, Vec::new()).expect("A result")
}

#[test]
fn no_watch_and_no_owner_are_stored_in_an_empty_table() {
    let harness = start!();
    let store = harness.store();
    assert_eq!(store.watches().expect("Watches read"), Vec::new());
    assert_eq!(store.owner().expect("The owner reads"), None);
}

#[test]
fn every_watch_is_listed_in_the_order_of_its_id_and_only_watches_are() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    for name in ["jan-2028", "autumn", "x"] {
        harness.put_item(&table, watch_item(name));
    }
    // Items under other keys are never read as watches.
    harness.put_item(&table, owner_item());
    harness.put_item(
        &table,
        HashMap::from([
            ("pk".to_owned(), s("WATCH#autumn")),
            ("sk".to_owned(), s("DAY#x")),
        ]),
    );
    let watches: Vec<watch::Watch> = store
        .watches()
        .expect("Watches read")
        .into_iter()
        .map(|watch| watch.expect("A valid watch"))
        .collect();
    let ids: Vec<&str> = watches.iter().map(|watch| watch.id().as_str()).collect();
    assert_eq!(ids, ["autumn", "jan-2028", "x"]);
    let first = &watches[0];
    assert_eq!(first.title(), "Watch autumn");
    assert_eq!(first.searches()[0].cruise_line(), CruiseLine::Celebrity);
    let Audience::Recipients(recipients) = first.audience() else {
        panic!("A v0.6 watch has recipients");
    };
    assert_eq!(recipients.len(), 2);
    assert_eq!(recipients[0].email().expose(), "one@example.com");
    assert_eq!(recipients[0].time_zone(), Some("Europe/Berlin"));
    assert_eq!(recipients[1].time_zone(), None);
}

#[test]
fn the_owner_is_read_from_its_item() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    harness.put_item(&table, owner_item());
    let owner = store.owner().expect("The owner reads").expect("An owner");
    assert_eq!(owner.email().expose(), "owner@example.com");
    assert_eq!(owner.time_zone(), Some("Australia/Sydney"));
}

#[test]
fn an_item_that_breaks_a_rule_is_refused_on_its_own_and_its_error_holds_no_address() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let mut item = watch_item("fine");
    // Its id disagrees with its sort key.
    item.insert("id".to_owned(), s("other"));
    harness.put_item(&table, item);
    harness.put_item(&table, watch_item("good"));
    let watches = store.watches().expect("The watches read");
    assert_eq!(watches.len(), 2);
    let refused = watches[0].as_ref().expect_err("The watch is refused");
    assert_eq!(refused.id, "fine");
    assert!(
        refused.why.starts_with("Its attributes give the keys "),
        "{refused}"
    );
    assert_eq!(
        watches[1].as_ref().map(|watch| watch.id().as_str()),
        Ok("good")
    );

    let (store, table) = harness.store_and_table();
    let mut item = watch_item("fine");
    item.insert("sk".to_owned(), s("WATCH#Bad Id"));
    item.insert("id".to_owned(), s("Bad Id"));
    harness.put_item(&table, item);
    let mut item = watch_item("fine");
    item.insert("sk".to_owned(), s("WATCH#someone@example.com"));
    item.insert("title".to_owned(), s(""));
    harness.put_item(&table, item);
    let watches = store.watches().expect("The watches read");
    assert_eq!(watches.len(), 2);
    assert!(watches.iter().all(Result::is_err));
    let ids: Vec<&str> = watches
        .iter()
        .filter_map(|watch| watch.as_ref().err().map(|refused| refused.id.as_str()))
        .collect();
    assert_eq!(ids, ["Bad Id", "<address>"]);
    assert!(!format!("{watches:?}").contains("example.com"));

    let (store, table) = harness.store_and_table();
    let mut item = owner_item();
    item.insert("email".to_owned(), s("not an address@example.com"));
    harness.put_item(&table, item);
    let error = store.owner().expect_err("The owner is refused");
    assert!(!error.to_string().contains("example.com"), "{error}");
}

#[test]
fn a_day_is_claimed_once_and_a_second_claim_sees_the_first() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let (watch, today) = (id("jan-2028"), date(2026, 12, 3));
    assert_eq!(
        store
            .claim_day(&watch, today, UtcSeconds(1_796_300_000))
            .expect("Claimed"),
        Claim::Claimed
    );
    assert_eq!(
        harness.keys(&table),
        [("WATCH#jan-2028".to_owned(), "DAY#2026-12-03".to_owned())]
    );
    let Claim::AlreadyClaimed(record) = store
        .claim_day(&watch, today, UtcSeconds(1_796_399_999))
        .expect("The second claim reads")
    else {
        panic!("The day was claimed");
    };
    assert_eq!(record.watch, watch);
    assert_eq!(record.day, today);
    assert_eq!(record.claimed_at, UtcSeconds(1_796_300_000));
    assert_eq!(record.result, None);
    // Another day, and another watch's same day, are free.
    assert_eq!(
        store
            .claim_day(&watch, date(2026, 12, 4), UtcSeconds(2))
            .expect("Claimed"),
        Claim::Claimed
    );
    assert_eq!(
        store
            .claim_day(&id("other"), today, UtcSeconds(2))
            .expect("Claimed"),
        Claim::Claimed
    );
    assert_eq!(harness.keys(&table).len(), 3);
}

#[test]
fn a_result_is_written_once_and_only_on_a_claim() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let (watch, today) = (id("jan-2028"), date(2026, 12, 3));
    assert_eq!(
        store
            .record_result(&watch, today, &quiet())
            .expect("Refused"),
        ResultWrite::NoClaim
    );
    assert_eq!(harness.keys(&table), Vec::new(), "No claim was made up");

    store
        .claim_day(&watch, today, UtcSeconds(7))
        .expect("Claimed");
    assert_eq!(
        store
            .record_result(&watch, today, &sent())
            .expect("Written"),
        ResultWrite::Written
    );
    assert_eq!(
        store
            .record_result(&watch, today, &quiet())
            .expect("Refused"),
        ResultWrite::AlreadyRecorded
    );
    let Claim::AlreadyClaimed(record) = store
        .claim_day(&watch, today, UtcSeconds(8))
        .expect("The claim reads")
    else {
        panic!("The day was claimed");
    };
    assert_eq!(
        record.claimed_at,
        UtcSeconds(7),
        "The update kept the claim"
    );
    assert_eq!(record.result, Some(sent()), "The first result stayed");
    assert_eq!(harness.keys(&table).len(), 1);
}

#[test]
fn the_owners_day_is_claimed_once_and_its_result_written_once() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let today = date(2026, 12, 3);
    assert_eq!(
        store.record_owner_result(today, &quiet()).expect("Refused"),
        ResultWrite::NoClaim
    );
    assert_eq!(
        store
            .claim_owner_day(today, UtcSeconds(7))
            .expect("Claimed"),
        OwnerClaim::Claimed
    );
    assert_eq!(
        harness.keys(&table),
        [("OWNER".to_owned(), "DAY#2026-12-03".to_owned())]
    );
    let OwnerClaim::AlreadyClaimed(record) = store
        .claim_owner_day(today, UtcSeconds(8))
        .expect("The second claim reads")
    else {
        panic!("The day was claimed");
    };
    assert_eq!(
        (record.day, record.claimed_at, record.result),
        (today, UtcSeconds(7), None)
    );
    assert_eq!(
        store.record_owner_result(today, &sent()).expect("Written"),
        ResultWrite::Written
    );
    assert_eq!(
        store.record_owner_result(today, &quiet()).expect("Refused"),
        ResultWrite::AlreadyRecorded
    );
    let OwnerClaim::AlreadyClaimed(record) = store
        .claim_owner_day(today, UtcSeconds(9))
        .expect("The claim reads")
    else {
        panic!("The day was claimed");
    };
    assert_eq!(record.claimed_at, UtcSeconds(7));
    assert_eq!(record.result, Some(sent()));
    // The owner's day is apart from a watch's, and from the owner's item.
    assert_eq!(
        store
            .claim_day(&id("owner"), today, UtcSeconds(1))
            .expect("Claimed"),
        Claim::Claimed
    );
    assert_eq!(store.owner().expect("The owner reads"), None);
}

#[test]
fn a_days_item_holds_the_records_fields_at_the_top_level() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let (watch, today) = (id("jan-2028"), date(2026, 12, 3));
    store
        .claim_day(&watch, today, UtcSeconds(7))
        .expect("Claimed");
    let items = harness.scan(&table);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get("watch"), Some(&s("jan-2028")));
    assert_eq!(items[0].get("day"), Some(&s("2026-12-03")));
    assert_eq!(
        items[0].get("claimedAt"),
        Some(&AttributeValue::N("7".to_owned()))
    );
    assert_eq!(items[0].get("result"), Some(&AttributeValue::Null(true)));

    store
        .record_result(&watch, today, &sent())
        .expect("Written");
    let items = harness.scan(&table);
    let Some(AttributeValue::M(result)) = items[0].get("result") else {
        panic!("The result is a map");
    };
    assert_eq!(result.get("outcome"), Some(&s("sent")));
    assert_eq!(result.get("subject"), Some(&s("Subject")));
    let Some(AttributeValue::L(sends)) = result.get("sends") else {
        panic!("The sends are a list");
    };
    assert_eq!(sends.len(), 2);
    for item in &items {
        for value in item.values() {
            assert!(!format!("{value:?}").contains('@'), "An address was stored");
        }
    }
}

#[test]
fn a_search_has_no_alert_state_until_one_is_put_and_a_put_replaces_it() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let (one, two) = (search("one"), search("two"));
    assert_eq!(store.alert_state(&one).expect("Reads"), None);

    let failing = AlertState::failing(
        "other_market",
        date(2026, 12, 3),
        date(2026, 12, 3),
        date(2026, 12, 3),
    )
    .expect("A state");
    store.put_alert_state(&one, &failing).expect("Put");
    assert_eq!(store.alert_state(&one).expect("Reads"), Some(failing));
    assert_eq!(store.alert_state(&two).expect("Reads"), None);
    assert_eq!(
        harness.keys(&table),
        [("SEARCH#one".to_owned(), "ALERT".to_owned())]
    );

    let healthy = AlertState::healthy(date(2026, 12, 4));
    store.put_alert_state(&one, &healthy).expect("Put");
    assert_eq!(store.alert_state(&one).expect("Reads"), Some(healthy));
    assert_eq!(harness.keys(&table).len(), 1);
    let items = harness.scan(&table);
    assert_eq!(items[0].get("failing"), Some(&AttributeValue::Bool(false)));
    assert_eq!(items[0].get("reason"), Some(&AttributeValue::Null(true)));
    assert_eq!(items[0].get("lastDay"), Some(&s("2026-12-04")));
}

#[test]
fn an_alert_item_is_never_read_as_part_of_a_searchs_history() {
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
            &history::Write::Listing(listing(&sailing_key, 1, vec![span(1, 1)], true, None)),
        )
        .expect("The listing is stored");
    store
        .put(
            &id,
            &history::Write::Change(change(
                2,
                &sailing_key,
                history::ChangeKind::New,
                None,
                Some(1),
            )),
        )
        .expect("The change is stored");
    let before = (
        store.search_state(&id).expect("State"),
        store.checks(&id).expect("Checks"),
        store.changes(&id).expect("Changes"),
    );
    store
        .put_alert_state(&id, &AlertState::healthy(day(1)))
        .expect("Put");
    assert_eq!(harness.keys(&table).len(), 4);
    let after = (
        store.search_state(&id).expect("State"),
        store.checks(&id).expect("Checks"),
        store.changes(&id).expect("Changes"),
    );
    assert_eq!(before, after);
    assert_eq!(after.1.len(), 1);
}

#[test]
fn each_watch_item_is_stored_under_the_documented_keys() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    harness.put_item(&table, watch_item("jan-2028"));
    harness.put_item(&table, owner_item());
    store
        .claim_day(&id("jan-2028"), date(2026, 12, 3), UtcSeconds(1))
        .expect("Claimed");
    store
        .put_alert_state(&search("abc123"), &AlertState::healthy(day(3)))
        .expect("Put");
    store
        .claim_owner_day(date(2026, 12, 3), UtcSeconds(1))
        .expect("Claimed");
    let mut expected: Vec<(String, String)> = [
        ("WATCHES", "WATCH#jan-2028"),
        ("OWNER", "META"),
        ("OWNER", "DAY#2026-12-03"),
        ("WATCH#jan-2028", "DAY#2026-12-03"),
        ("SEARCH#abc123", "ALERT"),
    ]
    .into_iter()
    .map(|(pk, sk)| (pk.to_owned(), sk.to_owned()))
    .collect();
    expected.sort();
    assert_eq!(harness.keys(&table), expected);
    // The rehearsal's step 1 empties every kind of item.
    assert_eq!(store.delete_every_item().expect("Emptied"), 5);
}
