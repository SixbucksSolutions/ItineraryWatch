//! The checker function's tests, over `history::MemoryStore` and fakes only: no test makes a
//! request to a cruise line or reaches AWS.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use history::{
    Change, ChangeKind, CheckRecord, CheckResult, MemoryError, MemoryStore, SailingIdStore,
    SailingIds, SearchId, SearchState, Store, UtcSeconds, Uuid, Version, Write,
};
use sailing::{
    CruiseLine, Date, FailureReason, Fetch, FetchError, HttpRequest, HttpResponse, SailingKey,
};
use serde_json::json;

use crate::{
    CacheReport, DYNAMODB_ATTEMPT_TIMEOUT, DYNAMODB_CALL_TIMEOUT, DYNAMODB_CONNECT_TIMEOUT,
    DYNAMODB_MAX_ATTEMPTS, ErrorKind, HandResponse, LineFetch, Refused, ResponseCache, Search,
    SearchOutcome, SearchResult, SearchStore, TABLE_VARIABLE, check_one, check_one_reporting,
    dynamodb_config, table_config, utc_day,
};

/// Terry's search (D2), the default the stack configures.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// Its id, as `docs/history-table.md` gives it.
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

/// Terry's Norwegian search for the same trip (docs/epics/v0.5.md), the stack's second default.
const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";

/// Another Celebrity search, with filters of its own.
const OTHER: &str = "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";

/// The rehearsal's step 1, the recorded response (`fixtures/celebrity/rehearsal/`).
const STEP_1: &str = "rehearsal/step-1-baseline.json";

/// The rehearsal's step 2: one sailing changed, one new and one removed.
const STEP_2: &str = "rehearsal/step-2-changed-added-removed.json";

/// 2026-12-01 00:00:00 UTC, as whole seconds since the epoch.
const FIRST_OF_DECEMBER: i64 = 1_796_083_200;

/// 10:00 UTC on a day of December 2026.
fn ten_am(of_month: u8) -> UtcSeconds {
    UtcSeconds(FIRST_OF_DECEMBER + (i64::from(of_month) - 1) * 86_400 + 36_000)
}

/// A day of December 2026.
fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("A real date")
}

/// A fixture's bytes, from `fixtures/celebrity/`.
fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// A lookup over a fixed set of variables, in place of the environment.
fn variables(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let map: BTreeMap<String, String> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    move |name| map.get(name).cloned()
}

/// The search at `url`, on Celebrity's site or Norwegian's, with its id and line, as
/// `checker::days_searches` gives it from a watch.
fn search(url: &str) -> Search {
    let line = if url.starts_with("https://www.ncl.com/") {
        CruiseLine::Norwegian
    } else {
        CruiseLine::Celebrity
    };
    Search {
        url: url.to_owned(),
        id: checker::line_search_id(line, url)
            .unwrap_or_else(|why| panic!("{url} is a search: {why}")),
        cruise_line: line,
    }
}

#[test]
fn a_table_name_dynamodb_refuses_is_refused() {
    for table in ["", "ab", "has space", "itinerarywatch/data", "é-table"] {
        let refused = table_config(variables(&[(TABLE_VARIABLE, table)]));
        assert_eq!(
            refused,
            Err(Refused::Malformed {
                variable: TABLE_VARIABLE,
                why: "It is not a DynamoDB table's name.".to_owned(),
            }),
            "{table}"
        );
    }
}

// The DynamoDB client's configuration.

/// Lambda's variables for the region and the role's credentials, with placeholder values.
const LAMBDA_VARIABLES: [(&str, &str); 4] = [
    ("AWS_REGION", "us-east-2"),
    ("AWS_ACCESS_KEY_ID", "placeholder-key"),
    ("AWS_SECRET_ACCESS_KEY", "placeholder-secret"),
    ("AWS_SESSION_TOKEN", "placeholder-token"),
];

