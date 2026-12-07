//! The rehearsal's tests, over `history::MemoryStore` and the recorded responses only: no test
//! makes a request to a cruise line or reaches AWS.

use std::collections::BTreeMap;
use std::path::PathBuf;

use celebrity::CelebrityAdapter;
use checker_lambda::{SearchOutcome, SearchResult, SearchStore};
use history::{
    Change, ChangeKind, CheckRecord, CheckResult, MemoryError, MemoryStore, SailingIdStore,
    SailingIds, SearchId, SearchState, Store, UtcSeconds, Uuid, Version, Write,
};
use norwegian::NorwegianAdapter;
use sailing::{
    Adapter, CruiseLine, Date, FailureReason, Fetch, HttpRequest, SailingKey, Stop, TimeOfDay,
};
use serde_json::{Value, json};

use crate::{
    REHEARSAL_CELEBRITY_URL, REHEARSAL_NORWEGIAN_URL, REHEARSAL_TABLE, REHEARSAL_URLS,
    RecordedFetch, RecordedNorwegianFetch, RehearsalError, RehearsalStore, Step, StepRequest,
    StepResponse, rehearsal_celebrity_search, rehearsal_norwegian_search, run_step,
};

/// The rehearsal's Celebrity search's id, as `docs/history-table.md` gives Terry's search's.
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// The rehearsal's Norwegian search's id: the SHA-256 of
/// `norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14`.
const NORWEGIAN_ID: &str = "2ff0fe2a8d5c7d6911d7be25685ca8c843055344f397d19ad4ea4810d62b2dfe";

/// A `MemoryStore` that keeps the `META` items too, and can be emptied, or told to refuse that.
#[derive(Default)]
struct Memory {
    store: MemoryStore,
    metas: BTreeMap<SearchId, (CruiseLine, String)>,
    refuse_empty: bool,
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

impl RehearsalStore for Memory {
    /// Empties the store; the count is the writes that filled it and the `META` items.
    fn empty(&mut self) -> Result<usize, MemoryError> {
        if self.refuse_empty {
            return Err(MemoryError::CutOff);
        }
        let count = self.store.writes() + self.metas.len();
        *self = Self::default();
        Ok(count)
    }
}

fn step(number: u8) -> Step {
    Step::new(number).expect("A step from 1 to 4")
}

fn run(store: &mut Memory, number: u8) -> StepResponse {
    run_step(store, step(number)).expect("The step returns an answer")
}

/// Runs steps 1 to `last` in order on a new store.
fn through(last: u8) -> (Memory, Vec<StepResponse>) {
    let mut store = Memory::default();
    let responses = (1..=last).map(|number| run(&mut store, number)).collect();
    (store, responses)
}

fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("A real date")
}

fn ten_am(of_month: u8) -> UtcSeconds {
    UtcSeconds(1_796_083_200 + (i64::from(of_month) - 1) * 86_400 + 36_000)
}

/// The rehearsal's one Norwegian sailing: Joy's, departing 2028-01-31.
fn joy() -> SailingKey {
    SailingKey {
        cruise_line: CruiseLine::Norwegian,
        ship: "Norwegian Joy".to_owned(),
        departure: Date::new(2028, 1, 31).expect("A real date"),
    }
}

fn eclipse(departs: u8) -> SailingKey {
    SailingKey {
        cruise_line: CruiseLine::Celebrity,
        ship: "Celebrity Eclipse".to_owned(),
        departure: Date::new(2028, 1, departs).expect("A real date"),
    }
}

/// Celebrity's outcome, the answer's first.
fn celebrity(response: &StepResponse) -> &SearchOutcome {
    &response.outcomes[0]
}

/// Norwegian's outcome, the answer's second.
fn norwegian_of(response: &StepResponse) -> &SearchOutcome {
    &response.outcomes[1]
}

fn checked_outcome(outcome: &SearchOutcome) -> (&CheckRecord, &[Change]) {
    match &outcome.result {
        SearchResult::Checked { check, changes } => (check, changes),
        other => panic!("The search was checked, not {other:?}"),
    }
}

/// Celebrity's check and changes.
fn checked(response: &StepResponse) -> (&CheckRecord, &[Change]) {
    checked_outcome(celebrity(response))
}

/// Norwegian's check and changes.
fn checked_norwegian(response: &StepResponse) -> (&CheckRecord, &[Change]) {
    checked_outcome(norwegian_of(response))
}

fn change(
    of_month: u8,
    key: &SailingKey,
    kind: ChangeKind,
    before: Option<u32>,
    after: Option<u32>,
) -> Change {
    Change {
        day: day(of_month),
        key: key.clone(),
        kind,
        before,
        after,
    }
}

// The step and its payload.

#[test]
fn a_payload_of_one_step_from_1_to_4_is_read() {
    for number in 1..=4 {
        let request: StepRequest =
            serde_json::from_str(&format!("{{\"step\": {number}}}")).expect("A valid step");
        assert_eq!(request.step.number(), number);
    }
}

