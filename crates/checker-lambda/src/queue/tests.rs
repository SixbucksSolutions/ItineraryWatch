//! The checker's SQS path tests, over `history::MemoryStore`, `watch::MemoryWatchStore`, a fake
//! transport and a fake [`Invoker`]: no test makes a request to a cruise line or reaches AWS.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use history::{
    Attempt, AttemptClaim, AttemptStore, Change, CheckRecord, MemoryError, MemoryStore,
    SailingIdStore, SailingIds, SearchId, SearchState, Store, UtcSeconds, Uuid, Version, Write,
};
use sailing::{CruiseLine, Date, Fetch, FetchError, HttpRequest, HttpResponse, SailingKey};
use serde_json::{Value, json};
use watch::{Audience, EmailAddress, MemoryWatchStore, Recipient, Search, Watch, WatchId};

use super::{
    Invoker, LambdaInvoker, NOTIFIER_VARIABLE, NotifierStep, QueuedOutcome, QueuedResponse,
    check_queued, check_queued_at, is_queue_event, lambda_config, queue_config_from, queued_search,
    queued_sent_at,
};
use crate::{ErrorKind, Refused, SearchResult, SearchStore, TABLE_VARIABLE, check_one};

/// The searches' variable the checker read before E0.7-T04-S01, which no path reads now.
const SEARCHES_VARIABLE: &str = "ITINERARYWATCH_SEARCHES";

/// Terry's search (D2), and its id.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// Another Celebrity search, with filters of its own.
const OTHER: &str = "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";

/// The rehearsal's step 1, the recorded response (`fixtures/celebrity/rehearsal/`).
const STEP_1: &str = "rehearsal/step-1-baseline.json";

/// 2026-12-03 10:00:00 UTC, as whole seconds since the epoch.
const THIRD_AT_TEN: i64 = 1_796_083_200 + 2 * 86_400 + 36_000;

fn day() -> Date {
    Date::new(2026, 12, 3).expect("A real date")
}

fn clock() -> UtcSeconds {
    UtcSeconds(THIRD_AT_TEN)
}

/// The id of the Celebrity search at `url`.
fn id_of(url: &str) -> SearchId {
    checker::line_search_id(CruiseLine::Celebrity, url).expect("A search its adapter reads")
}

/// The day's search at `url`, as `checker::days_searches` gives it.
fn day_search(url: &str) -> checker::DaySearch {
    checker::DaySearch {
        id: id_of(url),
        cruise_line: CruiseLine::Celebrity,
        url: url.to_owned(),
    }
}

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// A watch `id` holding one Celebrity search at `url`, and one recipient at `example.com`.
fn watch(id: &str, url: &str) -> Watch {
    let search = Search::new(CruiseLine::Celebrity, url).expect("A search on its line's site");
    let recipient = Recipient::new(
        EmailAddress::new("someone@example.com").expect("An address"),
        Some("Asia/Tokyo".to_owned()),
    )
    .expect("A recipient");
    Watch::new(
        WatchId::new(id).expect("An id"),
        format!("Watch {id}"),
        vec![search],
        Audience::Recipients(vec![recipient]),
    )
    .expect("A watch")
}

/// The watches of Terry's search and another.
fn two_searches() -> MemoryWatchStore {
    let mut store = MemoryWatchStore::new();
    store.put_watch(watch("terry", TERRY));
    store.put_watch(watch("other", OTHER));
    store
}

/// The events a [`Memory`] saw, in order, shared with the test.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<&'static str>>>);

impl Log {
    fn push(&self, event: &'static str) {
        self.0.lock().expect("Not poisoned").push(event);
    }

    fn events(&self) -> Vec<&'static str> {
        self.0.lock().expect("Not poisoned").clone()
    }

    fn clear(&self) {
        self.0.lock().expect("Not poisoned").clear();
    }
}

/// A `MemoryStore` that also keeps the `META` items, logs each write, and can be told to refuse
/// the `META` item.
#[derive(Default)]
struct Memory {
    store: MemoryStore,
    metas: BTreeMap<SearchId, (CruiseLine, String)>,
    log: Log,
    refuse_meta: bool,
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
        self.log.push("put");
        self.store.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, MemoryError> {
        self.log.push("check");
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
        if self.refuse_meta {
            return Err(MemoryError::CutOff);
        }
        self.log.push("meta");
        self.metas
            .insert(search.clone(), (cruise_line, search_url.to_owned()));
        Ok(())
    }
}

impl AttemptStore for Memory {
    fn claim_attempt(&mut self, attempt: &Attempt) -> Result<AttemptClaim, MemoryError> {
        let claim = self.store.claim_attempt(attempt)?;
        if claim == AttemptClaim::Claimed {
            self.log.push("claim");
        }
        Ok(claim)
    }

    fn attempt(&self, search: &SearchId, day: Date) -> Result<Option<Attempt>, MemoryError> {
        self.store.attempt(search, day)
    }
}

