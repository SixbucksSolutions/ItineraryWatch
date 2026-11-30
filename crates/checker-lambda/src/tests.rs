//! The checker function's tests, over `history::MemoryStore` and fakes only: no test makes a
//! request to a cruise line or reaches AWS.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use history::{
    Change, ChangeKind, CheckRecord, CheckResult, MemoryError, MemoryStore, SearchId, SearchState,
    Store, UtcSeconds, Version, Write,
};
use sailing::{
    CruiseLine, Date, FailureReason, Fetch, FetchError, HttpRequest, HttpResponse, SailingKey,
};
use serde_json::json;

use crate::{
    CheckerResponse, DYNAMODB_ATTEMPT_TIMEOUT, DYNAMODB_CALL_TIMEOUT, DYNAMODB_CONNECT_TIMEOUT,
    DYNAMODB_MAX_ATTEMPTS, ErrorKind, Refused, SEARCHES_VARIABLE, Search, SearchOutcome,
    SearchResult, SearchStore, TABLE_VARIABLE, check_one, check_searches, config_from,
    dynamodb_config, utc_day,
};

/// Terry's search (D2), the default the stack configures.
const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// Its id, as `docs/history-table.md` gives it.
const TERRY_ID: &str = "3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4";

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

/// The searches variable for these URLs, as the stack writes it.
fn listed(urls: &[&str]) -> String {
    serde_json::to_string(urls).expect("A list of strings is JSON")
}

/// The configuration of these searches in the table `itinerarywatch-data`.
fn configured(urls: &[&str]) -> Result<crate::Config, Refused> {
    let searches = listed(urls);
    config_from(variables(&[
        (SEARCHES_VARIABLE, &searches),
        (TABLE_VARIABLE, "itinerarywatch-data"),
    ]))
}

/// The one search of a configuration of `url`.
fn search(url: &str) -> Search {
    configured(&[url])
        .unwrap_or_else(|refusal| panic!("{url} is configured: {refusal}"))
        .searches
        .remove(0)
}

/// The reason a configuration of these searches is refused.
fn refusal(searches: &str) -> String {
    match config_from(variables(&[
        (SEARCHES_VARIABLE, searches),
        (TABLE_VARIABLE, "itinerarywatch-data"),
    ])) {
        Ok(config) => panic!("{searches} is refused, not {config:?}"),
        Err(Refused::Malformed { variable, why }) => {
            assert_eq!(variable, SEARCHES_VARIABLE);
            why
        }
        Err(other) => panic!("{searches} is malformed, not {other:?}"),
    }
}

// The configuration.

#[test]
fn terrys_search_is_configured_with_its_id_and_line() {
    let config = configured(&[TERRY]).expect("Terry's search is configured");
    assert_eq!(config.table, "itinerarywatch-data");
    assert_eq!(
        config.searches,
        [Search {
            url: TERRY.to_owned(),
            id: SearchId::new(TERRY_ID).expect("An id"),
            cruise_line: CruiseLine::Celebrity,
        }]
    );
}

#[test]
fn searches_keep_their_configured_order() {
    let config = configured(&[OTHER, TERRY]).expect("Two searches are configured");
    let urls: Vec<&str> = config.searches.iter().map(|s| s.url.as_str()).collect();
    assert_eq!(urls, [OTHER, TERRY]);
}

#[test]
fn a_missing_variable_refuses_everything() {
    assert_eq!(
        config_from(variables(&[(TABLE_VARIABLE, "itinerarywatch-data")])),
        Err(Refused::Missing(SEARCHES_VARIABLE))
    );
    assert_eq!(
        config_from(variables(&[(SEARCHES_VARIABLE, &listed(&[TERRY]))])),
        Err(Refused::Missing(TABLE_VARIABLE))
    );
    assert_eq!(
        Refused::Missing(SEARCHES_VARIABLE).to_string(),
        "The function's configuration has no ITINERARYWATCH_SEARCHES, so no search was checked."
    );
}

#[test]
fn searches_that_are_not_a_list_of_urls_are_refused() {
    for text in [
        "",
        "not json",
        "{}",
        "\"https://x\"",
        "[1]",
        "[null]",
        "[[]]",
    ] {
        assert_eq!(
            refusal(text),
            "It is not a JSON list of search URLs.",
            "{text}"
        );
    }
    assert_eq!(refusal("[]"), "It lists no search.");
}

#[test]
fn a_url_the_celebrity_adapter_refuses_is_refused() {
    for url in [
        // The checker reads Norwegian only from E0.5-T03-S01, and no other line has an adapter.
        "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028",
        "https://www.royalcaribbean.com/cruises?search=nights:7",
        // Celebrity URLs the adapter refuses.
        "http://www.celebritycruises.com/cruises?search=nights:7",
        "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR",
        "https://www.celebritycruises.com/cruises?search=nights:7&sort=bogus",
        "https://www.celebritycruises.com/cruises",
    ] {
        let why = refusal(&listed(&[TERRY, url]));
        assert!(
            why.starts_with(
                "Search 2 is not one the Celebrity adapter, the only one until v0.5, can read: "
            ),
            "{url}: {why}"
        );
    }
}

#[test]
fn two_urls_of_one_search_are_a_duplicate() {
    let tracked = format!("{TERRY}&utm_source=mail");
    assert_eq!(
        refusal(&listed(&[OTHER, TERRY, &tracked])),
        "Search 3 is the same search as search 2."
    );
    assert_eq!(
        refusal(&listed(&[TERRY, TERRY])),
        "Search 2 is the same search as search 1."
    );
}