#[test]
fn any_other_payload_is_refused() {
    for payload in [
        "{}",
        "null",
        "[]",
        "2",
        "\"step\"",
        r#"{"step": 0}"#,
        r#"{"step": 5}"#,
        r#"{"step": -1}"#,
        r#"{"step": 256}"#,
        r#"{"step": 18446744073709551615}"#,
        r#"{"step": 2.0}"#,
        r#"{"step": 2.5}"#,
        r#"{"step": "2"}"#,
        r#"{"step": null}"#,
        r#"{"step": true}"#,
        r#"{"step": [2]}"#,
        r#"{"step": 2, "url": "https://example.com"}"#,
        r#"{"step": 2, "step": 3}"#,
        r#"{"Step": 2}"#,
    ] {
        assert!(
            serde_json::from_str::<StepRequest>(payload).is_err(),
            "{payload} is refused"
        );
    }
}

#[test]
fn an_out_of_range_step_says_why() {
    let error = serde_json::from_str::<StepRequest>(r#"{"step": 5}"#).expect_err("Refused");
    assert!(
        error
            .to_string()
            .contains("The step MUST be 1, 2, 3 or 4, not 5"),
        "{error}"
    );
    assert_eq!(Step::new(0), None);
    assert_eq!(Step::new(5), None);
}

#[test]
fn each_step_is_its_own_later_day_celebrity_at_ten_utc_and_norwegian_at_a_quarter_past() {
    for number in 1..=4 {
        assert_eq!(step(number).day(), day(number));
        assert_eq!(step(number).read_at(), ten_am(number));
        assert_eq!(
            step(number).norwegian_read_at(),
            UtcSeconds(ten_am(number).0 + 900)
        );
    }
    // 2026-12-01 10:00 UTC, and 10:15 UTC.
    assert_eq!(step(1).read_at(), UtcSeconds(1_796_119_200));
    assert_eq!(step(1).norwegian_read_at(), UtcSeconds(1_796_120_100));
}

#[test]
fn each_steps_response_is_its_fixture_byte_for_byte() {
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/celebrity/rehearsal");
    for (number, file) in [
        (1, "step-1-baseline.json"),
        (2, "step-2-changed-added-removed.json"),
        (3, "step-3-other-market.json"),
        (4, "step-4-same-as-step-2.json"),
    ] {
        let on_disk = std::fs::read(folder.join(file)).expect("The fixture is readable");
        assert_eq!(step(number).response(), on_disk.as_slice(), "{file}");
    }
}

#[test]
fn each_steps_norwegian_responses_are_the_derived_fixtures_byte_for_byte() {
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/norwegian/rehearsal");
    let joy = "JOY9MIANASCBRORJWILFMHMIA";
    let search = "steps-1-to-4-search.json".to_owned();
    let sailings = format!("steps-1-to-4-sailings-{joy}.json");
    let as_recorded = format!("steps-1-and-2-events-{joy}-27216624.json");
    let changed = format!("steps-3-and-4-events-{joy}-27216624.json");
    for (number, events) in [
        (1, &as_recorded),
        (2, &as_recorded),
        (3, &changed),
        (4, &changed),
    ] {
        let on_disk: Vec<Vec<u8>> = [&search, &sailings, events]
            .iter()
            .map(|file| std::fs::read(folder.join(file)).expect("The fixture is readable"))
            .collect();
        let served = step(number).norwegian_responses();
        for (served, on_disk) in served.iter().zip(&on_disk) {
            assert_eq!(*served, on_disk.as_slice(), "Step {number}");
        }
    }
    assert_ne!(
        step(2).norwegian_responses()[2],
        step(3).norwegian_responses()[2],
        "Step 3's events are the changed ones"
    );
    assert_eq!(
        step(3).norwegian_responses()[2],
        step(4).norwegian_responses()[2]
    );
}

#[test]
fn the_rehearsal_searches_are_terrys_two_and_its_table_its_own() {
    let search = rehearsal_celebrity_search().expect("The adapter reads it");
    assert_eq!(search.url, REHEARSAL_CELEBRITY_URL);
    assert_eq!(search.id.as_str(), TERRY_ID);
    assert_eq!(search.cruise_line, CruiseLine::Celebrity);
    let search = rehearsal_norwegian_search().expect("The adapter reads it");
    assert_eq!(search.url, REHEARSAL_NORWEGIAN_URL);
    assert_eq!(search.id.as_str(), NORWEGIAN_ID);
    assert_eq!(search.cruise_line, CruiseLine::Norwegian);
    assert_eq!(
        REHEARSAL_URLS,
        [REHEARSAL_CELEBRITY_URL, REHEARSAL_NORWEGIAN_URL]
    );
    assert_eq!(REHEARSAL_TABLE, "itinerarywatch-rehearsal");
}

#[test]
fn the_norwegian_url_is_the_recorded_searchs_filters_with_its_canonical_form() {
    assert_eq!(
        REHEARSAL_NORWEGIAN_URL,
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14"
    );
    assert_eq!(
        NorwegianAdapter.canonical_search(REHEARSAL_NORWEGIAN_URL),
        Ok("norwegian:destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14".to_owned())
    );
    // The first request the adapter makes is the one the fetch is told to expect.
    let request = norwegian::search_request(REHEARSAL_NORWEGIAN_URL).expect("A search");
    assert_eq!(request.uri(), crate::norwegian_fetch::SEARCH_REQUEST_URL);
}

// The recorded fetch.

/// Page 1 of the rehearsal's search, as the adapter asks for it.
fn page_one() -> HttpRequest {
    request(
        "POST",
        "https://www.celebritycruises.com/cruises/graph",
        0,
        "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI",
    )
}

fn request(method: &str, uri: &str, skip: u32, filters: &str) -> HttpRequest {
    let body = json!({ "query": "query ItineraryWatchSearch", "variables": {
        "filters": filters, "pagination": { "count": 24, "skip": skip } } });
    http::Request::builder()
        .method(method)
        .uri(uri)
        .body(body.to_string().into_bytes())
        .expect("A valid request")
}

#[test]
fn the_fetch_answers_page_one_once_with_the_steps_response() {
    let fetch = RecordedFetch::new(step(2));
    let response = fetch.fetch(page_one()).expect("Page 1 is answered");
    assert_eq!(response.status(), 200);
    assert_eq!(response.body().as_slice(), step(2).response());
    let again = fetch
        .fetch(page_one())
        .expect_err("A second request is refused");
    assert!(again.0.contains("asked for another"), "{}", again.0);
}

#[test]
fn the_fetch_refuses_a_request_it_has_no_recording_of() {
    let filters = "nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI";
    for (request, why) in [
        (
            request(
                "GET",
                "https://www.celebritycruises.com/cruises/graph",
                0,
                filters,
            ),
            "method",
        ),
        (
            request("POST", "https://www.celebritycruises.com/other", 0, filters),
            "not https",
        ),
        (
            request("POST", "https://example.com/cruises/graph", 0, filters),
            "not https",
        ),
        (
            request(
                "POST",
                "https://www.celebritycruises.com/cruises/graph",
                24,
                filters,
            ),
            "page 1",
        ),
        (
            request(
                "POST",
                "https://www.celebritycruises.com/cruises/graph",
                0,
                "nights:7",
            ),
            "filters",
        ),
    ] {
        let fetch = RecordedFetch::new(step(1));
        let refused = fetch.fetch(request).expect_err("Refused");
        assert!(
            refused.0.contains("no recording") && refused.0.contains(why),
            "{}",
            refused.0
        );
        // A refusal is not an answer: page 1 is still answered after it.
        assert!(fetch.fetch(page_one()).is_ok());
    }
}

#[test]
fn the_adapter_reads_each_step_through_the_fetch_with_one_request() {
    let adapter = CelebrityAdapter;
    for number in [1, 2, 4] {
        let sailings = adapter
            .read(REHEARSAL_CELEBRITY_URL, &RecordedFetch::new(step(number)))
            .expect("A read");
        assert_eq!(sailings.len(), 6, "Step {number}");
    }
    let failed = adapter
        .read(REHEARSAL_CELEBRITY_URL, &RecordedFetch::new(step(3)))
        .expect_err("Step 3 is another market");
    assert!(
        matches!(failed, sailing::ReadError::Failed(f) if f.reason == FailureReason::OtherMarket)
    );
}

// The Norwegian recorded fetch.

const JOY_SAILINGS: &str =
    "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028";
const JOY_EVENTS: &str =
    "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624";

/// A request as the adapter makes it: a `GET` with the market cookie and no body.
fn get(uri: &str) -> HttpRequest {
    http::Request::get(uri)
        .header("cookie", "ak_country=USA")
        .body(Vec::new())
        .expect("A valid request")
}

fn norwegian_search_request() -> HttpRequest {
    norwegian::search_request(REHEARSAL_NORWEGIAN_URL).expect("A search")
}

#[test]
fn the_norwegian_fetch_answers_the_three_requests_in_order_with_the_steps_responses() {
    for number in 1..=4 {
        let fetch = RecordedNorwegianFetch::new(step(number));
        let served = step(number).norwegian_responses();
        for (request, body) in [
            (norwegian_search_request(), served[0]),
            (get(JOY_SAILINGS), served[1]),
            (get(JOY_EVENTS), served[2]),
        ] {
            let response = fetch.fetch(request).expect("The request is answered");
            assert_eq!(response.status(), 200);
            assert_eq!(response.body().as_slice(), body, "Step {number}");
            // The recorded response's own headers, which the market check reads.
            assert_eq!(response.headers()["x-nclh-country"], "us");
            assert_eq!(response.headers()["content-type"], "application/json");
        }
        let again = fetch
            .fetch(get(JOY_EVENTS))
            .expect_err("A fourth request is refused");
        assert!(again.0.contains("was asked for another"), "{}", again.0);
    }
}

#[test]
fn the_norwegian_fetch_serves_the_recorded_responses_cache_values() {
    let fetch = RecordedNorwegianFetch::new(step(1));
    let cache = |response: &sailing::HttpResponse| {
        response.headers()["server-timing"]
            .to_str()
            .expect("Text")
            .to_owned()
    };
    let search = fetch.fetch(norwegian_search_request()).expect("Answered");
    let sailings = fetch.fetch(get(JOY_SAILINGS)).expect("Answered");
    let events = fetch.fetch(get(JOY_EVENTS)).expect("Answered");
    assert_eq!(cache(&search), "cdn-cache; desc=HIT");
    assert_eq!(cache(&sailings), "cdn-cache; desc=REVALIDATE");
    assert_eq!(cache(&events), "cdn-cache; desc=REVALIDATE");
}

#[test]
fn the_norwegian_fetch_refuses_a_request_it_has_no_recording_of_and_keeps_its_turn() {
    let post = http::Request::post(crate::norwegian_fetch::SEARCH_REQUEST_URL)
        .header("cookie", "ak_country=USA")
        .body(Vec::new())
        .expect("A valid request");
    let with_body = http::Request::get(crate::norwegian_fetch::SEARCH_REQUEST_URL)
        .header("cookie", "ak_country=USA")
        .body(b"x".to_vec())
        .expect("A valid request");
    let no_cookie = http::Request::get(crate::norwegian_fetch::SEARCH_REQUEST_URL)
        .body(Vec::new())
        .expect("A valid request");
    let other_cookie = http::Request::get(crate::norwegian_fetch::SEARCH_REQUEST_URL)
        .header("cookie", "ak_country=GBR")
        .body(Vec::new())
        .expect("A valid request");
    for (request, why) in [
        (post, "method"),
        (with_body, "body"),
        (no_cookie, "cookie"),
        (other_cookie, "cookie"),
        // The sailings call before the search, which is out of turn.
        (
            get(JOY_SAILINGS),
            "not https://www.ncl.com/api/v2/vacations/search",
        ),
        (
            get(
                "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0",
            ),
            "it is for",
        ),
        (
            get(
                "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&filterConfig=search-filters-configuration&limit=24&offset=24",
            ),
            "it is for",
        ),
        (get("https://example.com/api"), "it is for"),
    ] {
        let fetch = RecordedNorwegianFetch::new(step(1));
        let refused = fetch.fetch(request).expect_err("Refused");
        assert!(
            refused.0.contains("no recording") && refused.0.contains(why),
            "{}",
            refused.0
        );
        // A refusal is not an answer: the search is still the next request answered.
        assert!(fetch.fetch(norwegian_search_request()).is_ok());
    }
}

#[test]
fn the_norwegian_fetch_refuses_a_request_made_twice_or_out_of_order() {
    let fetch = RecordedNorwegianFetch::new(step(2));
    fetch.fetch(norwegian_search_request()).expect("Answered");
    let again = fetch
        .fetch(norwegian_search_request())
        .expect_err("The search is answered once");
    assert!(again.0.contains("no recording"), "{}", again.0);
    let skipped = fetch
        .fetch(get(JOY_EVENTS))
        .expect_err("The events call comes after the sailings call");
    assert!(skipped.0.contains("no recording"), "{}", skipped.0);
    assert!(fetch.fetch(get(JOY_SAILINGS)).is_ok());
    assert!(fetch.fetch(get(JOY_EVENTS)).is_ok());
}

#[test]
fn the_adapter_reads_each_step_through_the_norwegian_fetch_as_one_joy_sailing() {
    for number in 1..=4 {
        let read = NorwegianAdapter.read_with_cache(
            REHEARSAL_NORWEGIAN_URL,
            &RecordedNorwegianFetch::new(step(number)),
            &norwegian::MonotonicClock::new(),
        );
        let sailings = read
            .result
            .unwrap_or_else(|error| panic!("Step {number}: {error:?}"));
        assert_eq!(sailings.len(), 1, "Step {number}");
        assert_eq!(sailings[0].ship, "Norwegian Joy");
        assert_eq!(sailings[0].itinerary.code, "JOY9MIANASCBRORJWILFMHMIA");
        assert_eq!(
            sailings[0].departure,
            Date::new(2028, 1, 31).expect("A date")
        );
        assert_eq!(sailings[0].days.len(), 10);
        assert_eq!(read.responses.len(), 3, "Exactly the three requests");
        assert_eq!(read.dropped_outside_months, 0);
    }
}

#[test]
fn step_3s_events_change_one_ports_departure_and_nothing_else() {
    let joy = |number: u8| {
        NorwegianAdapter
            .read(
                REHEARSAL_NORWEGIAN_URL,
                &RecordedNorwegianFetch::new(step(number)),
            )
            .expect("A read")
            .remove(0)
    };
    let (before, after) = (joy(2), joy(3));
    assert_eq!(before.days.len(), after.days.len());
    let differing: Vec<_> = before
        .days
        .iter()
        .zip(&after.days)
        .filter(|(before, after)| before != after)
        .collect();
    assert_eq!(differing.len(), 1, "One day differs");
    let departure = |day: &sailing::Day| {
        day.stops()
            .iter()
            .find_map(|stop| match stop {
                Stop::Port(port) if port.name.starts_with("Oranjestad") => {
                    Some((port.arrival, port.departure))
                }
                _ => None,
            })
            .expect("Oranjestad is the port that differs")
    };
    let time = |hour| TimeOfDay::new(hour, 0).expect("A time");
    assert_eq!(departure(differing[0].0), (Some(time(11)), Some(time(20))));
    assert_eq!(departure(differing[0].1), (Some(time(11)), Some(time(22))));
    assert_eq!(joy(3), joy(4), "Step 4 serves step 3's events");
    assert_eq!(joy(1), joy(2));
}

// The four steps in order.

#[test]
fn step_1_empties_the_table_and_sets_the_baseline() {
    let (_, responses) = through(1);
    let response = &responses[0];
    assert_eq!(response.emptied, Some(0), "A new table holds nothing");
    assert_eq!(response.day, day(1));
    let (check, changes) = checked(response);
    assert_eq!(
        check,
        &CheckRecord {
            day: day(1),
            read_at: ten_am(1),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 6 },
        }
    );
    assert_eq!(changes.len(), 0, "A baseline reports nothing");
    let history = &response.history;
    assert_eq!(history.searches.len(), 2);
    let search = &history.searches[0];
    assert_eq!(search.search_id.as_str(), TERRY_ID);
    assert_eq!(search.search_url, REHEARSAL_CELEBRITY_URL);
    assert_eq!(search.checks, vec![check.clone()]);
    assert_eq!(search.listings.len(), 6);
    assert!(search.listings.iter().all(|listing| listing.listed));
    assert_eq!(search.changes.len(), 0);

    // Norwegian's baseline: its one sailing, read at 10:15 UTC, in three requests.
    let (check, changes) = checked_norwegian(response);
    assert_eq!(
        check,
        &CheckRecord {
            day: day(1),
            read_at: UtcSeconds(ten_am(1).0 + 900),
            requests: 3,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 1 },
        }
    );
    assert_eq!(changes.len(), 0, "A baseline reports nothing");
    let search = &history.searches[1];
    assert_eq!(search.search_id.as_str(), NORWEGIAN_ID);
    assert_eq!(search.search_url, REHEARSAL_NORWEGIAN_URL);
    assert_eq!(search.checks, vec![check.clone()]);
    assert_eq!(search.listings.len(), 1);
    assert!(search.listings[0].listed);
    assert_eq!(search.listings[0].key, joy());

    assert_eq!(
        history.sailings.len(),
        7,
        "Six Celebrity sailings and Joy's"
    );
    assert!(
        history
            .sailings
            .iter()
            .all(|sailing| sailing.versions.len() == 1)
    );
}

