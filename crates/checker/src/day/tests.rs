//! The day's searches and their attempts, over `watch::MemoryWatchStore` and
//! `history::MemoryStore`.

use history::{
    Attempt, AttemptClaim, AttemptStore, CheckRecord, CheckResult, MemoryError, MemoryStore,
    SearchId, Store, UtcSeconds,
};
use sailing::{CruiseLine, Date, Failure, FailureReason};
use watch::{
    Audience, EmailAddress, MemoryWatchStore, OwnedWatch, Recipient, Search, UnreadableWatch,
    Watch, WatchId,
};

use super::{DaySearch, all_checked, claim_attempt, days_searches};
use crate::search_id;

/// Terry's Celebrity search (D2), as `docs/history-table.md` gives it.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// Its id, as `docs/history-table.md` gives it.
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// A Norwegian search (docs/epics/v0.5.md).
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// Its canonical form, as the Norwegian adapter gives it.
const NORWEGIAN_CANONICAL: &str =
    "norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14";

/// Another Celebrity search.
const OTHER: &str = "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";

/// A Celebrity URL on Celebrity's site that its adapter refuses: a market it does not read.
const REFUSED: &str = "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";

/// The watch `id`, holding `searches` and one recipient. The one place a test makes a watch, so
/// that a change to [`Watch::new`] changes this alone.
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

fn store_of(watches: Vec<Watch>) -> MemoryWatchStore {
    let mut store = MemoryWatchStore::new();
    for watch in watches {
        store.put_watch(watch);
    }
    store
}

fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("A real date")
}

fn id(text: &str) -> SearchId {
    SearchId::new(text).expect("An id")
}

fn day_search(id_text: &str) -> DaySearch {
    DaySearch {
        id: id(id_text),
        cruise_line: CruiseLine::Celebrity,
        url: OTHER.to_owned(),
    }
}

fn read_check(on: Date) -> CheckRecord {
    CheckRecord {
        day: on,
        read_at: UtcSeconds(1_796_119_200),
        requests: 1,
        elapsed_ms: None,
        result: CheckResult::Read { sailings: 3 },
    }
}

fn failed_check(on: Date) -> CheckRecord {
    CheckRecord {
        day: on,
        read_at: UtcSeconds(1_796_119_200),
        requests: 1,
        elapsed_ms: None,
        result: CheckResult::Failed(Failure {
            reason: FailureReason::Unreachable,
            detail: "The site could not be reached.".to_owned(),
        }),
    }
}

#[test]
fn terrys_celebrity_search_keeps_its_id_through_the_selection() {
    let watches = store_of(vec![watch(
        "jan-2028",
        &[
            (CruiseLine::Celebrity, TERRY),
            (CruiseLine::Norwegian, NORWEGIAN),
        ],
    )]);
    let day = days_searches(&watches).expect("Watches read");
    let mut expected = [
        DaySearch {
            id: id(TERRY_ID),
            cruise_line: CruiseLine::Celebrity,
            url: TERRY.to_owned(),
        },
        DaySearch {
            id: search_id(NORWEGIAN_CANONICAL),
            cruise_line: CruiseLine::Norwegian,
            url: NORWEGIAN.to_owned(),
        },
    ];
    expected.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(day.searches, expected);
    assert_eq!(day.refused, []);
    assert_eq!(day.unreadable, []);
}

#[test]
fn a_search_two_watches_hold_is_one_search_under_the_least_url() {
    // One search under three URLs: tracking and sort are not part of it.
    let tracked = format!("{TERRY}&utm_source=mail");
    let resorted = TERRY.replace("order:DESC", "order:ASC");
    let mut urls = [TERRY, tracked.as_str(), resorted.as_str()];
    urls.sort_unstable();
    let least = urls[0];
    // Whichever watch holds which, and in whatever order they are read, the least URL is kept.
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let watches = store_of(vec![
            watch("a", &[(CruiseLine::Celebrity, urls[order[0]])]),
            watch(
                "b",
                &[
                    (CruiseLine::Norwegian, NORWEGIAN),
                    (CruiseLine::Celebrity, urls[order[1]]),
                ],
            ),
            watch("c", &[(CruiseLine::Celebrity, urls[order[2]])]),
            watch("d", &[(CruiseLine::Celebrity, OTHER)]),
        ]);
        let day = days_searches(&watches).expect("Watches read");
        let terry = day.search(&id(TERRY_ID)).expect("Terry's search");
        assert_eq!(terry.url, least);
        assert_eq!(day.searches.len(), 3, "Three distinct searches");
    }
}