#[test]
fn a_table_name_dynamodb_refuses_is_refused() {
    for table in ["", "ab", "has space", "itinerarywatch/data", "é-table"] {
        let refused = config_from(variables(&[
            (SEARCHES_VARIABLE, &listed(&[TERRY])),
            (TABLE_VARIABLE, table),
        ]));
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
}

/// A fake transport: each request gets its answer, and is counted in `calls`, shared with the
/// test; `active` counts the reads in progress, and `most` the most there ever were at once.
#[derive(Clone)]
struct Fake {
    answer: Answer,
    calls: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
    most: Arc<AtomicUsize>,
}

impl Fake {
    fn new(answer: Answer) -> Self {
        Self {
            answer,
            calls: Arc::new(AtomicUsize::new(0)),
            active: Arc::new(AtomicUsize::new(0)),
            most: Arc::new(AtomicUsize::new(0)),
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
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        // Long enough that two reads at once would overlap.
        std::thread::sleep(Duration::from_millis(20));
        self.active.fetch_sub(1, Ordering::SeqCst);
        match &self.answer {
            Answer::Body(body) => Ok(http::Response::builder()
                .status(200)
                .header("content-type", "application/json; charset=utf-8")
                .header("server", "istio-envoy")
                .body(body.clone())
                .expect("A valid response")),
            Answer::Fail => Err(FetchError("No network in a unit test".to_owned())),
            Answer::Never => panic!("A request was made, and this check MUST make none"),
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

// Every search, one after another.

#[tokio::test]
async fn every_search_is_checked_one_after_another_in_order() {
    let fake = Fake::serving(STEP_1);
    let searches = configured(&[TERRY, OTHER]).expect("Two searches").searches;
    let make = {
        let fake = fake.clone();
        move || Ok::<_, FetchError>(fake.clone())
    };
    let response = check_searches(searches, Memory::default(), make, || ten_am(1))
        .await
        .expect("The clock reads a day");
    assert_eq!(response.day, day(1));
    let urls: Vec<&str> = response
        .searches
        .iter()
        .map(|outcome| outcome.search_url.as_str())
        .collect();
    assert_eq!(urls, [TERRY, OTHER]);
    // Terry's search reads the fixture; the other search's filters do not match its sailings, so
    // the adapter fails it. Each is a check, and each made its own read.
    assert!(matches!(
        &response.searches[0].result,
        SearchResult::Checked { check, .. } if check.result == CheckResult::Read { sailings: 6 }
    ));
    assert!(matches!(
        &response.searches[1].result,
        SearchResult::Checked { check, .. } if check.result.failure_reason().is_some()
    ));
    assert_eq!(fake.calls(), 2);
    assert_eq!(fake.most.load(Ordering::SeqCst), 1, "No two reads at once");
}

#[tokio::test]
async fn a_check_that_panics_stops_only_its_own_search() {
    let built = Arc::new(AtomicUsize::new(0));
    let make = {
        let built = Arc::clone(&built);
        move || {
            // The second search's client panics as it is built.
            assert_ne!(
                built.fetch_add(1, Ordering::SeqCst),
                1,
                "A panic in the second check"
            );
            Ok::<_, FetchError>(Fake::serving(STEP_1))
        }
    };
    let searches = configured(&[
        OTHER,
        TERRY,
        "https://www.celebritycruises.com/cruises?search=nights:5",
    ])
    .expect("Three searches")
    .searches;
    let response = check_searches(searches, Memory::default(), make, || ten_am(1))
        .await
        .expect("The clock reads a day");
    let names: Vec<&str> = response
        .searches
        .iter()
        .map(|outcome| outcome.result.name())
        .collect();
    assert_eq!(names, ["checked", "error", "checked"]);
    assert!(matches!(
        &response.searches[1].result,
        SearchResult::Error { kind: ErrorKind::Stopped, error }
            if error.starts_with("The check stopped before it returned: ")
    ));
}

#[tokio::test]
async fn a_clock_before_1970_checks_nothing() {
    let never = Fake::new(Answer::Never);
    let make = {
        let never = never.clone();
        move || Ok::<_, FetchError>(never.clone())
    };
    let refused = check_searches(
        configured(&[TERRY]).expect("A search").searches,
        Memory::default(),
        make,
        || UtcSeconds(-1),
    )
    .await;
    assert_eq!(refused, Err(Refused::Clock));
    assert_eq!(never.calls(), 0);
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

/// An answer of five searches, one for each outcome the checker's JSON has: a read with its
/// changes, a failed read (D9), each refusal and an error.
fn every_outcome() -> CheckerResponse {
    let searches = configured(&[
        TERRY,
        OTHER,
        "https://www.celebritycruises.com/cruises?search=nights:7|visiting:CARI",
        "https://www.celebritycruises.com/cruises?search=nights:8|visiting:CARI",
        "https://www.celebritycruises.com/cruises?search=nights:9|visiting:CARI",
    ])
    .expect("Five searches")
    .searches;
    let january = |of_month| Date::new(2028, 1, of_month).expect("A real date");
    let results = [
        SearchResult::Checked {
            check: CheckRecord {
                day: day(1),
                read_at: ten_am(1),
                requests: 1,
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
    ];
    CheckerResponse {
        day: day(1),
        searches: searches
            .into_iter()
            .zip(results)
            .map(|(search, result)| SearchOutcome {
                search_url: search.url,
                search_id: search.id,
                result,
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
            "error"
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
