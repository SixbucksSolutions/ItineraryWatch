//! The dispatcher's tests, over `watch::MemoryWatchStore` and a fake [`Queue`]: no test reaches
//! AWS or makes a request.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

use aws_sdk_dynamodb::types::AttributeValue;
use checker::search_id;
use history::SearchId;
use sailing::{CruiseLine, Date};
use serde_json::{Value, json};
use store::{MemorySettingsStore, Settings, SettingsStore};
use watch::{
    Audience, EmailAddress, MemoryWatchStore, Recipient, Search, Watch, WatchId, WatchStore,
};

use crate::{
    BATCH_SIZE, Config, DEADLINE_CODE, Delivery, DispatchResponse, Failed, Message, QUEUE_VARIABLE,
    Queue, Refused, SqsQueue, TABLE_VARIABLE, Unreadable, check_payload, config_from, dispatch,
    sqs_config,
};

/// Terry's Celebrity search (D2), as `docs/history-table.md` gives it, and its id.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// A Norwegian search (docs/epics/v0.5.md), and its canonical form.
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";
const NORWEGIAN_CANONICAL: &str =
    "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

/// A Celebrity URL on Celebrity's site that its adapter refuses: a market it does not read.
const REFUSED: &str = "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";

/// A queue's URL, as the stack gives it.
const QUEUE_URL: &str =
    "https://sqs.us-east-2.amazonaws.com/example-account/itinerarywatch-checks.fifo";

fn day() -> Date {
    Date::new(2026, 12, 3).expect("A real date")
}

/// A watch `id` holding `searches` and one recipient at `example.com`.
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

/// A Celebrity search URL that is its own search, whatever `nights` is.
fn nights(nights: usize) -> String {
    format!("https://www.celebritycruises.com/cruises?search=nights:{nights}|visiting:ALAS")
}

/// A store holding `count` watches, each one distinct Celebrity search.
fn store_of(count: usize) -> MemoryWatchStore {
    let mut store = MemoryWatchStore::new();
    for number in 1..=count {
        let url = nights(number);
        store.put_watch(watch(
            &format!("watch-{number:02}"),
            &[(CruiseLine::Celebrity, &url)],
        ));
    }
    store
}

/// A fake queue: it records each batch, and fails the entries and batches it is told to.
#[derive(Default)]
struct FakeQueue {
    batches: Vec<Vec<Message>>,
    /// Entry ids to refuse, with the code.
    refusing: BTreeMap<String, String>,
    /// Batch numbers, from 0, to fail whole, with the code.
    failing: BTreeMap<usize, String>,
    /// Entry ids to leave out of the answer.
    silent: Vec<String>,
}

impl Queue for FakeQueue {
    fn send_batch(&mut self, batch: &[Message]) -> Result<Vec<Delivery>, String> {
        let number = self.batches.len();
        self.batches.push(batch.to_vec());
        if let Some(code) = self.failing.get(&number) {
            return Err(code.clone());
        }
        Ok(batch
            .iter()
            .filter(|message| !self.silent.contains(&message.id))
            .map(|message| Delivery {
                id: message.id.clone(),
                result: self
                    .refusing
                    .get(&message.id)
                    .map_or(Ok(()), |code| Err(code.clone())),
            })
            .collect())
    }
}

/// The day's dispatch with no settings item, which is the defaults: no line paused.
fn dispatched(store: &MemoryWatchStore, queue: &mut FakeQueue) -> DispatchResponse {
    dispatched_with(store, &MemorySettingsStore::new(), queue)
}

fn dispatched_with(
    store: &MemoryWatchStore,
    settings: &MemorySettingsStore,
    queue: &mut FakeQueue,
) -> DispatchResponse {
    dispatch(store, settings, queue, day()).expect("The settings and the watches are read")
}

// The configuration and the payload.