#[test]
fn step_2_shows_one_changed_one_new_and_one_removed() {
    let (_, responses) = through(2);
    let response = &responses[1];
    assert_eq!(response.emptied, None);
    let (check, changes) = checked(response);
    assert_eq!(check.result, CheckResult::Read { sailings: 6 });
    assert_eq!(check.read_at, ten_am(2));
    let mut changes = changes.to_vec();
    changes.sort_by(|a, b| a.key.cmp(&b.key));
    let expected = vec![
        change(2, &eclipse(5), ChangeKind::Removed, Some(1), None),
        change(2, &eclipse(8), ChangeKind::New, None, Some(1)),
        change(2, &eclipse(17), ChangeKind::Changed, Some(1), Some(2)),
    ];
    assert_eq!(changes, expected);
    let search = &response.history.searches[0];
    assert_eq!(search.changes, expected);
    assert_eq!(search.checks.len(), 2);
    assert_eq!(
        search.listings.len(),
        7,
        "The removed sailing keeps its listing"
    );
    let removed = search
        .listings
        .iter()
        .find(|listing| listing.key == eclipse(5))
        .expect("The removed sailing's listing");
    assert!(!removed.listed);
    assert_eq!(removed.last_listed, Some(day(1)));

    // The changed sailing's two versions differ in Oranjestad's departure, 11:00pm then 10:00pm.
    let versions = &response
        .history
        .sailings
        .iter()
        .find(|sailing| sailing.key == eclipse(17))
        .expect("The changed sailing")
        .versions;
    assert_eq!(versions.len(), 2);
    let departure = |version: &Version| {
        version
            .sailing
            .days
            .iter()
            .flat_map(sailing::Day::stops)
            .find_map(|stop| match stop {
                Stop::Port(port) if port.name.starts_with("Oranjestad") => port.departure,
                _ => None,
            })
            .expect("Oranjestad has a departure")
    };
    assert_eq!(
        departure(&versions[0]),
        TimeOfDay::new(23, 0).expect("A time")
    );
    assert_eq!(
        departure(&versions[1]),
        TimeOfDay::new(22, 0).expect("A time")
    );

    // Norwegian's sailing is unchanged: a second read at 10:15 UTC of the same version.
    let (check, changes) = checked_norwegian(response);
    assert_eq!(
        check,
        &CheckRecord {
            day: day(2),
            read_at: UtcSeconds(ten_am(2).0 + 900),
            requests: 3,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 1 },
        }
    );
    assert_eq!(changes.len(), 0);
    let search = &response.history.searches[1];
    assert_eq!(search.checks.len(), 2);
    assert_eq!(search.changes.len(), 0);
    assert_eq!(search.listings.len(), 1);
    let joy = norwegian_sailing(&response.history);
    assert_eq!(joy.versions.len(), 1);
    assert_eq!(joy.versions[0].last_read, UtcSeconds(ten_am(2).0 + 900));
}