#[test]
fn every_dynamodb_call_is_bounded() {
    let config = dynamodb_config(variables(&LAMBDA_VARIABLES)).expect("A configuration");
    assert_eq!(
        config.region().map(ToString::to_string).as_deref(),
        Some("us-east-2")
    );
    let timeouts = config.timeout_config().expect("Timeouts are set");
    assert_eq!(timeouts.connect_timeout(), Some(DYNAMODB_CONNECT_TIMEOUT));
    assert_eq!(
        timeouts.operation_attempt_timeout(),
        Some(DYNAMODB_ATTEMPT_TIMEOUT)
    );
    assert_eq!(timeouts.operation_timeout(), Some(DYNAMODB_CALL_TIMEOUT));
    let retries = config.retry_config().expect("Retries are set");
    assert_eq!(retries.max_attempts(), DYNAMODB_MAX_ATTEMPTS);
    // An attempt fits inside a call, and every attempt has its own bound.
    assert!(DYNAMODB_CONNECT_TIMEOUT < DYNAMODB_ATTEMPT_TIMEOUT);
    assert!(DYNAMODB_ATTEMPT_TIMEOUT < DYNAMODB_CALL_TIMEOUT);
    assert_eq!(DYNAMODB_CALL_TIMEOUT, Duration::from_secs(15));
}

#[test]
fn a_missing_region_or_key_refuses_and_names_no_value() {
    for missing in ["AWS_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"] {
        let rest: Vec<(&str, &str)> = LAMBDA_VARIABLES
            .iter()
            .copied()
            .filter(|(name, _)| *name != missing)
            .collect();
        let refused = dynamodb_config(variables(&rest)).expect_err(missing);
        assert!(matches!(refused, Refused::Missing(name) if name == missing));
        assert!(!refused.to_string().contains("placeholder"), "{refused}");
    }
    let without_token: Vec<(&str, &str)> = LAMBDA_VARIABLES[..3].to_vec();
    assert!(dynamodb_config(variables(&without_token)).is_ok());
}

// The UTC day.

#[test]
fn the_utc_day_turns_at_midnight_utc() {
    assert_eq!(utc_day(UtcSeconds(0)), Date::new(1970, 1, 1));
    assert_eq!(utc_day(UtcSeconds(FIRST_OF_DECEMBER)), Some(day(1)));
    assert_eq!(
        utc_day(UtcSeconds(FIRST_OF_DECEMBER - 1)),
        Date::new(2026, 11, 30)
    );
    assert_eq!(utc_day(ten_am(1)), Some(day(1)));
    assert_eq!(
        utc_day(UtcSeconds(FIRST_OF_DECEMBER + 86_399)),
        Some(day(1))
    );
    assert_eq!(utc_day(UtcSeconds(-1)), None);
}

// One search's check.