fn variables(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

#[test]
fn the_table_and_a_fifo_https_queue_are_the_configuration() {
    let config = config_from(variables(&[
        (TABLE_VARIABLE, "itinerarywatch-data"),
        (QUEUE_VARIABLE, QUEUE_URL),
    ]))
    .expect("A configuration");
    assert_eq!(
        config,
        Config {
            table: "itinerarywatch-data".to_owned(),
            queue_url: QUEUE_URL.to_owned(),
        }
    );
    assert!(
        !format!("{config:?}").contains("sqs."),
        "The queue's address is not in Debug"
    );
}

#[test]
fn a_missing_or_malformed_variable_is_refused_by_name_and_never_by_value() {
    let table = (TABLE_VARIABLE, "itinerarywatch-data");
    let queue = (QUEUE_VARIABLE, QUEUE_URL);
    assert_eq!(
        config_from(variables(&[queue])),
        Err(Refused::Missing(TABLE_VARIABLE))
    );
    assert_eq!(
        config_from(variables(&[table])),
        Err(Refused::Missing(QUEUE_VARIABLE))
    );
    assert_eq!(
        Refused::Missing(QUEUE_VARIABLE).to_string(),
        "The function's configuration has no ITINERARYWATCH_QUEUE_URL, so nothing was queued."
    );
    for bad in [
        "",
        "not a url",
        "http://sqs.us-east-2.amazonaws.com/example-account/checks.fifo",
        "ftp://sqs.us-east-2.amazonaws.com/example-account/checks.fifo",
        "https://sqs.us-east-2.amazonaws.com/example-account/checks",
        "https://sqs.us-east-2.amazonaws.com/example-account/checks.fifo/extra",
        "https:///checks.fifo",
    ] {
        let refused = config_from(variables(&[table, (QUEUE_VARIABLE, bad)]))
            .expect_err("A queue URL that is not an https FIFO queue's is refused");
        assert!(
            matches!(&refused, Refused::Malformed { variable, .. } if *variable == QUEUE_VARIABLE),
            "{refused:?}"
        );
        let text = refused.to_string();
        assert!(text.contains(QUEUE_VARIABLE), "{text}");
        if !bad.is_empty() {
            assert!(!text.contains(bad), "{text}");
        }
    }
    let refused = config_from(variables(&[(TABLE_VARIABLE, "no"), queue]))
        .expect_err("A table's name DynamoDB refuses");
    assert!(matches!(refused, Refused::Malformed { variable, .. } if variable == TABLE_VARIABLE));
}

#[test]
fn the_payload_is_exactly_an_empty_object() {
    assert_eq!(check_payload(&json!({})), Ok(()));
    for payload in [
        json!(null),
        json!([]),
        json!("{}"),
        json!(1),
        json!({ "zz-other": 1 }),
        json!({ "search": 0 }),
        json!({ "Records": [] }),
    ] {
        let refused = check_payload(&payload).expect_err("Refused");
        assert!(matches!(refused, Refused::Payload(_)), "{refused}");
        let text = refused.to_string();
        assert!(
            text.starts_with("The invocation's payload is refused"),
            "{text}"
        );
        assert!(!text.contains("zz-other"), "{text}");
    }
}

// What is queued.

#[test]
fn a_message_names_its_search_by_id_with_the_lines_group_and_the_days_deduplication_id() {
    let mut store = MemoryWatchStore::new();
    store.put_watch(watch(
        "jan-2028",
        &[
            (CruiseLine::Celebrity, TERRY),
            (CruiseLine::Norwegian, NORWEGIAN),
        ],
    ));
    let mut queue = FakeQueue::default();
    let response = dispatched(&store, &mut queue);
    assert_eq!(response.queued, 2);

    let norwegian_id = search_id(NORWEGIAN_CANONICAL);
    let mut expected = vec![
        Message {
            id: TERRY_ID.to_owned(),
            body: format!(r#"{{"searchId":"{TERRY_ID}"}}"#),
            group: "celebrity".to_owned(),
            deduplication: format!("2026-12-03-{TERRY_ID}"),
        },
        Message {
            id: norwegian_id.as_str().to_owned(),
            body: format!(r#"{{"searchId":"{}"}}"#, norwegian_id.as_str()),
            group: "norwegian".to_owned(),
            deduplication: format!("2026-12-03-{}", norwegian_id.as_str()),
        },
    ];
    expected.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(queue.batches, [expected]);

    // A body is parsed by the checker as JSON, and holds the id alone: no URL.
    for message in &queue.batches[0] {
        let body: Value = serde_json::from_str(&message.body).expect("JSON");
        assert_eq!(body, json!({ "searchId": message.id }));
        assert!(!message.body.contains("http"), "{}", message.body);
        assert!(message.id.len() <= 80, "SQS allows 80 characters of an id");
    }
}

#[test]
fn the_days_searches_go_in_batches_of_at_most_ten() {
    for (count, sizes) in [
        (0, vec![]),
        (1, vec![1]),
        (10, vec![10]),
        (11, vec![10, 1]),
        (25, vec![10, 10, 5]),
    ] {
        let store = store_of(count);
        let mut queue = FakeQueue::default();
        let response = dispatched(&store, &mut queue);
        let got: Vec<usize> = queue.batches.iter().map(Vec::len).collect();
        assert_eq!(got, sizes, "{count} searches");
        assert!(got.iter().all(|size| *size <= BATCH_SIZE));
        assert_eq!(response.searches, count);
        assert_eq!(response.queued, count);
        assert_eq!(response.failed, []);
        assert!(!response.short(), "{count} searches, every one queued");
        // Each search once, in the order of its id.
        let ids: Vec<&str> = queue
            .batches
            .iter()
            .flatten()
            .map(|message| message.id.as_str())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids, sorted, "{count} searches, each once, in id order");
    }
}

#[test]
fn two_watches_holding_one_search_queue_it_once() {
    let mut store = MemoryWatchStore::new();
    store.put_watch(watch("first", &[(CruiseLine::Celebrity, TERRY)]));
    store.put_watch(watch("second", &[(CruiseLine::Celebrity, TERRY)]));
    let mut queue = FakeQueue::default();
    let response = dispatched(&store, &mut queue);
    assert_eq!((response.searches, response.queued), (1, 1));
    assert_eq!(queue.batches.concat().len(), 1);
}

#[test]
fn a_run_again_the_same_day_sends_the_same_deduplication_ids() {
    let store = store_of(3);
    let (mut first, mut second) = (FakeQueue::default(), FakeQueue::default());
    dispatched(&store, &mut first);
    dispatched(&store, &mut second);
    assert_eq!(first.batches, second.batches);
    // The next day's are other ids, so that the next day's check is queued.
    let mut next = FakeQueue::default();
    dispatch(
        &store,
        &MemorySettingsStore::new(),
        &mut next,
        Date::new(2026, 12, 4).expect("A date"),
    )
    .expect("Read");
    assert_ne!(first.batches, next.batches);
    assert!(next.batches[0][0].deduplication.starts_with("2026-12-04-"));
}

// What goes wrong.

#[test]
fn a_failed_entry_is_reported_by_its_search_and_the_rest_are_sent() {
    let store = store_of(25);
    let mut probe = FakeQueue::default();
    dispatched(&store, &mut probe);
    let ids: Vec<String> = probe.batches.concat().into_iter().map(|m| m.id).collect();

    let mut queue = FakeQueue::default();
    queue
        .refusing
        .insert(ids[3].clone(), "InternalError".to_owned());
    queue
        .refusing
        .insert(ids[12].clone(), "AccessDenied".to_owned());
    let response = dispatched(&store, &mut queue);
    assert_eq!(queue.batches.len(), 3, "Every batch is still sent");
    assert_eq!(response.searches, 25);
    assert_eq!(response.queued, 23);
    assert!(
        response.short(),
        "The invocation fails, after every batch is sent (D112)"
    );
    assert_eq!(
        response.failed,
        [
            Failed {
                search_id: SearchId::new(&ids[3]).expect("An id"),
                code: "InternalError".to_owned()
            },
            Failed {
                search_id: SearchId::new(&ids[12]).expect("An id"),
                code: "AccessDenied".to_owned()
            },
        ]
    );
}

#[test]
fn a_failed_batch_fails_each_of_its_entries_and_the_other_batches_are_sent() {
    let store = store_of(25);
    let mut queue = FakeQueue::default();
    queue.failing.insert(1, "timeout".to_owned());
    let response = dispatched(&store, &mut queue);
    assert_eq!(
        queue.batches.len(),
        3,
        "The batches after it are still sent"
    );
    assert_eq!(response.queued, 15);
    assert_eq!(response.failed.len(), 10);
    assert!(response.short(), "The invocation fails (D112)");
    assert!(
        response
            .failed
            .iter()
            .all(|failed| failed.code == "timeout")
    );
    let second: Vec<&str> = queue.batches[1].iter().map(|m| m.id.as_str()).collect();
    let failed: Vec<&str> = response
        .failed
        .iter()
        .map(|failed| failed.search_id.as_str())
        .collect();
    assert_eq!(failed, second);
}

#[test]
fn an_entry_the_queue_does_not_answer_for_is_a_failure() {
    let store = store_of(2);
    let mut probe = FakeQueue::default();
    dispatched(&store, &mut probe);
    let first = probe.batches[0][0].id.clone();
    let mut queue = FakeQueue::default();
    queue.silent.push(first.clone());
    let response = dispatched(&store, &mut queue);
    assert_eq!(response.queued, 1);
    assert_eq!(response.failed.len(), 1);
    assert!(
        response.short(),
        "An unanswered entry fails the invocation too (D112)"
    );
    assert_eq!(response.failed[0].search_id.as_str(), first);
    assert_eq!(response.failed[0].code, "missing_result");
}

#[test]
fn a_run_with_one_unreadable_watch_queues_every_other_search_and_then_fails() {
    let mut store = store_of(12);
    store.put_unreadable_watch("broken", "Its title is missing");
    let mut queue = FakeQueue::default();
    let response = dispatched(&store, &mut queue);
    assert_eq!(response.searches, 12);
    assert_eq!(
        response.queued, 12,
        "Every readable watch's search is queued"
    );
    assert_eq!(queue.batches.concat().len(), 12);
    assert_eq!(response.unreadable_watches, 1);
    assert!(!response.short());
    assert!(response.incomplete(), "The invocation fails (D117)");
    let failure = response.failure().expect("The invocation fails (D117)");
    assert_eq!(failure, "Day 2026-12-03: 1 watch items could not be read");
    assert!(!failure.contains("broken"), "No watch's id: {failure}");
}

#[test]
fn a_refused_url_queues_every_other_search_and_then_fails_by_its_count_alone() {
    let mut store = store_of(2);
    store.put_watch(watch("refused", &[(CruiseLine::Celebrity, REFUSED)]));
    let mut queue = FakeQueue::default();
    let response = dispatched(&store, &mut queue);
    assert_eq!((response.searches, response.queued), (2, 2));
    assert_eq!(response.refused_urls, 1);
    assert!(!response.short(), "A refused URL is no search of the day's");
    assert!(response.incomplete(), "The invocation fails (D117)");
    let failure = response.failure().expect("The invocation fails (D117)");
    assert_eq!(failure, "Day 2026-12-03: 1 watch search URLs were refused");
    assert!(
        !failure.contains("refused\"") && !failure.contains("https") && !failure.contains('@'),
        "No watch's id, URL or address: {failure}"
    );
}

#[test]
fn a_clean_run_succeeds() {
    let store = store_of(11);
    let mut queue = FakeQueue::default();
    let response = dispatched(&store, &mut queue);
    assert_eq!((response.searches, response.queued), (11, 11));
    assert!(!response.short());
    assert!(!response.incomplete());
    assert_eq!(response.failure(), None);
}

#[test]
fn a_short_count_still_fails_and_every_reason_is_named() {
    let mut store = store_of(2);
    store.put_unreadable_watch("broken", "Its title is missing");
    store.put_watch(watch("refused", &[(CruiseLine::Celebrity, REFUSED)]));
    let mut probe = FakeQueue::default();
    dispatched(&store, &mut probe);
    let mut queue = FakeQueue::default();
    queue.silent.push(probe.batches[0][0].id.clone());
    let response = dispatched(&store, &mut queue);
    assert_eq!(
        response.failure().expect("The invocation fails"),
        "Day 2026-12-03: 1 of the day's 2 searches were not queued; 1 watch items could not be \
         read; 1 watch search URLs were refused"
    );

    let clean = store_of(2);
    let mut queue = FakeQueue::default();
    queue.silent.push(probe.batches[0][0].id.clone());
    let response = dispatched(&clean, &mut queue);
    assert!(response.short() && !response.incomplete());
    assert_eq!(
        response.failure().expect("A short count fails (D112)"),
        "Day 2026-12-03: 1 of the day's 2 searches were not queued"
    );
}

#[test]
fn short_is_exactly_fewer_queued_than_searched() {
    let answer = |searches, queued| DispatchResponse {
        day: day(),
        searches,
        paused: 0,
        queued,
        failed: Vec::new(),
        refused_urls: 0,
        unreadable_watches: 0,
    };
    assert!(!answer(0, 0).short());
    assert!(!answer(2, 2).short());
    assert!(answer(2, 1).short());
    assert!(answer(2, 0).short());
}

// A paused line (E0.9-T02-S03, D147, 5, D152).

/// Settings with `lines` paused, as stored.
fn settings_pausing(lines: &[CruiseLine]) -> MemorySettingsStore {
    let mut settings = MemorySettingsStore::new();
    settings
        .put_settings(&Settings::new(Some(7), lines.iter().copied()).expect("Valid settings"))
        .expect("Stored");
    settings
}

/// Two Celebrity searches and one Norwegian one, in three watches.
fn both_lines() -> MemoryWatchStore {
    let mut store = store_of(2);
    store.put_watch(watch("norwegian", &[(CruiseLine::Norwegian, NORWEGIAN)]));
    store
}

/// The lines of the messages a queue was sent, in the order sent.
fn groups(queue: &FakeQueue) -> Vec<String> {
    queue
        .batches
        .concat()
        .into_iter()
        .map(|message| message.group)
        .collect()
}

#[test]
fn with_no_settings_item_every_search_is_queued_and_none_is_paused() {
    let store = both_lines();
    let settings = MemorySettingsStore::new();
    assert!(settings.item().is_none());
    let mut queue = FakeQueue::default();
    let response = dispatched_with(&store, &settings, &mut queue);
    assert_eq!(
        (response.searches, response.paused, response.queued),
        (3, 0, 3)
    );
    assert_eq!(response.failure(), None);
    assert_eq!(queue.batches.concat().len(), 3);
}

#[test]
fn a_paused_lines_searches_are_not_queued_and_are_counted_and_the_run_does_not_fail() {
    let store = both_lines();
    let mut queue = FakeQueue::default();
    let response = dispatched_with(
        &store,
        &settings_pausing(&[CruiseLine::Norwegian]),
        &mut queue,
    );
    assert_eq!(
        (response.searches, response.paused, response.queued),
        (3, 1, 2)
    );
    assert_eq!(groups(&queue), ["celebrity", "celebrity"]);
    assert_eq!(response.failed, []);
    assert!(!response.short(), "A paused search is no failure to queue");
    assert_eq!(response.failure(), None);

    let mut queue = FakeQueue::default();
    let response = dispatched_with(
        &store,
        &settings_pausing(&[CruiseLine::Celebrity]),
        &mut queue,
    );
    assert_eq!(
        (response.searches, response.paused, response.queued),
        (3, 2, 1)
    );
    assert_eq!(groups(&queue), ["norwegian"]);
    assert_eq!(response.failure(), None);

    let mut queue = FakeQueue::default();
    let response = dispatched_with(
        &store,
        &settings_pausing(&[CruiseLine::Celebrity, CruiseLine::Norwegian]),
        &mut queue,
    );
    assert_eq!(
        (response.searches, response.paused, response.queued),
        (3, 3, 0)
    );
    assert!(
        queue.batches.is_empty(),
        "Nothing is sent when every line is paused"
    );
    assert_eq!(response.failure(), None);
}

#[test]
fn a_search_the_queue_does_not_take_still_fails_the_run_beside_a_paused_one() {
    let store = both_lines();
    let mut probe = FakeQueue::default();
    dispatched_with(
        &store,
        &settings_pausing(&[CruiseLine::Norwegian]),
        &mut probe,
    );
    let mut queue = FakeQueue::default();
    queue.silent.push(probe.batches[0][0].id.clone());
    let response = dispatched_with(
        &store,
        &settings_pausing(&[CruiseLine::Norwegian]),
        &mut queue,
    );
    assert_eq!(
        (response.searches, response.paused, response.queued),
        (3, 1, 1)
    );
    assert!(response.short());
    assert_eq!(
        response.failure().expect("D112 still holds"),
        "Day 2026-12-03: 1 of the day's 2 searches were not queued"
    );
}

#[test]
fn settings_that_cannot_be_read_queue_nothing_and_fail_without_their_content() {
    let store = both_lines();
    let mut hand_made = std::collections::HashMap::new();
    hand_made.insert("pk".to_owned(), AttributeValue::S("SETTINGS".to_owned()));
    hand_made.insert("sk".to_owned(), AttributeValue::S("META".to_owned()));
    hand_made.insert(
        "reminderDays".to_owned(),
        AttributeValue::S("secret@example.com https://example.com/x".to_owned()),
    );
    hand_made.insert("pausedLines".to_owned(), AttributeValue::L(Vec::new()));
    let unreadable = MemorySettingsStore::with_item(hand_made);
    let mut queue = FakeQueue::default();
    let refused = dispatch(&store, &unreadable, &mut queue, day()).expect_err("Unreadable");
    assert_eq!(refused, Unreadable::Settings);
    assert!(queue.batches.is_empty(), "Nothing is queued");
    let text = refused.to_string();
    assert_eq!(
        text,
        "The settings could not be read, so nothing was queued."
    );
    assert!(
        !text.contains("example.com") && !text.contains("secret"),
        "{text}"
    );
    assert!(!format!("{refused:?}").contains("example.com"));

    // A call that fails, whatever its text says, is dropped the same way.
    let mut queue = FakeQueue::default();
    let refused = dispatch(&store, &FailingSettings, &mut queue, day()).expect_err("Fails");
    assert_eq!(refused, Unreadable::Settings);
    assert_eq!(queue.batches, Vec::<Vec<Message>>::new());
}

/// A settings store whose every call fails with a text that holds content.
struct FailingSettings;

impl SettingsStore for FailingSettings {
    type Error = String;

    fn settings(&self) -> Result<Settings, String> {
        Err("Item {reminderDays: someone@example.com} refused".to_owned())
    }

    fn put_settings(&mut self, _settings: &Settings) -> Result<(), String> {
        Err("Refused".to_owned())
    }
}

#[test]
fn the_settings_are_read_before_the_watches() {
    /// Watches that fail the test when they are read before the settings are.
    struct Ordered<'a> {
        settings_read: &'a Cell<bool>,
        watches: MemoryWatchStore,
    }
    impl WatchStore for Ordered<'_> {
        type Error = std::convert::Infallible;
        fn watches(&self) -> Result<Vec<Result<Watch, ::watch::UnreadableWatch>>, Self::Error> {
            assert!(self.settings_read.get(), "The watches were read first");
            Ok(self.watches.watches().expect("Memory reads"))
        }
        fn owner(&self) -> Result<Option<::watch::Owner>, Self::Error> {
            unreachable!("The dispatcher reads no owner")
        }
        fn claim_day(
            &mut self,
            _: &WatchId,
            _: Date,
            _: history::UtcSeconds,
        ) -> Result<::watch::Claim, Self::Error> {
            unreachable!("The dispatcher claims no day")
        }
        fn record_result(
            &mut self,
            _: &WatchId,
            _: Date,
            _: &::watch::DayResult,
        ) -> Result<::watch::ResultWrite, Self::Error> {
            unreachable!("The dispatcher records no result")
        }
        fn claim_owner_day(
            &mut self,
            _: Date,
            _: history::UtcSeconds,
        ) -> Result<::watch::OwnerClaim, Self::Error> {
            unreachable!("The dispatcher claims no day")
        }
        fn record_owner_result(
            &mut self,
            _: Date,
            _: &::watch::DayResult,
        ) -> Result<::watch::ResultWrite, Self::Error> {
            unreachable!("The dispatcher records no result")
        }
        fn alert_state(&self, _: &SearchId) -> Result<Option<::watch::AlertState>, Self::Error> {
            unreachable!("The dispatcher reads no alert state")
        }
        fn put_alert_state(
            &mut self,
            _: &SearchId,
            _: &::watch::AlertState,
        ) -> Result<(), Self::Error> {
            unreachable!("The dispatcher writes no alert state")
        }
    }
    /// Settings that note they were read.
    struct Noting<'a>(&'a Cell<bool>);
    impl SettingsStore for Noting<'_> {
        type Error = String;
        fn settings(&self) -> Result<Settings, String> {
            self.0.set(true);
            Ok(Settings::default())
        }
        fn put_settings(&mut self, _: &Settings) -> Result<(), String> {
            unreachable!("The dispatcher writes no settings")
        }
    }
    let read = Cell::new(false);
    let watches = Ordered {
        settings_read: &read,
        watches: both_lines(),
    };
    let mut queue = FakeQueue::default();
    let response = dispatch(&watches, &Noting(&read), &mut queue, day()).expect("Read");
    assert_eq!(response.queued, 3);
}