/// The rehearsal's one Norwegian sailing in a history.
fn norwegian_sailing(history: &history_view::HistoryView) -> &history_view::SailingHistory {
    history
        .sailings
        .iter()
        .find(|sailing| sailing.key == joy())
        .expect("Joy's sailing")
}

/// A history's Celebrity sailings alone.
fn celebrity_sailings(history: &history_view::HistoryView) -> Vec<&history_view::SailingHistory> {
    history
        .sailings
        .iter()
        .filter(|sailing| sailing.key.cruise_line == CruiseLine::Celebrity)
        .collect()
}

#[test]
fn step_3_is_a_failed_read_of_another_market_that_adds_nothing() {
    let (_, responses) = through(3);
    let (before, after) = (&responses[1].history, &responses[2].history);
    let (check, changes) = checked(&responses[2]);
    assert_eq!(
        check.result.failure_reason(),
        Some(FailureReason::OtherMarket)
    );
    assert_eq!(check.requests, 1);
    assert_eq!(changes.len(), 0);
    assert_eq!(after.searches[0].checks.len(), 3);
    assert_eq!(after.searches[0].changes, before.searches[0].changes);
    assert_eq!(after.searches[0].listings, before.searches[0].listings);
    assert_eq!(
        celebrity_sailings(after),
        celebrity_sailings(before),
        "No Celebrity version was written or read"
    );
    assert_eq!(after.searches[0].last_success, Some(day(2)));

    // Norwegian's read succeeds at 10:15 UTC, with Oranjestad's departure moved.
    let (check, changes) = checked_norwegian(&responses[2]);
    assert_eq!(check.result, CheckResult::Read { sailings: 1 });
    assert_eq!(check.read_at, UtcSeconds(ten_am(3).0 + 900));
    let expected = vec![change(3, &joy(), ChangeKind::Changed, Some(1), Some(2))];
    assert_eq!(changes, expected.as_slice());
    let search = &after.searches[1];
    assert_eq!(search.changes, expected);
    assert_eq!(search.checks.len(), 3);
    assert_eq!(search.last_success, Some(day(3)));
    let versions = &norwegian_sailing(after).versions;
    assert_eq!(versions.len(), 2);
    let departure = |version: &Version| {
        version
            .sailing
            .days
            .iter()
            .flat_map(sailing::Day::stops)
            .find_map(|stop| match stop {
                Stop::Port(port) if port.name.starts_with("Oranjestad") => port.departure,
                _ => None,
            })
            .expect("Oranjestad has a departure")
    };
    assert_eq!(
        departure(&versions[0]),
        TimeOfDay::new(20, 0).expect("A time")
    );
    assert_eq!(
        departure(&versions[1]),
        TimeOfDay::new(22, 0).expect("A time")
    );
}