/// A `MemoryStore` that also keeps the `META` items, and can be told to refuse them.
#[derive(Default)]
struct Memory {
    store: MemoryStore,
    metas: BTreeMap<SearchId, (CruiseLine, String)>,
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
        if self.refuse_meta {
            return Err(MemoryError::CutOff);
        }
        self.metas
            .insert(search.clone(), (cruise_line, search_url.to_owned()));
        Ok(())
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
    /// Norwegian's API: each URL's `200`, with the US market's header and this `cdn-cache`; a URL
    /// not listed panics.
    Routes(Arc<BTreeMap<String, (Vec<u8>, &'static str)>>),
}

/// A fake transport: each request gets its answer, and is counted in `calls`, shared with the
/// test.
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

    fn serving(name: &str) -> Self {
        Self::new(Answer::Body(fixture(name)))
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Fetch for Fake {
    fn fetch(&self, request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.answer {
            Answer::Body(body) => Ok(http::Response::builder()
                .status(200)
                .header("content-type", "application/json; charset=utf-8")
                .header("server", "istio-envoy")
                .body(body.clone())
                .expect("A valid response")),
            Answer::Fail => Err(FetchError("No network in a unit test".to_owned())),
            Answer::Never => panic!("A request was made, and this check MUST make none"),
            Answer::Routes(routes) => {
                let url = request.uri().to_string();
                let (body, cdn) = routes
                    .get(&url)
                    .unwrap_or_else(|| panic!("No test serves {url}"));
                Ok(http::Response::builder()
                    .status(200)
                    .header("content-type", "application/json")
                    .header("x-nclh-country", "us")
                    .header("server-timing", format!("cdn-cache; desc={cdn}"))
                    .header("x-envoy-upstream-service-time", "156")
                    .body(body.clone())
                    .expect("A valid response"))
            }
        }
    }
}

/// One check of Terry's search on a day of December 2026, at 10:00 UTC.
fn check_terry(store: &mut Memory, fetch: Result<Fake, FetchError>, of_month: u8) -> SearchResult {
    let clock = move || ten_am(of_month);
    check_one(store, &search(TERRY), fetch, day(of_month), &clock)
}

/// The changes of a checked search, which the test knows was checked.
fn changes_of(result: SearchResult) -> (CheckRecord, Vec<Change>) {
    match result {
        SearchResult::Checked { check, changes } => (check, changes),
        other => panic!("The search was checked, not {other:?}"),
    }
}

#[test]
fn the_first_check_is_the_baseline_and_writes_the_meta_item() {
    let mut store = Memory::default();
    let fake = Fake::serving(STEP_1);
    let (check, changes) = changes_of(check_terry(&mut store, Ok(fake.clone()), 1));
    assert_eq!(check.day, day(1));
    assert_eq!(check.read_at, ten_am(1));
    assert_eq!(check.requests, 1);
    assert_eq!(check.result, CheckResult::Read { sailings: 6 });
    assert!(
        changes.is_empty(),
        "A baseline reports nothing: {changes:?}"
    );
    assert_eq!(fake.calls(), 1);
    let id = SearchId::new(TERRY_ID).expect("An id");
    assert_eq!(
        store.metas.get(&id),
        Some(&(CruiseLine::Celebrity, TERRY.to_owned()))
    );
    assert_eq!(store.checks(&id).expect("Checks").len(), 1);
}

#[test]
fn the_next_day_reports_the_changes() {
    let mut store = Memory::default();
    changes_of(check_terry(&mut store, Ok(Fake::serving(STEP_1)), 1));
    let (check, changes) = changes_of(check_terry(&mut store, Ok(Fake::serving(STEP_2)), 2));
    assert_eq!(check.day, day(2));
    let mut kinds: Vec<ChangeKind> = changes.iter().map(|change| change.kind).collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [ChangeKind::New, ChangeKind::Changed, ChangeKind::Removed]
    );
    assert!(changes.iter().all(|change| change.day == day(2)));
}

#[test]
fn a_day_already_checked_is_refused_with_no_request() {
    let mut store = Memory::default();
    changes_of(check_terry(&mut store, Ok(Fake::serving(STEP_1)), 1));
    let never = Fake::new(Answer::Never);
    assert_eq!(
        check_terry(&mut store, Ok(never.clone()), 1),
        SearchResult::AlreadyChecked
    );
    assert_eq!(never.calls(), 0);
}

#[test]
fn a_day_before_the_last_success_is_refused_with_no_request() {
    let mut store = Memory::default();
    changes_of(check_terry(&mut store, Ok(Fake::serving(STEP_1)), 2));
    let never = Fake::new(Answer::Never);
    assert_eq!(
        check_terry(&mut store, Ok(never.clone()), 1),
        SearchResult::NotAfterLastSuccess {
            last_success: day(2)
        }
    );
    assert_eq!(never.calls(), 0);
}

#[test]
fn a_failed_read_is_a_check_with_its_reason() {
    let mut store = Memory::default();
    let (check, changes) = changes_of(check_terry(&mut store, Ok(Fake::new(Answer::Fail)), 1));
    assert_eq!(check.requests, 1);
    assert_eq!(
        check.result.failure_reason(),
        Some(FailureReason::Unreachable)
    );
    assert_eq!(changes, []);
}

#[test]
fn a_client_that_cannot_be_built_is_an_error_and_nothing_is_checked() {
    let mut store = Memory::default();
    let result = check_terry(
        &mut store,
        Err(FetchError(
            "The HTTP client could not be built: no TLS".to_owned(),
        )),
        1,
    );
    assert_eq!(
        result,
        SearchResult::Error {
            kind: ErrorKind::Client,
            error: "The HTTP client could not be built: no TLS".to_owned(),
        }
    );
    let id = SearchId::new(TERRY_ID).expect("An id");
    assert_eq!(store.checks(&id).expect("Checks"), []);
}

#[test]
fn a_meta_item_the_store_refuses_stops_the_check_before_any_request() {
    let mut store = Memory {
        refuse_meta: true,
        ..Memory::default()
    };
    let never = Fake::new(Answer::Never);
    let result = check_terry(&mut store, Ok(never.clone()), 1);
    assert!(
        matches!(&result, SearchResult::Error { kind: ErrorKind::Store, error } if error.starts_with("The store failed: ")),
        "{result:?}"
    );
    assert_eq!(never.calls(), 0);
}

// Norwegian's search, through the Norwegian adapter.

/// Norwegian's search request for Terry's search.
const NORWEGIAN_SEARCH_URL: &str = "https://www.ncl.com/api/v2/vacations/search?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc&filterConfig=search-filters-configuration&limit=24&offset=0";

/// Norwegian Joy's sailings request and events request, from the recorded search.
const JOY_SAILINGS_URL: &str =
    "https://www.ncl.com/api/vacations/sailings/JOY9MIANASCBRORJWILFMHMIA?dates=Jan-2028";
const JOY_EVENTS_URL: &str =
    "https://www.ncl.com/api/vacations/events/JOY9MIANASCBRORJWILFMHMIA/package/27216624";

/// A Norwegian fixture's bytes, from `fixtures/norwegian/`.
fn norwegian_fixture(name: &str) -> Vec<u8> {
    fixture(&format!("../norwegian/{name}"))
}

/// A transport serving Terry's Norwegian search cut to Norwegian Joy alone, from the responses
/// recorded on 2026-11-30: the search, Joy's sailings and Joy's events.
fn joy() -> Fake {
    let mut search: serde_json::Value =
        serde_json::from_slice(&norwegian_fixture("recorded-2026-11-30-search.json"))
            .expect("The recorded search is JSON");
    let joy = search["itineraries"]
        .as_array()
        .expect("Itineraries")
        .iter()
        .find(|itinerary| itinerary["code"] == "JOY9MIANASCBRORJWILFMHMIA")
        .expect("The recorded search lists Joy")
        .clone();
    search["itineraries"] = json!([joy]);
    search["total"] = json!(1);
    let routes = BTreeMap::from([
        (
            NORWEGIAN_SEARCH_URL.to_owned(),
            (search.to_string().into_bytes(), "HIT"),
        ),
        (
            JOY_SAILINGS_URL.to_owned(),
            (
                norwegian_fixture("recorded-2026-11-30-sailings-JOY9MIANASCBRORJWILFMHMIA.json"),
                "REVALIDATE",
            ),
        ),
        (
            JOY_EVENTS_URL.to_owned(),
            (
                norwegian_fixture(
                    "recorded-2026-11-30-events-JOY9MIANASCBRORJWILFMHMIA-27216624.json",
                ),
                "MISS",
            ),
        ),
    ]);
    Fake::new(Answer::Routes(Arc::new(routes)))
}

/// Joy's three responses' cache values, as the answer shows them.
fn joy_responses() -> Vec<ResponseCache> {
    [
        (NORWEGIAN_SEARCH_URL, "HIT"),
        (JOY_SAILINGS_URL, "REVALIDATE"),
        (JOY_EVENTS_URL, "MISS"),
    ]
    .into_iter()
    .map(|(url, cdn)| ResponseCache {
        url: url.to_owned(),
        cdn_cache: Some(cdn.to_owned()),
        upstream_service_time: Some("156".to_owned()),
    })
    .collect()
}

#[test]
fn a_norwegian_search_is_read_by_the_norwegian_adapter_with_its_cache_values() {
    let mut store = Memory::default();
    let fake = joy();
    let search = search(NORWEGIAN);
    let (result, cache) =
        check_one_reporting(&mut store, &search, Ok(fake.clone()), day(1), &|| ten_am(1));
    let (check, changes) = changes_of(result);
    assert_eq!(
        check.requests, 3,
        "The search, Joy's sailings and Joy's events"
    );
    assert_eq!(check.result, CheckResult::Read { sailings: 1 });
    assert!(changes.is_empty(), "A baseline reports nothing");
    assert_eq!(fake.calls(), 3);
    let cache = cache.expect("A Norwegian read reports its cache values");
    assert_eq!(cache.responses, joy_responses());
    assert_eq!(cache.dropped_outside_months, 0);
    assert_eq!(
        store.metas.get(&search.id),
        Some(&(CruiseLine::Norwegian, NORWEGIAN.to_owned()))
    );
    // The sailing is stored under Norwegian's line, by its ship and departure date.
    let listed: Vec<SailingKey> = store
        .store
        .search_state(&search.id)
        .expect("A state")
        .listings
        .into_keys()
        .collect();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].cruise_line, CruiseLine::Norwegian);
    assert_eq!(listed[0].ship, "Norwegian Joy");
}