// The answer.

#[test]
fn the_answer_is_written_as_the_crate_documents_it_and_holds_no_url() {
    let mut store = store_of(2);
    store.put_watch(watch("refused", &[(CruiseLine::Celebrity, REFUSED)]));
    let mut probe = FakeQueue::default();
    dispatched(&store, &mut probe);
    let first = probe.batches[0][0].id.clone();
    let mut queue = FakeQueue::default();
    queue
        .refusing
        .insert(first.clone(), "InternalError".to_owned());
    let answer = serde_json::to_value(dispatched(&store, &mut queue)).expect("JSON");
    assert_eq!(
        answer,
        json!({
            "day": "2026-12-03",
            "searches": 2,
            "paused": 0,
            "queued": 1,
            "failed": [ { "searchId": first, "code": "InternalError" } ],
            "refusedUrls": 1,
            "unreadableWatches": 0,
        })
    );
    let text = answer.to_string();
    assert!(!text.contains("celebritycruises"), "{text}");
}

// The real queue.

fn lambda_variables(name: &str) -> Option<String> {
    match name {
        "AWS_REGION" => Some("eu-central-1".to_owned()),
        "AWS_ACCESS_KEY_ID" => Some("AKIDEXAMPLE".to_owned()),
        "AWS_SECRET_ACCESS_KEY" => Some("not-a-real-secret".to_owned()),
        _ => None,
    }
}