#[test]
fn step_4_shows_no_change_against_step_2() {
    let (_, responses) = through(4);
    let (check, changes) = checked(&responses[3]);
    assert_eq!(check.result, CheckResult::Read { sailings: 6 });
    assert_eq!(changes.len(), 0);
    let search = &responses[3].history.searches[0];
    assert_eq!(search.checks.len(), 4);
    assert_eq!(search.changes.len(), 3, "Only step 2's");
    assert_eq!(search.last_success, Some(day(4)));
    let eclipse_17 = responses[3]
        .history
        .sailings
        .iter()
        .find(|sailing| sailing.key == eclipse(17))
        .expect("The changed sailing");
    assert_eq!(eclipse_17.versions.len(), 2);
    assert_eq!(eclipse_17.versions[1].last_read, ten_am(4));

    // Norwegian: no change against step 3, which already holds the changed time.
    let (check, changes) = checked_norwegian(&responses[3]);
    assert_eq!(check.result, CheckResult::Read { sailings: 1 });
    assert_eq!(changes.len(), 0);
    let search = &responses[3].history.searches[1];
    assert_eq!(search.checks.len(), 4);
    assert_eq!(search.changes.len(), 1, "Only step 3's");
    assert_eq!(search.last_success, Some(day(4)));
    let joy = norwegian_sailing(&responses[3].history);
    assert_eq!(joy.versions.len(), 2);
    assert_eq!(joy.versions[1].last_read, UtcSeconds(ten_am(4).0 + 900));
}