#[test]
fn a_failed_norwegian_read_is_a_check_with_whatever_responses_came_back() {
    let mut store = Memory::default();
    let search = search(NORWEGIAN);
    let (result, cache) = check_one_reporting(
        &mut store,
        &search,
        Ok(Fake::new(Answer::Fail)),
        day(1),
        &|| ten_am(1),
    );
    let (check, _) = changes_of(result);
    assert_eq!(check.requests, 1);
    assert_eq!(
        check.result.failure_reason(),
        Some(FailureReason::Unreachable)
    );
    assert_eq!(
        cache,
        Some(CacheReport {
            responses: Vec::new(),
            dropped_outside_months: 0,
        }),
        "The read ran, and no response came back"
    );
}

#[test]
fn a_celebrity_search_is_read_by_the_celebrity_adapter_and_reports_no_cache() {
    let mut store = Memory::default();
    let (result, cache) = check_one_reporting(
        &mut store,
        &search(TERRY),
        Ok(Fake::serving(STEP_1)),
        day(1),
        &|| ten_am(1),
    );
    let (check, _) = changes_of(result);
    assert_eq!(check.result, CheckResult::Read { sailings: 6 });
    assert_eq!(cache, None);
}

#[test]
fn a_norwegian_check_refused_before_its_read_reports_no_cache() {
    let mut store = Memory::default();
    let search = search(NORWEGIAN);
    changes_of(check_one(&mut store, &search, Ok(joy()), day(1), &|| {
        ten_am(1)
    }));
    let never = Fake::new(Answer::Never);
    let (result, cache) =
        check_one_reporting(&mut store, &search, Ok(never.clone()), day(1), &|| {
            ten_am(1)
        });
    assert_eq!(result, SearchResult::AlreadyChecked);
    assert_eq!(cache, None);
    assert_eq!(never.calls(), 0);
}