/// What a fake transport does with every request.
#[derive(Clone)]
enum Answer {
    /// A `200` with this JSON body.
    Body(Vec<u8>),
    /// No response, as a failed connection gives.
    Fail,
    /// A panic: the test says no request MUST be made.
    Never,
}

/// A fake transport that counts its requests, shared with the test.
#[derive(Clone)]
struct Fake {
    answer: Answer,
    calls: Arc<AtomicUsize>,
}

impl Fake {
    fn new(answer: Answer) -> Self {
        Self {
            answer,
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn serving() -> Self {
        Self::new(Answer::Body(fixture(STEP_1)))
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Fetch for Fake {
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.answer {
            Answer::Body(body) => Ok(http::Response::builder()
                .status(200)
                .header("content-type", "application/json; charset=utf-8")
                .header("server", "istio-envoy")
                .body(body.clone())
                .expect("A valid response")),
            Answer::Fail => Err(FetchError("No network in a unit test".to_owned())),
            Answer::Never => panic!("A request was made, and this message MUST make none"),
        }
    }
}

/// A fake notifier invoker: it counts its invocations and fails with a code when told to.
#[derive(Clone, Default)]
struct FakeInvoker {
    calls: Arc<AtomicUsize>,
    fail_with: Option<&'static str>,
}

impl FakeInvoker {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Invoker for FakeInvoker {
    fn invoke_notifier(&self) -> Result<(), String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.fail_with.map_or(Ok(()), |code| Err(code.to_owned()))
    }
}

/// One delivery of the message naming `url`'s search, with `fetch`, to the stores and the notifier
/// `invoker`, if it is set.
fn deliver(
    watches: &MemoryWatchStore,
    store: &mut Memory,
    url: &str,
    fetch: &Fake,
    invoker: Option<&FakeInvoker>,
) -> QueuedResponse {
    let fetch = fetch.clone();
    check_queued(
        watches,
        store,
        &id_of(url),
        day(),
        move |_| Ok::<_, FetchError>(fetch),
        &clock,
        invoker.map(|invoker| invoker as &dyn Invoker),
    )
}

/// An SQS event of one record whose body is `body`.
fn event(body: &str) -> Value {
    json!({ "Records": [ {
        "messageId": "00000000-0000-0000-0000-000000000000",
        "receiptHandle": "not-a-real-handle",
        "body": body,
        "attributes": { "ApproximateReceiveCount": "1", "MessageGroupId": "celebrity" },
        "eventSource": "aws:sqs",
        "awsRegion": "eu-central-1",
    } ] })
}

fn body_of(id: &str) -> String {
    json!({ "searchId": id }).to_string()
}

// The event.

#[test]
fn an_sqs_event_is_told_from_a_run_by_hands_payload() {
    assert!(is_queue_event(&event(&body_of(TERRY_ID))));
    assert!(is_queue_event(&json!({ "Records": [] })));
    assert!(!is_queue_event(&json!({ "search": 0 })));
    assert!(!is_queue_event(&json!({ "searchId": TERRY_ID })));
    assert!(!is_queue_event(&json!({ "list": "searches" })));
    assert!(!is_queue_event(&json!({})));
    assert!(!is_queue_event(&json!([])));
    assert!(!is_queue_event(&json!(null)));
}

#[test]
fn one_sqs_record_naming_a_search_by_its_id_is_read() {
    assert_eq!(
        queued_search(&event(&body_of(TERRY_ID))),
        Ok(SearchId::new(TERRY_ID).expect("An id"))
    );
    // Whatever else SQS puts in a record is not read.
    let mut plain = event(&body_of(TERRY_ID));
    plain["Records"][0]
        .as_object_mut()
        .expect("An object")
        .remove("attributes");
    assert!(queued_search(&plain).is_ok());
}

#[test]
fn every_other_event_is_refused_with_a_sentence_that_repeats_none_of_it() {
    let record = |body: Value| json!({ "Records": [ { "eventSource": "aws:sqs", "body": body } ] });
    let mut other_source = event(&body_of(TERRY_ID));
    other_source["Records"][0]["eventSource"] = json!("aws:sns");
    let mut no_source = event(&body_of(TERRY_ID));
    no_source["Records"][0]
        .as_object_mut()
        .expect("An object")
        .remove("eventSource");
    let two = {
        let one = event(&body_of(TERRY_ID))["Records"][0].clone();
        json!({ "Records": [one.clone(), one] })
    };
    let bad: Vec<Value> = vec![
        json!(null),
        json!([]),
        json!("Records"),
        json!({ "Records": null }),
        json!({ "Records": {} }),
        json!({ "Records": [] }),
        json!({ "Records": [1] }),
        json!({ "Records": [[]] }),
        two,
        other_source,
        no_source,
        json!({ "Records": [ { "eventSource": "aws:sqs" } ] }),
        record(json!(1)),
        record(json!(null)),
        record(json!("")),
        record(json!("not json zz-body")),
        record(json!("[]")),
        record(json!("\"zz-body\"")),
        record(json!("{}")),
        record(json!(body_of(&TERRY_ID.to_uppercase()))),
        record(json!(body_of(&TERRY_ID[1..]))),
        record(json!(body_of(&format!("{TERRY_ID}0")))),
        record(json!(body_of("zz-body"))),
        record(json!(r#"{"searchId":1}"#)),
        record(json!(r#"{"searchId":null}"#)),
        record(json!(r#"{"search":"x"}"#)),
        record(json!(format!(r#"{{"searchId":"{TERRY_ID}","zz-body":1}}"#))),
        record(json!(format!(r#"{{"searchId":["{TERRY_ID}"]}}"#))),
        json!({ "Records": [ { "eventSource": "aws:sqs", "body": body_of(TERRY_ID) } ], "zz-event": 1 }),
    ];
    for payload in bad {
        let refused = queued_search(&payload).expect_err("Refused");
        assert!(matches!(refused, Refused::Payload(_)), "{refused}");
        let text = refused.to_string();
        assert!(
            text.starts_with("The invocation's payload is refused"),
            "{text}"
        );
        for held in ["zz-body", "zz-event", TERRY_ID] {
            assert!(!text.contains(held), "{text}");
        }
    }
}

// The configuration.

fn variables(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

#[test]
fn the_queue_path_needs_the_table_alone_and_not_the_searches() {
    let config = queue_config_from(variables(&[(TABLE_VARIABLE, "itinerarywatch-data")]))
        .expect("The table is enough");
    assert_eq!(config.table, "itinerarywatch-data");
    assert_eq!(config.notifier, None);
    assert_eq!(
        queue_config_from(variables(&[(SEARCHES_VARIABLE, "[]")])),
        Err(Refused::Missing(TABLE_VARIABLE))
    );
    // Whatever the searches variable holds, even nonsense, it is ignored.
    let config = queue_config_from(variables(&[
        (TABLE_VARIABLE, "itinerarywatch-data"),
        (SEARCHES_VARIABLE, "not json"),
    ]))
    .expect("Ignored");
    assert_eq!(config.notifier, None);
}

#[test]
fn the_notifiers_name_is_optional_and_checked_and_never_in_a_refusal() {
    let config = queue_config_from(variables(&[
        (TABLE_VARIABLE, "itinerarywatch-data"),
        (NOTIFIER_VARIABLE, "itinerarywatch-notifier"),
    ]))
    .expect("A configuration");
    assert_eq!(config.notifier.as_deref(), Some("itinerarywatch-notifier"));
    for bad in ["", "has space", "a:b", "x/y", &"n".repeat(65), "zz-secret!"] {
        let refused = queue_config_from(variables(&[
            (TABLE_VARIABLE, "itinerarywatch-data"),
            (NOTIFIER_VARIABLE, bad),
        ]))
        .expect_err("Refused");
        assert!(
            matches!(&refused, Refused::Malformed { variable, .. } if *variable == NOTIFIER_VARIABLE),
            "{refused:?}"
        );
        if !bad.is_empty() {
            assert!(!refused.to_string().contains(bad), "{refused}");
        }
    }
}

// A message that names no search of the day's, or one attempted already.

#[test]
fn a_message_naming_an_id_no_watch_holds_is_dropped_unread_and_unclaimed() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    let never = Fake::new(Answer::Never);
    let unknown = "0".repeat(64);
    let response = check_queued(
        &watches,
        &mut store,
        &SearchId::new(&unknown).expect("An id"),
        day(),
        |_| Ok::<_, FetchError>(never.clone()),
        &clock,
        Some(&invoker),
    );
    assert_eq!(response.outcome, QueuedOutcome::Dropped);
    assert_eq!(response.search, None);
    assert_eq!(response.error, None);
    assert_eq!(response.notifier, NotifierStep::NotAsked);
    assert!(!response.failed());
    assert_eq!(never.calls(), 0);
    assert_eq!(invoker.calls(), 0);
    assert_eq!(store.log.events(), Vec::<&str>::new(), "No write at all");
    assert_eq!(store.store.writes(), 0);
    assert_eq!(store.metas, BTreeMap::new());
    assert_eq!(store.attempt(&id_of(OTHER), day()), Ok(None));
}

#[test]
fn a_search_that_left_every_watch_is_dropped_with_its_history_untouched() {
    let mut watches = two_searches();
    let mut store = Memory::default();
    deliver(&watches, &mut store, OTHER, &Fake::serving(), None);
    // Its watch is gone; the history is kept (D10) and the message is dropped on the next day.
    watches = MemoryWatchStore::new();
    watches.put_watch(watch("terry", TERRY));
    let before = store.store.writes();
    let response = deliver(&watches, &mut store, OTHER, &Fake::new(Answer::Never), None);
    assert_eq!(response.outcome, QueuedOutcome::Dropped);
    assert_eq!(store.store.writes(), before);
}

#[test]
fn a_lost_claim_reads_nothing_more() {
    let watches = two_searches();
    let mut store = Memory::default();
    let claim = checker::claim_attempt(&mut store, &day_search(TERRY), day(), &clock);
    assert_eq!(claim, Ok(AttemptClaim::Claimed));
    store.log.clear();
    let never = Fake::new(Answer::Never);
    let invoker = FakeInvoker::default();
    let response = deliver(&watches, &mut store, TERRY, &never, Some(&invoker));
    assert_eq!(response.outcome, QueuedOutcome::AlreadyAttempted);
    assert_eq!(response.search, None);
    assert!(!response.failed());
    assert_eq!(never.calls(), 0);
    assert_eq!(invoker.calls(), 0);
    assert_eq!(
        store.log.events(),
        Vec::<&str>::new(),
        "Nothing written, no META item"
    );
    assert_eq!(store.metas, BTreeMap::new());
    assert_eq!(store.checks(&id_of(TERRY)), Ok(vec![]));
}

#[test]
fn a_second_delivery_of_one_message_reads_nothing() {
    let watches = two_searches();
    let mut store = Memory::default();
    let first = Fake::serving();
    let response = deliver(&watches, &mut store, TERRY, &first, None);
    assert_eq!(response.outcome, QueuedOutcome::Checked);
    assert_eq!(first.calls(), 1);
    let never = Fake::new(Answer::Never);
    let again = deliver(&watches, &mut store, TERRY, &never, None);
    assert_eq!(again.outcome, QueuedOutcome::AlreadyAttempted);
    assert_eq!(never.calls(), 0);
    assert_eq!(store.checks(&id_of(TERRY)).expect("Checks").len(), 1);
}

// The order.

#[test]
fn the_attempt_is_claimed_then_the_meta_item_put_and_the_check_item_written_last() {
    let watches = two_searches();
    let mut store = Memory::default();
    let response = deliver(&watches, &mut store, TERRY, &Fake::serving(), None);
    assert_eq!(response.outcome, QueuedOutcome::Checked);
    let log = store.log.events();
    assert_eq!(log.first(), Some(&"claim"), "{log:?}");
    assert_eq!(log.get(1), Some(&"meta"), "{log:?}");
    assert_eq!(
        log.last(),
        Some(&"check"),
        "The commit point is last: {log:?}"
    );
    assert_eq!(log.iter().filter(|event| **event == "claim").count(), 1);
    assert_eq!(log.iter().filter(|event| **event == "check").count(), 1);
    assert_eq!(
        store.metas.get(&id_of(TERRY)),
        Some(&(CruiseLine::Celebrity, TERRY.to_owned()))
    );
    assert_eq!(
        store
            .attempt(&id_of(TERRY), day())
            .expect("Read")
            .map(|a| a.claimed_at),
        Some(clock())
    );
}

#[test]
fn the_search_is_checked_as_a_run_by_hand_checks_it() {
    let watches = two_searches();
    let mut queued = Memory::default();
    let response = deliver(&watches, &mut queued, TERRY, &Fake::serving(), None);
    let mut by_hand = Memory::default();
    let search = crate::Search {
        url: TERRY.to_owned(),
        id: id_of(TERRY),
        cruise_line: CruiseLine::Celebrity,
    };
    let result = check_one(
        &mut by_hand,
        &search,
        Ok::<_, FetchError>(Fake::serving()),
        day(),
        &clock,
    );
    let outcome = response.search.expect("A check ran");
    assert_eq!(outcome.result, result);
    assert_eq!(outcome.search_url, TERRY);
    assert_eq!(outcome.search_id.as_str(), TERRY_ID);
    assert_eq!(queued.checks(&id_of(TERRY)), by_hand.checks(&id_of(TERRY)));
}

// The notifier.

#[test]
fn the_notifier_is_invoked_exactly_when_the_days_last_search_is_stored() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    let first = deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    assert_eq!(first.outcome, QueuedOutcome::Checked);
    assert_eq!(first.notifier, NotifierStep::NotDone);
    assert_eq!(invoker.calls(), 0, "Another search has no check yet");
    let last = deliver(
        &watches,
        &mut store,
        OTHER,
        &Fake::serving(),
        Some(&invoker),
    );
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(last.notifier, NotifierStep::Invoked);
    assert_eq!(last.notifier_error, None);
    assert_eq!(invoker.calls(), 1);
}

#[test]
fn a_failed_read_is_a_stored_check_and_counts() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::new(Answer::Fail),
        Some(&invoker),
    );
    let last = deliver(
        &watches,
        &mut store,
        OTHER,
        &Fake::new(Answer::Fail),
        Some(&invoker),
    );
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(last.notifier, NotifierStep::Invoked);
    assert_eq!(invoker.calls(), 1);
}

#[test]
fn the_notifier_is_not_invoked_when_its_variable_is_unset() {
    let watches = two_searches();
    let mut store = Memory::default();
    deliver(&watches, &mut store, TERRY, &Fake::serving(), None);
    let last = deliver(&watches, &mut store, OTHER, &Fake::serving(), None);
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(last.notifier, NotifierStep::NotConfigured);
    assert_eq!(last.notifier_error, None);
}

#[test]
fn a_check_made_by_hand_counts_toward_the_days_last_and_never_invokes_the_notifier() {
    let watches = two_searches();
    let mut store = Memory::default();
    // A run by hand's check: no claim, no notifier, and it counts as a check.
    let by_hand = crate::Search {
        url: OTHER.to_owned(),
        id: id_of(OTHER),
        cruise_line: CruiseLine::Celebrity,
    };
    let result = check_one(
        &mut store,
        &by_hand,
        Ok::<_, FetchError>(Fake::serving()),
        day(),
        &clock,
    );
    assert!(matches!(result, SearchResult::Checked { .. }));
    assert_eq!(store.attempt(&id_of(OTHER), day()), Ok(None), "No claim");
    let invoker = FakeInvoker::default();
    assert_eq!(invoker.calls(), 0, "A run by hand has no invoker at all");
    let last = deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    assert_eq!(last.notifier, NotifierStep::Invoked);
    assert_eq!(invoker.calls(), 1);
}

#[test]
fn a_check_this_invocation_did_not_store_does_not_ask_for_the_notifier() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    deliver(
        &watches,
        &mut store,
        OTHER,
        &Fake::serving(),
        Some(&invoker),
    );
    assert_eq!(invoker.calls(), 1);
    // A search whose check was stored by hand before its message came, with no attempt claimed:
    // the claim is won, the check is refused as already made, and nothing was stored here.
    let mut store = Memory::default();
    let by_hand = crate::Search {
        url: TERRY.to_owned(),
        id: id_of(TERRY),
        cruise_line: CruiseLine::Celebrity,
    };
    check_one(
        &mut store,
        &by_hand,
        Ok::<_, FetchError>(Fake::serving()),
        day(),
        &clock,
    );
    let invoker = FakeInvoker::default();
    let never = Fake::new(Answer::Never);
    let response = deliver(&watches, &mut store, TERRY, &never, Some(&invoker));
    assert_eq!(response.outcome, QueuedOutcome::AlreadyChecked);
    assert_eq!(response.notifier, NotifierStep::NotAsked);
    assert_eq!(never.calls(), 0);
    assert_eq!(invoker.calls(), 0);
}

/// The watches `pairs` names, each an id and its one Celebrity search's URL.
fn watches_of(pairs: &[(&str, &str)]) -> MemoryWatchStore {
    let mut store = MemoryWatchStore::new();
    for (id, url) in pairs {
        store.put_watch(watch(id, url));
    }
    store
}

/// Watches that change after their first read, as a watch written while a search is being read
/// would: the first read gives `first`, every later one `then`. It only reads.
struct Changing {
    first: MemoryWatchStore,
    then: MemoryWatchStore,
    reads: AtomicUsize,
}

impl watch::WatchStore for Changing {
    type Error = watch::MemoryWatchError;

    fn watches(&self) -> Result<Vec<Result<Watch, watch::UnreadableWatch>>, Self::Error> {
        if self.reads.fetch_add(1, Ordering::SeqCst) == 0 {
            self.first.watches()
        } else {
            self.then.watches()
        }
    }

    fn owner(&self) -> Result<Option<watch::Owner>, Self::Error> {
        unreachable!("The checker reads no owner")
    }

    fn claim_day(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<watch::Claim, Self::Error> {
        unreachable!("The checker writes no watch")
    }

    fn record_result(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _result: &watch::DayResult,
    ) -> Result<watch::ResultWrite, Self::Error> {
        unreachable!("The checker writes no watch")
    }

    fn claim_owner_day(
        &mut self,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<watch::OwnerClaim, Self::Error> {
        unreachable!("The checker writes no watch")
    }

    fn record_owner_result(
        &mut self,
        _day: Date,
        _result: &watch::DayResult,
    ) -> Result<watch::ResultWrite, Self::Error> {
        unreachable!("The checker writes no watch")
    }

    fn alert_state(&self, _search: &SearchId) -> Result<Option<watch::AlertState>, Self::Error> {
        unreachable!("The checker reads no alert state")
    }

    fn put_alert_state(
        &mut self,
        _search: &SearchId,
        _state: &watch::AlertState,
    ) -> Result<(), Self::Error> {
        unreachable!("The checker writes no alert state")
    }
}

#[test]
fn a_search_added_while_the_last_was_read_keeps_the_day_from_being_done() {
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches_of(&[("terry", TERRY), ("other", OTHER)]),
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    // A third search joins a watch while OTHER's read runs: the day is read again after OTHER's
    // check is stored, so the third, with no check yet, keeps it from being done.
    let added = "https://www.celebritycruises.com/cruises?search=nights:5|visiting:BERM";
    let watches = Changing {
        first: two_searches(),
        then: watches_of(&[("terry", TERRY), ("other", OTHER), ("added", added)]),
        reads: AtomicUsize::new(0),
    };
    let last = check_queued(
        &watches,
        &mut store,
        &id_of(OTHER),
        day(),
        |_| Ok::<_, FetchError>(Fake::serving()),
        &clock,
        Some(&invoker as &dyn Invoker),
    );
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(
        watches.reads.load(Ordering::SeqCst),
        2,
        "Read again after the check"
    );
    assert_eq!(last.notifier, NotifierStep::NotDone);
    assert_eq!(invoker.calls(), 0);
}

#[test]
fn a_failed_invoke_is_answered_and_is_no_error_of_the_invocation() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker {
        fail_with: Some("AccessDeniedException"),
        ..FakeInvoker::default()
    };
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    let last = deliver(
        &watches,
        &mut store,
        OTHER,
        &Fake::serving(),
        Some(&invoker),
    );
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(last.notifier, NotifierStep::InvokeFailed);
    assert_eq!(
        last.notifier_error.as_deref(),
        Some("AccessDeniedException")
    );
    assert!(!last.failed(), "The backstop schedule covers the day");
    assert_eq!(invoker.calls(), 1);
}

// Errors.

#[test]
fn a_check_that_ends_in_an_error_fails_the_invocation_and_asks_for_no_notifier() {
    let watches = two_searches();
    let mut store = Memory {
        refuse_meta: true,
        ..Memory::default()
    };
    let invoker = FakeInvoker::default();
    let never = Fake::new(Answer::Never);
    let response = deliver(&watches, &mut store, TERRY, &never, Some(&invoker));
    assert_eq!(response.outcome, QueuedOutcome::Error);
    assert!(response.failed());
    assert_eq!(response.notifier, NotifierStep::NotAsked);
    let error = response.error.as_ref().expect("An error");
    assert_eq!(error.kind, ErrorKind::Store);
    assert!(
        error.error.starts_with("The store failed: "),
        "{}",
        error.error
    );
    assert_eq!(never.calls(), 0);
    assert_eq!(invoker.calls(), 0);
}

#[test]
fn a_client_that_cannot_be_built_is_an_error_after_the_claim() {
    let watches = two_searches();
    let mut store = Memory::default();
    let response = check_queued(
        &watches,
        &mut store,
        &id_of(TERRY),
        day(),
        |_| Err::<Fake, _>(FetchError("The HTTP client could not be built".to_owned())),
        &clock,
        None,
    );
    assert_eq!(response.outcome, QueuedOutcome::Error);
    assert_eq!(
        response.error.map(|error| error.kind),
        Some(ErrorKind::Client)
    );
}

// The answer.

#[test]
fn the_answer_is_written_as_the_crate_documents_it() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    let checked = serde_json::to_value(deliver(
        &watches,
        &mut store,
        OTHER,
        &Fake::serving(),
        Some(&invoker),
    ))
    .expect("JSON");
    let keys: Vec<&String> = checked.as_object().expect("An object").keys().collect();
    assert_eq!(
        keys,
        ["day", "error", "notifier", "outcome", "search", "searchId"]
    );
    assert_eq!(checked["day"], "2026-12-03");
    assert_eq!(checked["outcome"], "checked");
    assert_eq!(checked["notifier"], "invoked");
    assert_eq!(checked["error"], Value::Null);
    assert_eq!(checked["searchId"], id_of(OTHER).as_str());
    assert_eq!(checked["search"]["outcome"], "checked");
    assert_eq!(checked["search"]["searchUrl"], OTHER);

    let dropped = serde_json::to_value(deliver(
        &MemoryWatchStore::new(),
        &mut store,
        OTHER,
        &Fake::new(Answer::Never),
        None,
    ))
    .expect("JSON");
    assert_eq!(
        dropped,
        json!({
            "day": "2026-12-03", "searchId": id_of(OTHER).as_str(), "outcome": "dropped",
            "search": null, "error": null, "notifier": "not_asked",
        })
    );

    let failed = serde_json::to_value(QueuedResponse {
        notifier: NotifierStep::InvokeFailed,
        notifier_error: Some("timeout".to_owned()),
        ..deliver_dropped()
    })
    .expect("JSON");
    assert_eq!(failed["notifier"], "invoke_failed");
    assert_eq!(failed["notifierError"], "timeout");
}

fn deliver_dropped() -> QueuedResponse {
    let mut store = Memory::default();
    deliver(
        &MemoryWatchStore::new(),
        &mut store,
        OTHER,
        &Fake::new(Answer::Never),
        None,
    )
}

#[test]
fn each_name_is_as_on_the_wire() {
    for (outcome, name) in [
        (QueuedOutcome::Stale, "stale"),
        (QueuedOutcome::Dropped, "dropped"),
        (QueuedOutcome::AlreadyAttempted, "already_attempted"),
        (QueuedOutcome::Checked, "checked"),
        (QueuedOutcome::AlreadyChecked, "already_checked"),
        (QueuedOutcome::NotAfterLastSuccess, "not_after_last_success"),
        (QueuedOutcome::Error, "error"),
    ] {
        assert_eq!(outcome.name(), name);
        assert_eq!(serde_json::to_value(outcome).expect("JSON"), json!(name));
    }
    for (step, name) in [
        (NotifierStep::NotAsked, "not_asked"),
        (NotifierStep::NotConfigured, "not_configured"),
        (NotifierStep::NotDone, "not_done"),
        (NotifierStep::DayOver, "day_over"),
        (NotifierStep::Invoked, "invoked"),
        (NotifierStep::InvokeFailed, "invoke_failed"),
        (NotifierStep::ReadFailed, "read_failed"),
    ] {
        assert_eq!(step.name(), name);
        assert_eq!(serde_json::to_value(step).expect("JSON"), json!(name));
    }
}

// On the blocking pool.

#[tokio::test]
async fn the_invocation_runs_on_the_blocking_pool_for_the_day_the_clock_reads() {
    let fake = Fake::serving();
    let invoker = FakeInvoker::default();
    let response = check_queued_at(
        two_searches(),
        Memory::default(),
        id_of(TERRY),
        None,
        {
            let fake = fake.clone();
            move |line| {
                assert_eq!(line, CruiseLine::Celebrity);
                Ok::<_, FetchError>(fake)
            }
        },
        clock,
        Some(invoker.clone()),
    )
    .await
    .expect("The clock reads a day");
    assert_eq!(response.day, day());
    assert_eq!(response.outcome, QueuedOutcome::Checked);
    assert_eq!(response.notifier, NotifierStep::NotDone);
    assert_eq!(fake.calls(), 1);
}

#[tokio::test]
async fn a_check_that_panics_is_a_stopped_error() {
    let response = check_queued_at(
        two_searches(),
        Memory::default(),
        id_of(TERRY),
        None,
        |_| -> Result<Fake, FetchError> { panic!("A panic in the check") },
        clock,
        None::<FakeInvoker>,
    )
    .await
    .expect("The clock reads a day");
    assert_eq!(response.outcome, QueuedOutcome::Error);
    assert!(response.failed());
    let error = response.error.expect("An error");
    assert_eq!(error.kind, ErrorKind::Stopped);
    assert!(
        error
            .error
            .starts_with("The check stopped before it returned: ")
    );
}

#[tokio::test]
async fn a_clock_before_1970_reads_and_writes_nothing() {
    let never = Fake::new(Answer::Never);
    let refused = check_queued_at(
        two_searches(),
        Memory::default(),
        id_of(TERRY),
        None,
        {
            let never = never.clone();
            move |_| Ok::<_, FetchError>(never)
        },
        || UtcSeconds(-1),
        None::<FakeInvoker>,
    )
    .await;
    assert_eq!(refused, Err(Refused::Clock));
    assert_eq!(never.calls(), 0);
}

// The real invoker.

fn lambda_variables(name: &str) -> Option<String> {
    match name {
        "AWS_REGION" => Some("eu-central-1".to_owned()),
        "AWS_ACCESS_KEY_ID" => Some("AKIDEXAMPLE".to_owned()),
        "AWS_SECRET_ACCESS_KEY" => Some("not-a-real-secret".to_owned()),
        _ => None,
    }
}

#[test]
fn the_lambda_client_is_bounded_by_the_checkers_constants_and_needs_lambdas_variables() {
    use std::time::Duration;

    let config = lambda_config(lambda_variables).expect("A configuration");
    let timeouts = config.timeout_config().expect("Timeouts");
    assert_eq!(timeouts.connect_timeout(), Some(Duration::from_secs(3)));
    assert_eq!(
        timeouts.operation_attempt_timeout(),
        Some(Duration::from_secs(5))
    );
    assert_eq!(timeouts.operation_timeout(), Some(Duration::from_secs(15)));
    assert_eq!(
        config
            .retry_config()
            .map(aws_sdk_lambda::config::retry::RetryConfig::max_attempts),
        Some(3)
    );
    for missing in ["AWS_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"] {
        let refused = lambda_config(|name| {
            if name == missing {
                None
            } else {
                lambda_variables(name)
            }
        })
        .map(drop)
        .expect_err("Refused");
        assert_eq!(refused, Refused::Missing(missing));
    }
}

#[test]
fn an_invoke_that_cannot_reach_lambda_fails_with_a_code_and_no_message() {
    // An endpoint nothing listens on, so that the call fails at once and reaches no AWS.
    let config = lambda_config(lambda_variables)
        .expect("A configuration")
        .to_builder()
        .endpoint_url("http://127.0.0.1:9")
        .build();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("A runtime");
    let invoker = LambdaInvoker::new(
        aws_sdk_lambda::Client::from_conf(config),
        "itinerarywatch-notifier",
        runtime.handle().clone(),
    );
    assert_eq!(
        invoker.invoke_notifier(),
        Err("dispatch_failure".to_owned())
    );
}

// The UTC day (D113), and a message sent on an earlier one.

/// 2026-12-04 00:00:01 UTC: one second into the day after `day()`.
const FOURTH_JUST_AFTER_MIDNIGHT: i64 = 1_796_083_200 + 3 * 86_400 + 1;

#[test]
fn the_notifier_is_not_invoked_once_the_utc_day_has_turned() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    // The last check starts on the day, and the clock reads the next one when it is asked again.
    let reads = AtomicUsize::new(0);
    let turning = || {
        if reads.fetch_add(1, Ordering::SeqCst) == 0 {
            UtcSeconds(THIRD_AT_TEN)
        } else {
            UtcSeconds(FOURTH_JUST_AFTER_MIDNIGHT)
        }
    };
    let fetch = Fake::serving();
    let last = check_queued(
        &watches,
        &mut store,
        &id_of(OTHER),
        day(),
        move |_| Ok::<_, FetchError>(fetch),
        &turning,
        Some(&invoker as &dyn Invoker),
    );
    assert_eq!(last.outcome, QueuedOutcome::Checked);
    assert_eq!(last.notifier, NotifierStep::DayOver);
    assert_eq!(last.notifier_error, None);
    assert_eq!(
        invoker.calls(),
        0,
        "The new day is not decided before its checks"
    );
    assert_eq!(
        serde_json::to_value(&last).expect("JSON")["notifier"],
        "day_over"
    );
}

#[test]
fn the_notifier_is_invoked_on_the_last_second_of_the_day() {
    let watches = two_searches();
    let mut store = Memory::default();
    let invoker = FakeInvoker::default();
    deliver(
        &watches,
        &mut store,
        TERRY,
        &Fake::serving(),
        Some(&invoker),
    );
    let last_second = || UtcSeconds(FOURTH_JUST_AFTER_MIDNIGHT - 2);
    let fetch = Fake::serving();
    let last = check_queued(
        &watches,
        &mut store,
        &id_of(OTHER),
        day(),
        move |_| Ok::<_, FetchError>(fetch),
        &last_second,
        Some(&invoker as &dyn Invoker),
    );
    assert_eq!(last.notifier, NotifierStep::Invoked);
    assert_eq!(invoker.calls(), 1);
}

/// An SQS event of one record whose body names `id`, sent at `sent_millis`.
fn event_sent_at(id: &str, sent_millis: &str) -> Value {
    let mut event = event(&body_of(id));
    event["Records"][0]["attributes"]["SentTimestamp"] = json!(sent_millis);
    event
}

#[test]
fn the_time_a_message_was_sent_is_read_from_its_record() {
    assert_eq!(
        queued_sent_at(&event_sent_at(TERRY_ID, "1796292000123")),
        Some(UtcSeconds(1_796_292_000))
    );
    assert_eq!(queued_sent_at(&event(&body_of(TERRY_ID))), None);
    assert_eq!(queued_sent_at(&event_sent_at(TERRY_ID, "soon")), None);
    assert_eq!(queued_sent_at(&json!({ "searchId": TERRY_ID })), None);
}

#[tokio::test]
async fn a_message_sent_on_an_earlier_utc_day_is_dropped_unread_and_unclaimed() {
    let never = Fake::new(Answer::Never);
    let yesterday_late = UtcSeconds(THIRD_AT_TEN - 36_000 - 60);
    let response = check_queued_at(
        two_searches(),
        Memory::default(),
        id_of(TERRY),
        Some(yesterday_late),
        {
            let never = never.clone();
            move |_| Ok::<_, FetchError>(never)
        },
        clock,
        None::<FakeInvoker>,
    )
    .await
    .expect("The clock reads a day");
    assert_eq!(response.outcome, QueuedOutcome::Stale);
    assert_eq!(response.search, None);
    assert_eq!(response.notifier, NotifierStep::NotAsked);
    assert!(
        !response.failed(),
        "Its message is deleted, not sent to the dead-letter queue"
    );
    assert_eq!(never.calls(), 0);
    assert_eq!(
        serde_json::to_value(&response).expect("JSON")["outcome"],
        "stale"
    );
}

#[tokio::test]
async fn a_message_sent_earlier_the_same_utc_day_is_checked() {
    let fake = Fake::serving();
    let midnight = UtcSeconds(THIRD_AT_TEN - 36_000);
    let response = check_queued_at(
        two_searches(),
        Memory::default(),
        id_of(TERRY),
        Some(midnight),
        {
            let fake = fake.clone();
            move |_| Ok::<_, FetchError>(fake)
        },
        clock,
        None::<FakeInvoker>,
    )
    .await
    .expect("The clock reads a day");
    assert_eq!(response.outcome, QueuedOutcome::Checked);
    assert_eq!(fake.calls(), 1);
}