// Steps out of order, or run twice.

#[test]
fn a_step_run_again_is_already_checked_and_still_shows_the_history() {
    let (mut store, responses) = through(2);
    let again = run(&mut store, 2);
    for outcome in &again.outcomes {
        assert_eq!(outcome.result, SearchResult::AlreadyChecked);
    }
    assert_eq!(again.outcomes.len(), 2, "Each search is refused for itself");
    assert_eq!(again.history, responses[1].history, "Nothing was written");
}

#[test]
fn an_earlier_step_after_a_later_one_is_refused_and_writes_nothing() {
    // Steps 1, 2 and 4, then step 3, whose day is before step 4's successful check.
    let mut store = Memory::default();
    run(&mut store, 1);
    run(&mut store, 2);
    let step_4 = run(&mut store, 4);
    let earlier = run(&mut store, 3);
    assert_eq!(earlier.outcomes.len(), 2);
    for outcome in &earlier.outcomes {
        assert_eq!(
            outcome.result,
            SearchResult::NotAfterLastSuccess {
                last_success: day(4)
            }
        );
        assert!(outcome.cache.is_none(), "Nothing was fetched");
    }
    assert_eq!(earlier.history, step_4.history);
    // A step whose day is already checked is refused as that, first.
    let (mut store, _) = through(4);
    for outcome in &run(&mut store, 3).outcomes {
        assert_eq!(outcome.result, SearchResult::AlreadyChecked);
    }
}