#[test]
fn each_lines_real_client_builds() {
    for line in [CruiseLine::Celebrity, CruiseLine::Norwegian] {
        let fetch = LineFetch::new(line).expect("The client builds");
        let matches = matches!(
            (line, &fetch),
            (CruiseLine::Celebrity, LineFetch::Celebrity(_))
                | (CruiseLine::Norwegian, LineFetch::Norwegian(_))
        );
        assert!(matches, "{line:?}'s own client");
    }
}

// The answer's JSON.

/// Where `infra/tests/test_history_summary.py` and `infra.yml` read the checker's answer from.
const CHECKER_ANSWER: &str = "../../infra/tests/data/checker-answer.json";

/// A change on 2026-12-01 to the Celebrity Eclipse sailing departing on `departure`.
fn eclipse_change(
    departure: Date,
    kind: ChangeKind,
    before: Option<u32>,
    after: Option<u32>,
) -> Change {
    Change {
        day: day(1),
        key: SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
            departure,
        },
        kind,
        before,
        after,
    }
}

/// An answer of six outcomes, one for each the checker's JSON has: a read with its changes, a
/// failed read (D9), each refusal, an error, and a Norwegian failed read with its cache values. An
/// invocation's answer holds one; the renderer is tested on every kind at once.
fn every_outcome() -> HandResponse {
    let searches = [
        TERRY,
        OTHER,
        "https://www.celebritycruises.com/cruises?search=nights:7|visiting:CARI",
        "https://www.celebritycruises.com/cruises?search=nights:8|visiting:CARI",
        "https://www.celebritycruises.com/cruises?search=nights:9|visiting:CARI",
        NORWEGIAN,
    ]
    .map(search);
    let january = |of_month| Date::new(2028, 1, of_month).expect("A real date");
    let results = [
        SearchResult::Checked {
            check: CheckRecord {
                day: day(1),
                read_at: ten_am(1),
                requests: 1,
                elapsed_ms: None,
                result: CheckResult::Read { sailings: 6 },
            },
            changes: vec![
                eclipse_change(january(5), ChangeKind::Removed, Some(1), None),
                eclipse_change(january(8), ChangeKind::New, None, Some(1)),
                eclipse_change(january(17), ChangeKind::Changed, Some(1), Some(2)),
            ],
        },
        SearchResult::Checked {
            check: CheckRecord {
                day: day(1),
                read_at: ten_am(1),
                requests: 1,
                elapsed_ms: None,
                result: CheckResult::Failed(sailing::Failure {
                    reason: FailureReason::OtherMarket,
                    detail: "The sailings read are priced in CAD, not only USD.".to_owned(),
                }),
            },
            changes: Vec::new(),
        },
        SearchResult::AlreadyChecked,
        SearchResult::NotAfterLastSuccess {
            last_success: day(2),
        },
        SearchResult::Error {
            kind: ErrorKind::Store,
            error: "The store failed: DynamoDB failed: throttled".to_owned(),
        },
        SearchResult::Checked {
            check: CheckRecord {
                day: day(1),
                read_at: ten_am(1),
                requests: 2,
                elapsed_ms: None,
                result: CheckResult::Failed(sailing::Failure {
                    reason: FailureReason::Unreachable,
                    detail: "Joy's sailings call got no response.".to_owned(),
                }),
            },
            changes: Vec::new(),
        },
    ];
    let mut caches = vec![None; 5];
    caches.push(Some(CacheReport {
        responses: vec![
            ResponseCache {
                url: NORWEGIAN_SEARCH_URL.to_owned(),
                cdn_cache: Some("HIT".to_owned()),
                upstream_service_time: Some("156".to_owned()),
            },
            ResponseCache {
                url: JOY_EVENTS_URL.to_owned(),
                cdn_cache: None,
                upstream_service_time: None,
            },
        ],
        dropped_outside_months: 2,
    }));
    HandResponse {
        day: day(1),
        search_id: SearchId::new(TERRY_ID).expect("An id"),
        searches: searches
            .into_iter()
            .zip(results)
            .zip(caches)
            .map(|((search, result), cache)| SearchOutcome {
                search_url: search.url,
                search_id: search.id,
                result,
                cache,
            })
            .collect(),
    }
}

