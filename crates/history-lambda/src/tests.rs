//! The history function's tests, over `history::MemoryStore` and `watch::MemoryWatchStore` only:
//! no network and no AWS.

use std::collections::BTreeMap;

use checker::search_id;
use history::{Check, MemoryError, MemoryStore, Outcome, SearchId, UtcSeconds, record_check};
use sailing::{CruiseLine, Date, Failure, FailureReason};
use serde_json::{Value, json};
use watch::{Audience, EmailAddress, MemoryWatchStore, Recipient, Search, Watch, WatchId};

use crate::{PAGE_SIZE, Refused, Unreadable, after, read_page};

/// Terry's search (D2), and its id.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// Terry's Norwegian search for the same trip (docs/epics/v0.5.md), and its canonical form.
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";
const NORWEGIAN_CANONICAL: &str =
    "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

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

/// The ids of `count` searches of [`store_of`], in the order of their ids.
fn ids_of(count: usize) -> Vec<SearchId> {
    let mut ids: Vec<SearchId> = (1..=count)
        .map(|number| {
            checker::line_search_id(CruiseLine::Celebrity, &nights(number))
                .expect("A search its adapter reads")
        })
        .collect();
    ids.sort();
    ids
}

fn page_ids(page: &crate::HistoryPage) -> Vec<String> {
    page.view
        .searches
        .iter()
        .map(|search| search.search_id.as_str().to_owned())
        .collect()
}

// The payload.

#[test]
fn the_payload_is_empty_for_the_first_page_or_names_the_id_it_follows() {
    assert_eq!(after(&json!({})), Ok(None));
    assert_eq!(
        after(&json!({ "after": TERRY_ID })),
        Ok(Some(SearchId::new(TERRY_ID).expect("An id")))
    );
}

#[test]
fn every_other_payload_is_refused_with_a_sentence_that_repeats_none_of_it() {
    for payload in [
        json!(null),
        json!([]),
        json!("{}"),
        json!(1),
        json!({ "after": null }),
        json!({ "after": 1 }),
        json!({ "after": "" }),
        json!({ "after": "zz-not-an-id" }),
        json!({ "after": TERRY_ID.to_uppercase() }),
        json!({ "after": &TERRY_ID[1..] }),
        json!({ "after": [TERRY_ID] }),
        json!({ "after": TERRY_ID, "zz-other": 1 }),
        json!({ "zz-other": 1 }),
        json!({ "search": 0 }),
    ] {
        let refused = after(&payload).expect_err("Refused");
        assert!(matches!(refused, Refused::Payload(_)), "{refused}");
        let text = refused.to_string();
        assert!(
            text.starts_with("The invocation's payload is refused"),
            "{text}"
        );
        for held in ["zz-other", "zz-not-an-id", TERRY_ID] {
            assert!(!text.contains(held), "{text}");
        }
    }
}

#[test]
fn the_checkers_refusals_keep_their_variable() {
    let refused = Refused::from(checker_lambda::Refused::Missing("ITINERARYWATCH_TABLE"));
    assert_eq!(refused, Refused::Missing("ITINERARYWATCH_TABLE"));
    assert!(refused.to_string().contains("ITINERARYWATCH_TABLE"));
}

// The searches come from the watches.

#[test]
fn it_shows_the_searches_the_watches_hold_norwegians_included() {
    let mut watches = MemoryWatchStore::new();
    watches.put_watch(watch(
        "jan-2028",
        &[
            (CruiseLine::Celebrity, TERRY),
            (CruiseLine::Norwegian, NORWEGIAN),
        ],
    ));
    let page = read_page(&watches, &MemoryStore::new(), None).expect("Readable");
    let mut expected = vec![
        TERRY_ID.to_owned(),
        search_id(NORWEGIAN_CANONICAL).as_str().to_owned(),
    ];
    expected.sort();
    assert_eq!(page_ids(&page), expected, "In the order of their ids");
    let urls: Vec<&str> = page
        .view
        .searches
        .iter()
        .map(|search| search.search_url.as_str())
        .collect();
    assert!(
        urls.contains(&TERRY) && urls.contains(&NORWEGIAN),
        "{urls:?}"
    );
    assert_eq!(page.next, None);
}

#[test]
fn it_reads_each_searchs_history_from_the_store() {
    let mut watches = MemoryWatchStore::new();
    watches.put_watch(watch("terry", &[(CruiseLine::Celebrity, TERRY)]));
    watches.put_watch(watch("other", &[(CruiseLine::Celebrity, &nights(7))]));
    let mut store = MemoryStore::new();
    let check = Check {
        day: Date::new(2026, 12, 1).expect("A real date"),
        read_at: UtcSeconds(1_796_119_200),
        requests: 1,
        elapsed_ms: None,
        outcome: Outcome::Failed(Failure {
            reason: FailureReason::Refused,
            detail: "Akamai refused the request".to_owned(),
        }),
    };
    record_check(&mut store, &SearchId::new(TERRY_ID).expect("An id"), &check).expect("Recorded");
    let page = read_page(&watches, &store, None).expect("Readable");
    assert_eq!(page.view.searches.len(), 2);
    let checks: BTreeMap<&str, usize> = page
        .view
        .searches
        .iter()
        .map(|search| (search.search_id.as_str(), search.checks.len()))
        .collect();
    assert_eq!(checks[TERRY_ID], 1);
    assert_eq!(checks.values().sum::<usize>(), 1);
    assert_eq!(page.view.sailings.len(), 0);
}

