//! The history view's tests, over `history::MemoryStore` only: no network and no AWS.

use std::cell::RefCell;
use std::collections::BTreeMap;

use history::{
    Change, Check, CheckRecord, MemoryError, MemoryStore, Outcome, SearchId, SearchState, Store,
    UtcSeconds, Version, Write, record_check,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
};
use serde_json::json;

use crate::{SearchToShow, history_of};

fn sailing(departure: u8, port: &str) -> Sailing {
    let departure = Date::new(2028, 1, departure).expect("A real date");
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: "Celebrity Eclipse".to_owned(),
        departure,
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![Day::port(
            departure,
            Port {
                name: port.to_owned(),
                arrival: None,
                departure: None,
            },
        )],
    }
}

fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("A real date")
}

/// 10:00 UTC on a day of December 2026.
fn ten_am(of_month: u8) -> UtcSeconds {
    UtcSeconds(1_796_083_200 + (i64::from(of_month) - 1) * 86_400 + 36_000)
}

fn id(text: &str) -> SearchId {
    SearchId::new(text).expect("A real id")
}

fn show(text: &str) -> SearchToShow {
    SearchToShow {
        id: id(text),
        url: format!("https://www.celebritycruises.com/cruises?search={text}"),
    }
}

fn record(store: &mut MemoryStore, search: &str, on: u8, outcome: Outcome) -> Vec<Change> {
    let check = Check {
        day: day(on),
        read_at: ten_am(on),
        requests: 1,
        elapsed_ms: None,
        outcome,
    };
    record_check(store, &id(search), &check).expect("The check is recorded")
}

/// Search `a`: a baseline of sailings 1 and 2; then 1 changed, 2 removed and 3 new; then a
/// failed read. Search `b`: a baseline of sailing 4.
fn store() -> MemoryStore {
    let mut store = MemoryStore::new();
    record(
        &mut store,
        "a",
        1,
        Outcome::Read(vec![sailing(1, "A1"), sailing(2, "B1")]),
    );
    record(
        &mut store,
        "a",
        2,
        Outcome::Read(vec![sailing(1, "A2"), sailing(3, "C1")]),
    );
    record(
        &mut store,
        "a",
        3,
        Outcome::Failed(Failure {
            reason: FailureReason::OtherMarket,
            detail: "Another market".to_owned(),
        }),
    );
    record(&mut store, "b", 1, Outcome::Read(vec![sailing(4, "D1")]));
    store
}

#[test]
fn an_unknown_search_has_an_empty_history() {
    let view = history_of(&MemoryStore::new(), &[show("none")]).expect("Readable");
    assert_eq!(view.searches.len(), 1);
    let search = &view.searches[0];
    assert_eq!(search.last_success, None);
    assert_eq!(
        (
            search.checks.len(),
            search.listings.len(),
            search.changes.len()
        ),
        (0, 0, 0)
    );
    assert_eq!(view.sailings.len(), 0);
}

#[test]
fn each_search_shows_its_checks_listings_and_changes_in_the_order_asked() {
    let store = store();
    let view = history_of(&store, &[show("b"), show("a")]).expect("Readable");
    let ids: Vec<&str> = view.searches.iter().map(|s| s.search_id.as_str()).collect();
    assert_eq!(ids, ["b", "a"]);

    let a = &view.searches[1];
    assert_eq!(
        a.search_url,
        "https://www.celebritycruises.com/cruises?search=a"
    );
    assert_eq!(a.last_success, Some(day(2)));
    assert_eq!(a.checks, store.checks(&id("a")).expect("Readable"));
    assert_eq!(a.checks.len(), 3, "The failed check is shown too");
    assert_eq!(a.changes, store.changes(&id("a")).expect("Readable"));
    assert_eq!(a.changes.len(), 3);
    let listed: Vec<(u8, bool)> = a
        .listings
        .iter()
        .map(|l| (l.key.departure.day(), l.listed))
        .collect();
    assert_eq!(listed, [(1, true), (2, false), (3, true)]);
    let removed = &a.listings[1];
    assert_eq!(
        (removed.first_listed, removed.last_listed),
        (Some(day(1)), Some(day(1)))
    );
    assert_eq!(a.listings[0].version_seen, 2);
    assert_eq!(a.listings[2].first_listed, Some(day(2)));
}

#[test]
fn every_sailing_a_search_listed_is_shown_once_with_its_versions() {
    let store = store();
    let view = history_of(&store, &[show("a"), show("b"), show("a")]).expect("Readable");
    let keys: Vec<u8> = view
        .sailings
        .iter()
        .map(|s| s.key.departure.day())
        .collect();
    assert_eq!(
        keys,
        [1, 2, 3, 4],
        "Key order, each once, the removed one too"
    );
    for shown in &view.sailings {
        assert_eq!(
            shown.versions,
            store.versions(&shown.key).expect("Readable")
        );
    }
    assert_eq!(view.sailings[0].versions.len(), 2);
    assert_eq!(view.sailings[0].versions[1].sailing, sailing(1, "A2"));
}