/// The answer is the shape the crate's rustdoc gives, and `scripts/history_summary.py` is tested
/// on it as pinned in `infra/tests/data/checker-answer.json`, so that the two cannot drift without
/// a test failing. `ITINERARYWATCH_WRITE_ANSWER=1` writes it again after a change to the answer's
/// shape, which MUST then be reviewed with the renderer.
#[test]
fn the_answer_is_written_as_the_crate_documents_it() {
    let answer = serde_json::to_value(every_outcome()).expect("The answer is JSON");
    assert_eq!(answer["day"], "2026-12-01");
    assert_eq!(answer["searchId"], TERRY_ID);
    let outcomes: Vec<&str> = answer["searches"]
        .as_array()
        .expect("A list")
        .iter()
        .map(|search| search["outcome"].as_str().expect("A name"))
        .collect();
    assert_eq!(
        outcomes,
        [
            "checked",
            "checked",
            "already_checked",
            "not_after_last_success",
            "error",
            "checked"
        ]
    );
    let first = &answer["searches"][0];
    assert_eq!(first["searchUrl"], TERRY);
    assert_eq!(first["searchId"], TERRY_ID);
    assert_eq!(
        first["check"],
        json!({
            "day": "2026-12-01",
            "readAt": ten_am(1).0,
            "requests": 1,
            "result": { "outcome": "read", "sailings": 6 }
        })
    );
    assert_eq!(first["changes"][1]["kind"], "new");
    assert_eq!(first["changes"][1]["before"], json!(null));
    assert_eq!(first["changes"][1]["after"], 1);
    for celebrity in &answer["searches"].as_array().expect("A list")[..5] {
        assert!(celebrity.get("responses").is_none(), "{celebrity}");
        assert!(
            celebrity.get("droppedOutsideMonths").is_none(),
            "{celebrity}"
        );
    }
    assert_eq!(
        answer["searches"][1]["check"]["result"],
        json!({
            "outcome": "failed",
            "reason": "other_market",
            "detail": "The sailings read are priced in CAD, not only USD."
        })
    );
    assert_eq!(answer["searches"][3]["lastSuccess"], "2026-12-02");
    assert_eq!(answer["searches"][4]["kind"], "store");
    let norwegian = &answer["searches"][5];
    assert_eq!(norwegian["searchUrl"], NORWEGIAN);
    assert_eq!(
        norwegian["responses"],
        json!([
            { "url": NORWEGIAN_SEARCH_URL, "cdnCache": "HIT", "upstreamServiceTime": "156" },
            { "url": JOY_EVENTS_URL, "cdnCache": null, "upstreamServiceTime": null }
        ])
    );
    assert_eq!(norwegian["droppedOutsideMonths"], 2);

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(CHECKER_ANSWER);
    if std::env::var_os("ITINERARYWATCH_WRITE_ANSWER").is_some() {
        let text = serde_json::to_string_pretty(&answer).expect("It serialises") + "\n";
        std::fs::write(&path, text).expect("The answer is written");
    }
    let stored: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .expect("The stored answer is JSON");
    assert_eq!(stored, answer);
}