#[test]
fn step_1_again_empties_the_table_and_starts_over() {
    let (mut store, _) = through(4);
    let restart = run(&mut store, 1);
    assert!(restart.emptied.is_some_and(|count| count > 0));
    let (_, fresh) = through(1);
    assert_eq!(restart.history, fresh[0].history);
    assert_eq!(restart.outcomes, fresh[0].outcomes);
}

#[test]
fn step_4_straight_after_step_2_shows_no_change_on_celebrity_and_norwegians_one_change() {
    let mut store = Memory::default();
    run(&mut store, 1);
    run(&mut store, 2);
    let step_4 = run(&mut store, 4);
    let (_, changes) = checked(&step_4);
    assert_eq!(changes.len(), 0);
    // Step 3 is the step that changes Joy's port time, and it was skipped.
    let (_, changes) = checked_norwegian(&step_4);
    assert_eq!(
        changes,
        [change(4, &joy(), ChangeKind::Changed, Some(1), Some(2))]
    );
}

#[test]
fn step_3_straight_after_step_1_adds_nothing_on_celebrity_and_changes_norwegian() {
    let mut store = Memory::default();
    run(&mut store, 1);
    let step_3 = run(&mut store, 3);
    let (check, changes) = checked(&step_3);
    assert_eq!(
        check.result.failure_reason(),
        Some(FailureReason::OtherMarket)
    );
    assert_eq!(changes.len(), 0);
    let (_, changes) = checked_norwegian(&step_3);
    assert_eq!(
        changes,
        [change(3, &joy(), ChangeKind::Changed, Some(1), Some(2))]
    );
}

#[test]
fn a_later_step_on_an_empty_table_is_its_baseline() {
    let mut store = Memory::default();
    let response = run(&mut store, 2);
    let (check, changes) = checked(&response);
    assert_eq!(check.result, CheckResult::Read { sailings: 6 });
    assert_eq!(changes.len(), 0, "A first successful check is a baseline");
    let (check, changes) = checked_norwegian(&response);
    assert_eq!(check.result, CheckResult::Read { sailings: 1 });
    assert_eq!(changes.len(), 0, "Norwegian's too");

    // Step 3 on an empty table: Celebrity's failed read stores its check alone, and Norwegian's
    // read is its baseline, from the changed events.
    let mut store = Memory::default();
    let response = run(&mut store, 3);
    let (check, _) = checked(&response);
    assert!(check.result.failure_reason().is_some());
    assert_eq!(response.history.searches[0].listings.len(), 0);
    assert_eq!(celebrity_sailings(&response.history).len(), 0);
    let (check, changes) = checked_norwegian(&response);
    assert_eq!(check.result, CheckResult::Read { sailings: 1 });
    assert_eq!(changes.len(), 0);
    assert_eq!(response.history.sailings.len(), 1);
}