#[test]
fn a_watch_that_cannot_be_read_hides_no_other_watchs_searches() {
    let mut watches = store_of(2);
    watches.put_unreadable_watch("broken", "Its title is missing");
    let page = read_page(&watches, &MemoryStore::new(), None).expect("Readable");
    assert_eq!(page.view.searches.len(), 2);
}

// Pages.

#[test]
fn a_page_holds_ten_searches_and_names_where_the_next_begins() {
    assert_eq!(PAGE_SIZE, 10);
    for (count, first) in [(0, 0), (1, 1), (10, 10), (11, 10), (25, 10)] {
        let page = read_page(&store_of(count), &MemoryStore::new(), None).expect("Readable");
        let ids = ids_of(count);
        assert_eq!(page.view.searches.len(), first, "{count} searches");
        let expected: Vec<&str> = ids[..first].iter().map(SearchId::as_str).collect();
        assert_eq!(page_ids(&page), expected, "{count} searches");
        let next = (count > PAGE_SIZE).then(|| ids[first - 1].clone());
        assert_eq!(page.next, next, "{count} searches");
    }
}

#[test]
fn following_next_from_page_to_page_reads_every_search_once() {
    for count in [0, 1, 10, 11, 20, 25] {
        let watches = store_of(count);
        let (mut seen, mut after, mut pages) = (Vec::new(), None, 0);
        loop {
            let page = read_page(&watches, &MemoryStore::new(), after.as_ref()).expect("Readable");
            assert!(page.view.searches.len() <= PAGE_SIZE);
            seen.extend(page_ids(&page));
            pages += 1;
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        let expected: Vec<String> = ids_of(count)
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect();
        assert_eq!(seen, expected, "{count} searches");
        assert_eq!(pages, count.div_ceil(PAGE_SIZE).max(1), "{count} searches");
    }
}

#[test]
fn an_exact_multiple_of_a_page_ends_with_a_null_next() {
    let watches = store_of(20);
    let first = read_page(&watches, &MemoryStore::new(), None).expect("Readable");
    let second = read_page(&watches, &MemoryStore::new(), first.next.as_ref()).expect("Readable");
    assert_eq!(second.view.searches.len(), 10);
    assert_eq!(second.next, None);
}

#[test]
fn an_after_no_watch_holds_gives_the_searches_whose_ids_follow_it() {
    let watches = store_of(3);
    let ids = ids_of(3);
    // Between the first and the second id: it holds no watch's search.
    let between = SearchId::new(format!("{}ff", &ids[0].as_str()[..62])).expect("An id");
    assert!(between > ids[0] && between < ids[1]);
    let page = read_page(&watches, &MemoryStore::new(), Some(&between)).expect("Readable");
    assert_eq!(page_ids(&page), [ids[1].as_str(), ids[2].as_str()]);
    // After the last, and after the largest id there is: nothing, and no next page.
    let beyond = SearchId::new("f".repeat(64)).expect("An id");
    let page = read_page(&watches, &MemoryStore::new(), Some(&beyond)).expect("Readable");
    assert_eq!(page_ids(&page), Vec::<String>::new());
    assert_eq!(page.next, None);
}

// The answer.

#[test]
fn the_answer_is_the_history_views_json_and_a_next() {
    let watches = store_of(11);
    let first =
        serde_json::to_value(read_page(&watches, &MemoryStore::new(), None).expect("Readable"))
            .expect("JSON");
    let keys: Vec<&String> = first.as_object().expect("An object").keys().collect();
    assert_eq!(keys, ["next", "sailings", "searches"]);
    assert_eq!(first["next"], first["searches"][9]["searchId"]);
    assert_eq!(first["sailings"], json!([]));
    let last = serde_json::to_value(
        read_page(
            &watches,
            &MemoryStore::new(),
            Some(&SearchId::new(first["next"].as_str().expect("A string")).expect("An id")),
        )
        .expect("Readable"),
    )
    .expect("JSON");
    assert_eq!(last["next"], Value::Null);
    assert_eq!(last["searches"].as_array().expect("A list").len(), 1);
}

#[test]
fn a_store_that_fails_is_unreadable_with_its_sentence() {
    assert_eq!(
        Unreadable(MemoryError::CutOff.to_string()).to_string(),
        format!("The history could not be read: {}", MemoryError::CutOff)
    );
}