#[test]
fn an_owned_watch_and_a_v0_6_watch_give_their_searches_alike() {
    // Terry's v0.6 watch and the owned watch that replaces it hold one search: it is one search,
    // under its one id, so its history carries on when the watch is moved (D104).
    let owned = OwnedWatch::new(
        WatchId::random(),
        watch::parse_uuid_v4("6f1c9a52-3b7e-4d08-8c41-0a5e2b9d7f13").expect("A UUIDv4"),
        "Jan 2028 (Caribbean)",
        vec![
            Search::new(CruiseLine::Celebrity, TERRY).expect("A search"),
            Search::new(CruiseLine::Norwegian, NORWEGIAN).expect("A search"),
        ],
    )
    .expect("An owned watch");
    let watches = store_of(vec![
        watch("jan-2028", &[(CruiseLine::Celebrity, TERRY)]),
        owned.into_watch(),
    ]);
    let day = days_searches(&watches).expect("Watches read");
    assert_eq!(day.searches.len(), 2, "Celebrity's once, and Norwegian's");
    assert_eq!(
        day.search(&id(TERRY_ID)).expect("Terry's search").url,
        TERRY
    );
    assert!(day.refused.is_empty() && day.unreadable.is_empty());
}

#[test]
fn the_searches_are_in_the_order_of_their_id_and_found_by_it() {
    let watches = store_of(vec![
        watch("a", &[(CruiseLine::Celebrity, OTHER)]),
        watch(
            "b",
            &[
                (CruiseLine::Norwegian, NORWEGIAN),
                (CruiseLine::Celebrity, TERRY),
            ],
        ),
    ]);
    let day = days_searches(&watches).expect("Watches read");
    let ids: Vec<&SearchId> = day.searches.iter().map(|search| &search.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    for search in &day.searches {
        assert_eq!(day.search(&search.id), Some(search));
    }
    assert_eq!(day.search(&id("not-a-search")), None);
}

#[test]
fn a_refused_url_and_an_unreadable_watch_are_reported_and_stop_nothing() {
    let mut watches = store_of(vec![
        watch(
            "a",
            &[
                (CruiseLine::Celebrity, REFUSED),
                (CruiseLine::Norwegian, NORWEGIAN),
            ],
        ),
        watch("c", &[(CruiseLine::Celebrity, TERRY)]),
    ]);
    watches.put_unreadable_watch("b", "Its recipient someone@example.com has no zone");
    let day = days_searches(&watches).expect("Watches read");
    let ids: Vec<&str> = day.searches.iter().map(|s| s.id.as_str()).collect();
    let norwegian = search_id(NORWEGIAN_CANONICAL);
    let mut expected = vec![TERRY_ID, norwegian.as_str()];
    expected.sort_unstable();
    assert_eq!(ids, expected);

    assert_eq!(day.refused.len(), 1);
    let refused = &day.refused[0];
    assert_eq!(refused.watch, "a");
    assert_eq!(refused.cruise_line, CruiseLine::Celebrity);
    assert!(
        refused
            .why
            .starts_with("It is not a search the Celebrity adapter can read: "),
        "{}",
        refused.why
    );
    assert_eq!(
        day.unreadable,
        [UnreadableWatch::new(
            "b",
            "Its recipient <address> has no zone"
        )]
    );
    assert!(!format!("{day:?}").contains('@'), "No address is reported");
}

#[test]
fn no_watch_is_no_search() {
    let day = days_searches(&MemoryWatchStore::new()).expect("Watches read");
    assert_eq!(day, super::DaysSearches::default());
}

#[test]
fn an_attempt_is_claimed_once_a_day_and_a_second_claim_is_lost() {
    let mut store = MemoryStore::new();
    let search = day_search("one");
    let first = || UtcSeconds(1_796_119_200);
    assert_eq!(
        claim_attempt(&mut store, &search, day(3), &first).expect("Claimed"),
        AttemptClaim::Claimed
    );
    let stored = Attempt {
        search: id("one"),
        day: day(3),
        cruise_line: CruiseLine::Celebrity,
        claimed_at: UtcSeconds(1_796_119_200),
    };
    assert_eq!(store.attempt(&id("one"), day(3)), Ok(Some(stored.clone())));
    assert_eq!(store.writes(), 1);

    // A second delivery the same day loses, is told what is stored, and writes nothing.
    let later = || UtcSeconds(1_796_119_500);
    assert_eq!(
        claim_attempt(&mut store, &search, day(3), &later).expect("No error"),
        AttemptClaim::AlreadyAttempted(stored.clone())
    );
    assert_eq!(store.writes(), 1);
    assert_eq!(store.attempt(&id("one"), day(3)), Ok(Some(stored)));
    // Another search's day is its own.
    assert_eq!(
        claim_attempt(&mut store, &day_search("two"), day(3), &later).expect("Claimed"),
        AttemptClaim::Claimed
    );
}

#[test]
fn an_attempt_is_claimed_for_each_utc_day() {
    let mut store = MemoryStore::new();
    let search = day_search("one");
    let clock = || UtcSeconds(1_796_119_200);
    for of_month in [3, 4] {
        assert_eq!(
            claim_attempt(&mut store, &search, day(of_month), &clock).expect("Claimed"),
            AttemptClaim::Claimed
        );
    }
    assert_eq!(store.attempt(&id("one"), day(5)), Ok(None));
}

#[test]
fn a_claim_on_a_store_cut_off_is_an_error_and_stores_nothing() {
    let mut store = MemoryStore::new();
    store.cut_off_after(0);
    let clock = || UtcSeconds(1);
    assert_eq!(
        claim_attempt(&mut store, &day_search("one"), day(3), &clock),
        Err(MemoryError::CutOff)
    );
    assert_eq!(store.attempt(&id("one"), day(3)), Ok(None));
}

#[test]
fn an_attempt_is_picked_up_by_no_history_read() {
    let mut store = MemoryStore::new();
    let clock = || UtcSeconds(1);
    claim_attempt(&mut store, &day_search("one"), day(3), &clock).expect("Claimed");
    assert_eq!(store.checks(&id("one")), Ok(Vec::new()));
    assert_eq!(store.check(&id("one"), day(3)), Ok(None));
    assert_eq!(store.changes(&id("one")), Ok(Vec::new()));
    let state = store.search_state(&id("one")).expect("State");
    assert_eq!(state.last_success, None);
    assert_eq!(state.listings, std::collections::BTreeMap::new());
}

#[test]
fn the_day_is_done_only_when_every_search_is_checked() {
    let mut store = MemoryStore::new();
    let searches = [day_search("one"), day_search("two")];
    let clock = || UtcSeconds(1);
    let done = |store: &MemoryStore| all_checked(store, day(3), &searches).expect("Reads");

    assert!(!done(&store), "Nothing checked");
    claim_attempt(&mut store, &searches[0], day(3), &clock).expect("Claimed");
    store
        .put_check_if_absent(&id("one"), &read_check(day(3)))
        .expect("Checked");
    assert!(!done(&store), "The second is not checked");

    // Its read claimed and still running, or stopped before its check: not done.
    claim_attempt(&mut store, &searches[1], day(3), &clock).expect("Claimed");
    assert!(!done(&store), "The second is attempted but not checked");

    // A failed read is a check (D9), and finishes its attempt.
    store
        .put_check_if_absent(&id("two"), &failed_check(day(3)))
        .expect("Checked");
    assert!(done(&store));

    // Each day is its own.
    assert!(!all_checked(&store, day(4), &searches).expect("Reads"));
    // A search added mid-day keeps the day from being done until it is checked.
    let mut grown = searches.to_vec();
    grown.push(day_search("three"));
    assert!(!all_checked(&store, day(3), &grown).expect("Reads"));
    // No search at all is done.
    assert!(all_checked(&store, day(3), &[]).expect("Reads"));
}

#[test]
fn a_check_with_no_claim_counts() {
    // A check made by hand, with no attempt claimed, is a check like any other.
    let mut store = MemoryStore::new();
    store
        .put_check_if_absent(&id("one"), &read_check(day(3)))
        .expect("Checked");
    assert!(all_checked(&store, day(3), &[day_search("one")]).expect("Reads"));
}