#[test]
fn the_sqs_client_is_bounded_by_the_checkers_constants_and_needs_lambdas_variables() {
    let config = sqs_config(lambda_variables).expect("A configuration");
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
            .map(aws_sdk_sqs::config::retry::RetryConfig::max_attempts),
        Some(3)
    );
    assert_eq!(
        config.region().map(ToString::to_string),
        Some("eu-central-1".to_owned())
    );
    for missing in ["AWS_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"] {
        let refused = sqs_config(|name| {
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
fn a_send_that_cannot_reach_sqs_fails_with_a_code_that_holds_no_address() {
    // An endpoint nothing listens on, so that the call fails at once and reaches no AWS.
    let config = sqs_config(lambda_variables)
        .expect("A configuration")
        .to_builder()
        .endpoint_url("http://127.0.0.1:9")
        .build();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("A runtime");
    let mut queue = SqsQueue::new(
        aws_sdk_sqs::Client::from_conf(config),
        QUEUE_URL,
        runtime.handle().clone(),
    );
    let day = day();
    let search = checker::DaySearch {
        id: SearchId::new(TERRY_ID).expect("An id"),
        cruise_line: CruiseLine::Celebrity,
        url: TERRY.to_owned(),
    };
    let error = queue
        .send_batch(&[Message::of(day, &search)])
        .expect_err("Nothing listens there");
    assert_eq!(error, "dispatch_failure");
    let too_many = vec![Message::of(day, &search); BATCH_SIZE + 1];
    assert_eq!(
        queue.send_batch(&too_many).expect_err("Too large"),
        "batch_too_large"
    );
}

/// An `SqsQueue` whose client points at a local listener that takes the connection and never
/// answers, bounded by the checker's constants (15 s a call), with `deadline`.
fn queue_that_hangs(
    deadline: std::time::Instant,
) -> (SqsQueue, tokio::runtime::Runtime, std::net::TcpListener) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("A local port");
    let port = listener.local_addr().expect("Its address").port();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("A runtime");
    let config = sqs_config(lambda_variables)
        .expect("A configuration")
        .to_builder()
        .endpoint_url(format!("http://127.0.0.1:{port}"))
        .build();
    let queue = SqsQueue::new(
        aws_sdk_sqs::Client::from_conf(config),
        "https://sqs.eu-central-1.amazonaws.com/example-account/itinerarywatch-checks.fifo",
        runtime.handle().clone(),
    )
    .with_deadline(deadline);
    (queue, runtime, listener)
}

fn one_message() -> Message {
    Message {
        id: "a".repeat(64),
        body: format!("{{\"searchId\":\"{}\"}}", "a".repeat(64)),
        group: "celebrity".to_owned(),
        deduplication: format!("2027-01-15-{}", "a".repeat(64)),
    }
}

#[test]
fn a_queue_whose_deadline_passed_sends_nothing() {
    let started = std::time::Instant::now();
    let (mut queue, _runtime, _listener) = queue_that_hangs(started);
    assert_eq!(
        queue.send_batch(&[one_message()]),
        Err(DEADLINE_CODE.to_owned())
    );
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_send_still_running_at_the_deadline_is_cut_off_there() {
    let started = std::time::Instant::now();
    let deadline = started + Duration::from_millis(300);
    let (mut queue, _runtime, _listener) = queue_that_hangs(deadline);
    assert_eq!(
        queue.send_batch(&[one_message()]),
        Err(DEADLINE_CODE.to_owned())
    );
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
}