#[test]
fn step_1_that_cannot_empty_the_table_checks_nothing() {
    let mut store = Memory {
        refuse_empty: true,
        ..Memory::default()
    };
    let error = run_step(&mut store, step(1)).expect_err("Refused");
    assert!(matches!(error, RehearsalError::Empty(_)));
    assert!(
        error
            .to_string()
            .starts_with("Step 1 could not empty the rehearsal's table")
    );
    assert_eq!(store.metas.len(), 0);
    assert_eq!(store.store.writes(), 0);
}

// The answer's JSON.

#[test]
fn the_answer_holds_the_step_its_day_both_outcomes_and_the_history() {
    let (_, responses) = through(2);
    let value = serde_json::to_value(&responses[1]).expect("It serialises");
    let keys: Vec<&str> = value
        .as_object()
        .expect("An object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["day", "emptied", "history", "outcomes", "step"]);
    assert_eq!(value["step"], json!(2));
    assert_eq!(value["day"], json!("2026-12-02"));
    assert_eq!(value["emptied"], Value::Null);
    let outcomes = value["outcomes"].as_array().expect("A list");
    assert_eq!(outcomes.len(), 2, "Celebrity's, then Norwegian's");

    // Celebrity's outcome is as it was when the answer held it alone, as the checker's JSON.
    let celebrity = &outcomes[0];
    assert_eq!(celebrity["searchUrl"], json!(REHEARSAL_CELEBRITY_URL));
    assert_eq!(celebrity["outcome"], json!("checked"));
    assert_eq!(celebrity["searchId"], json!(TERRY_ID));
    assert_eq!(celebrity["check"]["readAt"], json!(1_796_205_600));
    assert!(
        celebrity.get("responses").is_none(),
        "No cache values for Celebrity"
    );
    assert!(celebrity.get("droppedOutsideMonths").is_none());

    // Norwegian's carries what a Norwegian read reports, as the checker's answer does.
    let norwegian = &outcomes[1];
    assert_eq!(norwegian["searchUrl"], json!(REHEARSAL_NORWEGIAN_URL));
    assert_eq!(norwegian["outcome"], json!("checked"));
    assert_eq!(norwegian["searchId"], json!(NORWEGIAN_ID));
    assert_eq!(norwegian["check"]["readAt"], json!(1_796_206_500));
    assert_eq!(norwegian["check"]["requests"], json!(3));
    assert_eq!(norwegian["changes"], json!([]));
    assert_eq!(norwegian["droppedOutsideMonths"], json!(0));
    assert_eq!(
        norwegian["responses"],
        json!([
            { "url": crate::norwegian_fetch::SEARCH_REQUEST_URL,
              "cdnCache": "HIT", "upstreamServiceTime": null },
            { "url": JOY_SAILINGS, "cdnCache": "REVALIDATE", "upstreamServiceTime": null },
            { "url": JOY_EVENTS, "cdnCache": "REVALIDATE", "upstreamServiceTime": null },
        ])
    );

    assert_eq!(
        value["history"],
        serde_json::to_value(&responses[1].history).expect("It serialises")
    );
    let ids: Vec<&str> = value["history"]["searches"]
        .as_array()
        .expect("A list")
        .iter()
        .map(|search| search["searchId"].as_str().expect("An id"))
        .collect();
    assert_eq!(
        ids,
        [TERRY_ID, NORWEGIAN_ID],
        "The history is in the outcomes' order"
    );
    let first = serde_json::to_value(&through(1).1[0]).expect("It serialises");
    assert_eq!(first["emptied"], json!(0));
}

// The answer the job summaries' renderer is tested with.

/// Where `infra/tests/test_history_summary.py` reads step 4's answer from, run in order.
const STEP_4_ANSWER: &str = "../../infra/tests/data/rehearsal-step-4.json";

/// `scripts/history_summary.py` is tested on the answer this crate gives, so that the two cannot
/// drift without a test failing. `ITINERARYWATCH_WRITE_ANSWER=1` writes it again after a change
/// to the answer's shape, which MUST then be reviewed with the renderer.
#[test]
fn the_renderers_test_answer_is_step_4s_run_in_order() {
    let (_, responses) = through(4);
    let answer = serde_json::to_value(&responses[3]).expect("It serialises");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(STEP_4_ANSWER);
    if std::env::var_os("ITINERARYWATCH_WRITE_ANSWER").is_some() {
        let text = serde_json::to_string_pretty(&answer).expect("It serialises") + "\n";
        std::fs::write(&path, text).expect("The answer is written");
    }
    let stored: Value = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .expect("The stored answer is JSON");
    assert_eq!(stored, answer);
}