#[test]
fn only_the_searches_asked_for_bring_their_sailings() {
    let view = history_of(&store(), &[show("b")]).expect("Readable");
    let keys: Vec<u8> = view
        .sailings
        .iter()
        .map(|s| s.key.departure.day())
        .collect();
    assert_eq!(keys, [4]);
}

#[test]
fn the_json_shape_is_the_one_documented() {
    let mut store = MemoryStore::new();
    record(&mut store, "b", 1, Outcome::Read(vec![sailing(4, "D1")]));
    let view = history_of(&store, &[show("b")]).expect("Readable");
    let key = json!({ "cruiseLine": "celebrity", "ship": "Celebrity Eclipse",
                      "departure": "2028-01-04" });
    assert_eq!(
        serde_json::to_value(&view).expect("It serialises"),
        json!({
            "searches": [{
                "searchUrl": "https://www.celebritycruises.com/cruises?search=b",
                "searchId": "b",
                "lastSuccess": "2026-12-01",
                "checks": [{ "day": "2026-12-01", "readAt": 1_796_119_200, "requests": 1,
                             "result": { "outcome": "read", "sailings": 1 } }],
                "listings": [{ "key": key, "listed": true, "firstListed": "2026-12-01",
                               "lastListed": "2026-12-01", "versionSeen": 1,
                               "spans": [{ "first": "2026-12-01", "last": "2026-12-01" }] }],
                "changes": [],
            }],
            "sailings": [{
                "key": key,
                "versions": [{
                    "number": 1,
                    "sailing": serde_json::to_value(sailing(4, "D1")).expect("A sailing"),
                    "firstRead": 1_796_119_200,
                    "lastRead": 1_796_119_200,
                }],
            }],
        })
    );
}

/// A store that records which of `Store`'s methods were called, and refuses every write.
struct Watching {
    inner: MemoryStore,
    calls: RefCell<Vec<&'static str>>,
}

impl Watching {
    fn called(&self, name: &'static str) {
        self.calls.borrow_mut().push(name);
    }
}

impl Store for Watching {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, MemoryError> {
        self.called("search_state");
        self.inner.search_state(search)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
        self.called("latest_versions");
        self.inner.latest_versions(keys)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, MemoryError> {
        self.called("version");
        self.inner.version(key, number)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, MemoryError> {
        self.called("check");
        self.inner.check(search, day)
    }

    fn put(&mut self, _search: &SearchId, _write: &Write) -> Result<(), MemoryError> {
        panic!("The history view MUST NOT write")
    }

    fn put_check_if_absent(
        &mut self,
        _search: &SearchId,
        _check: &CheckRecord,
    ) -> Result<bool, MemoryError> {
        panic!("The history view MUST NOT write")
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
        self.called("checks");
        self.inner.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, MemoryError> {
        self.called("changes");
        self.inner.changes(search)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, MemoryError> {
        self.called("versions");
        self.inner.versions(key)
    }
}

#[test]
fn it_reads_through_the_four_query_methods_only_and_writes_nothing() {
    // Over `store::DynamoStore` each of the four is a `Query`: the history function's role holds
    // `dynamodb:Query` alone.
    let watching = Watching {
        inner: store(),
        calls: RefCell::new(Vec::new()),
    };
    history_of(&watching, &[show("a"), show("b")]).expect("Readable");
    let mut calls = watching.calls.into_inner();
    calls.sort_unstable();
    calls.dedup();
    assert_eq!(calls, ["changes", "checks", "search_state", "versions"]);
}

#[test]
fn a_failed_read_is_the_stores_error() {
    struct Broken;
    impl Store for Broken {
        type Error = MemoryError;
        fn search_state(&self, _: &SearchId) -> Result<SearchState, MemoryError> {
            Err(MemoryError::CutOff)
        }
        fn latest_versions(
            &self,
            _: &[SailingKey],
        ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
            unreachable!()
        }
        fn version(&self, _: &SailingKey, _: u32) -> Result<Option<Version>, MemoryError> {
            unreachable!()
        }
        fn check(&self, _: &SearchId, _: Date) -> Result<Option<CheckRecord>, MemoryError> {
            unreachable!()
        }
        fn put(&mut self, _: &SearchId, _: &Write) -> Result<(), MemoryError> {
            unreachable!()
        }
        fn put_check_if_absent(
            &mut self,
            _: &SearchId,
            _: &CheckRecord,
        ) -> Result<bool, MemoryError> {
            unreachable!()
        }
        fn checks(&self, _: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
            unreachable!()
        }
        fn changes(&self, _: &SearchId) -> Result<Vec<Change>, MemoryError> {
            unreachable!()
        }
        fn versions(&self, _: &SailingKey) -> Result<Vec<Version>, MemoryError> {
            unreachable!()
        }
    }
    assert_eq!(history_of(&Broken, &[show("a")]), Err(MemoryError::CutOff));
}
