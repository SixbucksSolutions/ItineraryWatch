//! The checker run by hand's tests, over `history::MemoryStore`, `watch::MemoryWatchStore` and a
//! fake transport: no test makes a request to a cruise line or reaches AWS.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use history::{
    Attempt, AttemptClaim, AttemptStore, Change, CheckRecord, MemoryError, MemoryStore,
    SailingIdStore, SailingIds, SearchId, SearchState, Store, UtcSeconds, Uuid, Version, Write,
};
use sailing::{CruiseLine, Date, Fetch, FetchError, HttpRequest, HttpResponse, SailingKey};
use serde_json::{Value, json};
use watch::{Audience, EmailAddress, MemoryWatchStore, Recipient, Search, Watch, WatchId};

use super::{HandRequest, check_by_hand, check_by_hand_at, hand_request, list_searches};
use crate::{ErrorKind, Refused, SearchResult, SearchStore};

/// Terry's search (D2), and its id.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// A Norwegian search (docs/epics/v0.5.md).
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// 2026-12-05 10:00:00 UTC.
const FIFTH_AT_TEN: i64 = 1_796_083_200 + 4 * 86_400 + 36_000;

fn day() -> Date {
    Date::new(2026, 12, 5).expect("A real date")
}

fn clock() -> UtcSeconds {
    UtcSeconds(FIFTH_AT_TEN)
}

fn watch(id: &str, searches: &[(CruiseLine, &str)]) -> Watch {
    let searches = searches
        .iter()
        .map(|(line, url)| Search::new(*line, *url).expect("A search on its line's site"))
        .collect();
    let recipient = Recipient::new(
        EmailAddress::new("someone@example.com").expect("An address"),
        Some("Asia/Tokyo".to_owned()),
    )
    .expect("A recipient");
    Watch::new(
        WatchId::new(id).expect("An id"),
        format!("Watch {id}"),
        searches,
        Audience::Recipients(vec![recipient]),
    )
    .expect("A watch")
}

/// Terry's watch, of his Celebrity and Norwegian searches.
fn terrys_watches() -> MemoryWatchStore {
    let mut store = MemoryWatchStore::new();
    store.put_watch(watch(
        "terry",
        &[
            (CruiseLine::Celebrity, TERRY),
            (CruiseLine::Norwegian, NORWEGIAN),
        ],
    ));
    store
}

fn id_of(line: CruiseLine, url: &str) -> SearchId {
    checker::line_search_id(line, url).expect("A search its adapter reads")
}

/// A `MemoryStore` that also keeps the `META` items, and counts each attempt claimed.
#[derive(Default)]
struct Memory {
    store: MemoryStore,
    metas: BTreeMap<SearchId, (CruiseLine, String)>,
}