#[test]
fn each_name_is_as_on_the_wire() {
    for kind in [
        ErrorKind::NotASearch,
        ErrorKind::Client,
        ErrorKind::Store,
        ErrorKind::Inconsistent,
        ErrorKind::Stopped,
    ] {
        assert_eq!(
            serde_json::to_value(kind).expect("JSON"),
            json!(kind.name())
        );
    }
}

// The table alone, for the functions that read the searches from the watches (E0.7-T02-S02).

#[test]
fn the_table_alone_is_the_configuration_of_a_function_that_reads_the_watches() {
    assert_eq!(
        table_config(variables(&[(TABLE_VARIABLE, "itinerarywatch-data")])),
        Ok("itinerarywatch-data".to_owned())
    );
    // The searches' old variable is neither needed nor read, even when it is nonsense.
    assert_eq!(
        table_config(variables(&[
            (TABLE_VARIABLE, "itinerarywatch-data"),
            ("ITINERARYWATCH_SEARCHES", "not json"),
        ])),
        Ok("itinerarywatch-data".to_owned())
    );
    assert_eq!(
        table_config(variables(&[("ITINERARYWATCH_SEARCHES", "[]")])),
        Err(Refused::Missing(TABLE_VARIABLE))
    );
    let refused = table_config(variables(&[(TABLE_VARIABLE, "no")])).expect_err("Refused");
    assert!(
        matches!(&refused, Refused::Malformed { variable, .. } if *variable == TABLE_VARIABLE),
        "{refused:?}"
    );
    assert!(!refused.to_string().contains("\"no\""), "{refused}");
}