impl Store for Memory {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, MemoryError> {
        self.store.search_state(search)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
        self.store.latest_versions(keys)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, MemoryError> {
        self.store.version(key, number)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, MemoryError> {
        self.store.check(search, day)
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), MemoryError> {
        self.store.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, MemoryError> {
        self.store.put_check_if_absent(search, check)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
        self.store.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, MemoryError> {
        self.store.changes(search)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, MemoryError> {
        self.store.versions(key)
    }
}

impl SailingIds for Memory {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, MemoryError> {
        self.store.sailing_id(key)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, MemoryError> {
        self.store.sailing_lookup(id)
    }
}

impl SailingIdStore for Memory {
    fn put_sailing_lookup(&mut self, id: Uuid, key: &SailingKey) -> Result<bool, MemoryError> {
        self.store.put_sailing_lookup(id, key)
    }

    fn put_sailing_id(&mut self, key: &SailingKey, id: Uuid) -> Result<bool, MemoryError> {
        self.store.put_sailing_id(key, id)
    }

    fn delete_sailing_lookup(&mut self, id: Uuid) -> Result<(), MemoryError> {
        self.store.delete_sailing_lookup(id)
    }

    fn unsettled_sailing_id(key: &SailingKey) -> MemoryError {
        MemoryStore::unsettled_sailing_id(key)
    }
}

impl SearchStore for Memory {
    fn put_search(
        &mut self,
        search: &SearchId,
        cruise_line: CruiseLine,
        search_url: &str,
    ) -> Result<(), MemoryError> {
        self.metas
            .insert(search.clone(), (cruise_line, search_url.to_owned()));
        Ok(())
    }
}

impl AttemptStore for Memory {
    fn claim_attempt(&mut self, attempt: &Attempt) -> Result<AttemptClaim, MemoryError> {
        self.store.claim_attempt(attempt)
    }

    fn attempt(&self, search: &SearchId, day: Date) -> Result<Option<Attempt>, MemoryError> {
        self.store.attempt(search, day)
    }
}

/// A fake transport that serves the rehearsal's step 1 and counts its requests, or panics.
#[derive(Clone)]
struct Fake {
    body: Option<Vec<u8>>,
    calls: Arc<AtomicUsize>,
}

impl Fake {
    fn serving() -> Self {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/celebrity/rehearsal/step-1-baseline.json");
        Self {
            body: Some(std::fs::read(path).expect("The fixture")),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn never() -> Self {
        Self {
            body: None,
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Fetch for Fake {
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let Some(body) = &self.body else {
            panic!("A request was made, and this test MUST make none");
        };
        Ok(http::Response::builder()
            .status(200)
            .header("content-type", "application/json; charset=utf-8")
            .body(body.clone())
            .expect("A valid response"))
    }
}

// The payload.

#[test]
fn a_run_by_hands_two_payloads_are_read() {
    assert_eq!(
        hand_request(&json!({ "list": "searches" })),
        Ok(HandRequest::List)
    );
    assert_eq!(
        hand_request(&json!({ "searchId": TERRY_ID })),
        Ok(HandRequest::Check(SearchId::new(TERRY_ID).expect("An id")))
    );
}

#[test]
fn every_other_payload_is_refused_with_a_sentence_that_repeats_none_of_it() {
    let secret = "zz-secret-zz";
    for payload in [
        json!({ "search": 0 }),
        json!({}),
        json!([]),
        json!(null),
        json!(secret),
        json!({ "list": secret }),
        json!({ "list": "searches", "searchId": TERRY_ID }),
        json!({ "searchId": secret }),
        json!({ "searchId": TERRY_ID.to_uppercase() }),
        json!({ "searchId": 7 }),
        json!({ secret: TERRY_ID }),
    ] {
        let refused = hand_request(&payload).expect_err("Refused");
        assert!(matches!(refused, Refused::Payload(_)), "{payload}");
        let sentence = refused.to_string();
        assert!(!sentence.contains(secret), "{sentence}");
        assert!(!sentence.contains(TERRY_ID), "{sentence}");
    }
}

// The listing.

#[test]
fn the_listing_gives_each_of_the_days_searches_by_id_and_line_and_no_url() {
    let list = list_searches(&terrys_watches()).expect("The watches are read");
    let mut expected = vec![
        (id_of(CruiseLine::Celebrity, TERRY), CruiseLine::Celebrity),
        (
            id_of(CruiseLine::Norwegian, NORWEGIAN),
            CruiseLine::Norwegian,
        ),
    ];
    expected.sort();
    let listed: Vec<(SearchId, CruiseLine)> = list
        .searches
        .iter()
        .map(|search| (search.search_id.clone(), search.cruise_line))
        .collect();
    assert_eq!(listed, expected, "In the order of their ids");
    let answer = serde_json::to_value(&list).expect("JSON");
    assert_eq!(
        answer["searches"][0]
            .as_object()
            .expect("An object")
            .keys()
            .collect::<Vec<_>>(),
        ["cruiseLine", "searchId"]
    );
    assert!(!answer.to_string().contains("https://"), "{answer}");
}

#[test]
fn no_watch_lists_no_search() {
    let list = list_searches(&MemoryWatchStore::new()).expect("The watches are read");
    assert_eq!(
        serde_json::to_value(&list).expect("JSON"),
        json!({ "searches": [] })
    );
}

// The check.

#[test]
fn a_check_by_hand_claims_nothing_and_counts_as_the_days_check() {
    let watches = terrys_watches();
    let mut store = Memory::default();
    let fake = Fake::serving();
    let id = id_of(CruiseLine::Celebrity, TERRY);
    let response = check_by_hand(
        &watches,
        &mut store,
        &id,
        day(),
        {
            let fake = fake.clone();
            move |line| {
                assert_eq!(line, CruiseLine::Celebrity);
                Ok::<_, FetchError>(fake)
            }
        },
        &clock,
    )
    .expect("The search is held");
    assert_eq!(response.day, day());
    assert_eq!(response.search_id.as_str(), TERRY_ID);
    assert_eq!(response.searches.len(), 1);
    assert_eq!(response.searches[0].search_url, TERRY);
    assert!(matches!(
        response.searches[0].result,
        SearchResult::Checked { .. }
    ));
    assert_eq!(fake.calls(), 1);
    assert_eq!(
        store.attempt(&id, day()),
        Ok(None),
        "No attempt is claimed (D108)"
    );
    assert!(
        store.check(&id, day()).expect("Read").is_some(),
        "The check is stored"
    );
    assert_eq!(
        store.metas.get(&id),
        Some(&(CruiseLine::Celebrity, TERRY.to_owned()))
    );
    // A second run by hand that day is refused by the check routine, with no request.
    let again = check_by_hand(
        &watches,
        &mut store,
        &id,
        day(),
        |_| Ok::<_, FetchError>(Fake::never()),
        &clock,
    )
    .expect("The search is held");
    assert_eq!(again.searches[0].result, SearchResult::AlreadyChecked);
}

#[test]
fn a_search_no_watch_holds_is_not_checked() {
    let mut store = Memory::default();
    let never = Fake::never();
    let refused = check_by_hand(
        &terrys_watches(),
        &mut store,
        &SearchId::new("0".repeat(64)).expect("An id"),
        day(),
        {
            let never = never.clone();
            move |_| Ok::<_, FetchError>(never)
        },
        &clock,
    )
    .expect_err("Not held");
    assert!(
        refused.0.starts_with("No watch holds search 0000"),
        "{refused}"
    );
    assert_eq!(never.calls(), 0);
    assert!(store.metas.is_empty(), "Nothing is written");
}

#[tokio::test]
async fn a_check_by_hand_runs_on_the_blocking_pool_for_the_day_the_clock_reads() {
    let fake = Fake::serving();
    let response = check_by_hand_at(
        terrys_watches(),
        Memory::default(),
        SearchId::new(TERRY_ID).expect("An id"),
        {
            let fake = fake.clone();
            move |_| Ok::<_, FetchError>(fake)
        },
        clock,
    )
    .await
    .expect("Checked");
    assert_eq!(response.day, day());
    let answer: Value = serde_json::to_value(&response).expect("JSON");
    assert_eq!(answer["searchId"], TERRY_ID);
    assert_eq!(answer["searches"][0]["outcome"], "checked");
    assert!(answer.get("searchIndex").is_none());
}

#[tokio::test]
async fn a_check_by_hand_that_panics_is_a_stopped_error() {
    let response = check_by_hand_at(
        terrys_watches(),
        Memory::default(),
        SearchId::new(TERRY_ID).expect("An id"),
        |_| -> Result<Fake, FetchError> { panic!("A panic in the check") },
        clock,
    )
    .await
    .expect("Answered");
    assert!(matches!(
        &response.searches[0].result,
        SearchResult::Error {
            kind: ErrorKind::Stopped,
            ..
        }
    ));
}

#[tokio::test]
async fn a_check_by_hand_refusals_check_nothing() {
    let never = Fake::never();
    let unheld = check_by_hand_at(
        terrys_watches(),
        Memory::default(),
        SearchId::new("f".repeat(64)).expect("An id"),
        {
            let never = never.clone();
            move |_| Ok::<_, FetchError>(never)
        },
        clock,
    )
    .await;
    assert!(matches!(unheld, Err(Refused::Payload(_))), "{unheld:?}");
    let early = check_by_hand_at(
        terrys_watches(),
        Memory::default(),
        SearchId::new(TERRY_ID).expect("An id"),
        {
            let never = never.clone();
            move |_| Ok::<_, FetchError>(never)
        },
        || UtcSeconds(-1),
    )
    .await;
    assert_eq!(early, Err(Refused::Clock));
    assert_eq!(never.calls(), 0);
}
