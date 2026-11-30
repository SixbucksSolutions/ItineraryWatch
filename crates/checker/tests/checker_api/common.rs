//! The fake `Fetch`, the fixtures, the rehearsal's four steps and a digest of what a store holds,
//! which the test modules share.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use celebrity::CelebrityAdapter;
use checker::{CheckError, Checked, check_search, search_id};
use history::{
    Change, CheckRecord, MemoryError, MemoryStore, SearchId, SearchState, Store, UtcSeconds,
    Version,
};
use sailing::{
    Adapter, CruiseLine, Date, Fetch, FetchError, HttpRequest, HttpResponse, Sailing, SailingKey,
};
use serde_json::{Value, json};

/// Terry's example search (D2), which is the rehearsal's search.
pub(crate) const TERRY: &str = "https://www.celebritycruises.com/cruises?search=nights:9~11,gte12|startDate:2028-01-01~2028-01-31|visiting:CARI&sort=by:NIGHTS|order:DESC&country=USA&currency=USD";

/// The rehearsal's four responses, step 1 first, in `fixtures/celebrity/rehearsal/`.
const STEP_FILES: [&str; 4] = [
    "rehearsal/step-1-baseline.json",
    "rehearsal/step-2-changed-added-removed.json",
    "rehearsal/step-3-other-market.json",
    "rehearsal/step-4-same-as-step-2.json",
];

/// A fixture's bytes, from `fixtures/celebrity/`.
pub(crate) fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/celebrity")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("Cannot read {}: {error}", path.display()))
}

/// What a fake `Fetch` does with one request.
#[derive(Clone)]
pub(crate) enum Answer {
    /// Gives this response.
    Respond(HttpResponse),
    /// Gives no response, as a failed connection does.
    Fail(String),
    /// Panics: the test says no request MUST be made.
    Never,
}

/// A fake transport. It gives each request the next answer it was built with, the last one again
/// when the requests outnumber the answers, and counts the requests.
pub(crate) struct FakeFetch {
    answers: Vec<Answer>,
    calls: Cell<usize>,
}

impl FakeFetch {
    /// A transport that gives these answers, one a request.
    pub(crate) fn scripted(answers: Vec<Answer>) -> Self {
        assert!(!answers.is_empty(), "A transport needs an answer");
        Self {
            answers,
            calls: Cell::new(0),
        }
    }

    /// A transport that answers every request with the fixture, as a `200` JSON body.
    pub(crate) fn serving_fixture(name: &str) -> Self {
        Self::serving_pages(vec![fixture(name)])
    }

    /// A transport that answers each request with the next body, as a `200` JSON body.
    pub(crate) fn serving_pages(bodies: Vec<Vec<u8>>) -> Self {
        Self::scripted(
            bodies
                .into_iter()
                .map(|body| Answer::Respond(json_200(body)))
                .collect(),
        )
    }

    /// A transport that answers with Akamai's "Access Denied" page and a `403`.
    pub(crate) fn akamai_denied() -> Self {
        let response = http::Response::builder()
            .status(403)
            .header("content-type", "text/html")
            .header("server", "AkamaiGHost")
            .body(fixture("constructed-akamai-access-denied.html"))
            .expect("A valid response");
        Self::scripted(vec![Answer::Respond(response)])
    }

    /// A transport whose every request gets no response.
    pub(crate) fn failing(message: &str) -> Self {
        Self::scripted(vec![Answer::Fail(message.to_owned())])
    }

    /// A transport that panics if it is asked for anything.
    pub(crate) fn never() -> Self {
        Self::scripted(vec![Answer::Never])
    }

    /// How many requests it was given.
    pub(crate) fn calls(&self) -> usize {
        self.calls.get()
    }
}

impl Fetch for FakeFetch {
    fn fetch(&self, _request: HttpRequest) -> Result<HttpResponse, FetchError> {
        let number = self.calls.get();
        self.calls.set(number + 1);
        match &self.answers[number.min(self.answers.len() - 1)] {
            Answer::Respond(response) => Ok(response.clone()),
            Answer::Fail(message) => Err(FetchError(message.clone())),
            Answer::Never => panic!("A request was made, and this check MUST make none"),
        }
    }
}

/// A `200` with the headers the recorded response had, and a body.
pub(crate) fn json_200(body: Vec<u8>) -> HttpResponse {
    http::Response::builder()
        .status(200)
        .header("content-type", "application/json; charset=utf-8")
        .header("server", "istio-envoy")
        .body(body)
        .expect("A valid response")
}

/// A day of December 2026: the UTC day a check is for.
pub(crate) fn day(of_month: u8) -> Date {
    Date::new(2026, 12, of_month).expect("The test's day is a real date")
}

/// 10:00 UTC on a day of December 2026, as whole seconds since the epoch.
pub(crate) fn ten_am(of_month: u8) -> UtcSeconds {
    // 2026-12-01 00:00 UTC.
    const FIRST: i64 = 1_796_083_200;
    UtcSeconds(FIRST + (i64::from(of_month) - 1) * 86_400 + 36_000)
}

/// A date in January 2028, where every sailing of the fixtures departs.
pub(crate) fn january(of_month: u8) -> Date {
    Date::new(2028, 1, of_month).expect("The test's date is a real date")
}

/// The key of a Celebrity sailing of `ship` departing on a day of January 2028.
pub(crate) fn key(ship: &str, departs: u8) -> SailingKey {
    SailingKey {
        cruise_line: CruiseLine::Celebrity,
        ship: ship.to_owned(),
        departure: january(departs),
    }
}

/// The key of a Celebrity Eclipse sailing departing on a day of January 2028.
pub(crate) fn eclipse(departs: u8) -> SailingKey {
    key("Celebrity Eclipse", departs)
}

/// The key of a Celebrity Ascent sailing departing on a day of January 2028.
pub(crate) fn ascent(departs: u8) -> SailingKey {
    key("Celebrity Ascent", departs)
}

/// The search's canonical form, as the Celebrity adapter gives it.
pub(crate) fn canonical(url: &str) -> String {
    CelebrityAdapter
        .canonical_search(url)
        .unwrap_or_else(|error| panic!("{url} is a search: {error:?}"))
}

/// The id of a search URL, as the check routine makes it.
pub(crate) fn id_of(url: &str) -> SearchId {
    search_id(&canonical(url))
}

/// One check of `url` for the UTC day `of_month` of December 2026, with a clock that reads
/// 10:00 UTC of that day, through the Celebrity adapter.
pub(crate) fn check(
    store: &mut MemoryStore,
    url: &str,
    fetch: &FakeFetch,
    of_month: u8,
) -> Result<Checked, CheckError<MemoryError>> {
    let clock = move || ten_am(of_month);
    check_search(store, &CelebrityAdapter, url, fetch, day(of_month), &clock)
}

/// A check that the test knows is accepted.
pub(crate) fn check_ok(
    store: &mut MemoryStore,
    url: &str,
    fetch: &FakeFetch,
    of_month: u8,
) -> Checked {
    check(store, url, fetch, of_month)
        .unwrap_or_else(|error| panic!("The check for day {of_month} is accepted: {error:?}"))
}

/// What the adapter reads from a fixture of `fixtures/celebrity/`, in its one request.
pub(crate) fn read_fixture(name: &str) -> Vec<Sailing> {
    let fetch = FakeFetch::serving_fixture(name);
    let sailings = CelebrityAdapter
        .read(TERRY, &fetch)
        .unwrap_or_else(|error| panic!("{name} reads: {error:?}"));
    assert_eq!(fetch.calls(), 1, "{name} is read in one request");
    sailings
}

/// One sailing of a fixture, by its key.
pub(crate) fn sailing_in(name: &str, key: &SailingKey) -> Sailing {
    read_fixture(name)
        .into_iter()
        .find(|sailing| &sailing.key() == key)
        .unwrap_or_else(|| panic!("{name} lists {key:?}"))
}

/// The keys of every sailing step 1 or step 2 lists, which are every sailing the rehearsal reads.
pub(crate) fn rehearsal_keys() -> Vec<SailingKey> {
    let mut keys: Vec<SailingKey> = STEP_FILES[..2]
        .iter()
        .flat_map(|file| read_fixture(file))
        .map(|sailing| sailing.key())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The rehearsal: Terry's search, checked through the four steps' responses, step `n` on the UTC
/// day `n` of December 2026, into one in-memory store.
pub(crate) struct Rehearsal {
    /// The store every step is checked into.
    pub(crate) store: MemoryStore,
    /// The search's id.
    pub(crate) id: SearchId,
}

impl Rehearsal {
    /// A rehearsal before its first step.
    pub(crate) fn new() -> Self {
        Self {
            store: MemoryStore::new(),
            id: id_of(TERRY),
        }
    }

    /// A rehearsal after steps 1 to `through`, and what each step's check gave.
    pub(crate) fn through(through: u8) -> (Self, Vec<Checked>) {
        let mut rehearsal = Self::new();
        let steps = (1..=through).map(|step| rehearsal.step(step)).collect();
        (rehearsal, steps)
    }

    /// Step `number` (1 to 4): one check of Terry's search on the UTC day `number`, which MUST make
    /// exactly one request.
    pub(crate) fn step(&mut self, number: u8) -> Checked {
        let file = STEP_FILES[usize::from(number) - 1];
        let fetch = FakeFetch::serving_fixture(file);
        let checked = check_ok(&mut self.store, TERRY, &fetch, number);
        assert_eq!(fetch.calls(), 1, "Step {number} makes exactly one request");
        checked
    }

    /// What the store holds about the search and every sailing of the rehearsal.
    pub(crate) fn digest(&self) -> Digest {
        digest(&self.store, &self.id, &rehearsal_keys())
    }

    /// The search's stored checks, oldest day first.
    pub(crate) fn checks(&self) -> Vec<CheckRecord> {
        self.store.checks(&self.id).expect("The checks read")
    }

    /// The search's stored changes, by day and then by sailing.
    pub(crate) fn changes(&self) -> Vec<Change> {
        self.store.changes(&self.id).expect("The changes read")
    }

    /// The search's state: its last successful check and its listings.
    pub(crate) fn state(&self) -> SearchState {
        self.store.search_state(&self.id).expect("The state reads")
    }

    /// Every stored version of the sailing, oldest first.
    pub(crate) fn versions(&self, key: &SailingKey) -> Vec<Version> {
        self.store.versions(key).expect("The versions read")
    }
}

/// A change, as a check on `of_month` reports it.
pub(crate) fn change(
    of_month: u8,
    key: &SailingKey,
    kind: history::ChangeKind,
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

/// Changes in the order of their sailings' keys, which is the order the store gives within a day.
pub(crate) fn by_sailing(mut changes: Vec<Change>) -> Vec<Change> {
    changes.sort_by(|left, right| left.key.cmp(&right.key));
    changes
}

/// Everything a store holds about one search and some sailings, for comparing a store before and
/// after a check.
#[derive(Debug, PartialEq)]
pub(crate) struct Digest {
    /// How many writes the store has applied.
    pub(crate) writes: usize,
    /// The search's checks.
    pub(crate) checks: Vec<CheckRecord>,
    /// The search's changes.
    pub(crate) changes: Vec<Change>,
    /// The search's state.
    pub(crate) state: SearchState,
    /// The versions of each sailing asked for.
    pub(crate) versions: BTreeMap<SailingKey, Vec<Version>>,
}

/// What the store holds about the search and the sailings `keys`.
pub(crate) fn digest(store: &MemoryStore, id: &SearchId, keys: &[SailingKey]) -> Digest {
    Digest {
        writes: store.writes(),
        checks: store.checks(id).expect("The checks read"),
        changes: store.changes(id).expect("The changes read"),
        state: store.search_state(id).expect("The state reads"),
        versions: keys
            .iter()
            .map(|key| (key.clone(), store.versions(key).expect("The versions read")))
            .collect(),
    }
}

/// A copy of the recorded response with each sailing's days.
fn recorded_days() -> Value {
    serde_json::from_slice(&fixture("recorded-graph-days-response.json"))
        .expect("The recorded response is JSON")
}

/// The `index`th cruise of a made-up run: a copy of one of the recorded cruises, in turn, with its
/// own ids, ship name and start date, so that no two of them are the same sailing. The run's ship
/// changes every 31 cruises, and its start dates run from the 1st to the 31st of January 2028.
fn cruise_n(index: usize) -> Value {
    let mut recorded = recorded_days();
    let mut cruise = recorded["data"]["cruiseSearch"]["results"]["cruises"][index % 6].take();
    let start = format!("2028-01-{:02}", 1 + index % 31);
    cruise["id"] = json!(format!("TEST-{index}"));
    cruise["masterSailing"]["itinerary"]["ship"]["name"] =
        json!(format!("Celebrity Test {}", index / 31));
    cruise["sailings"][0]["id"] = json!(format!("TEST-{index}_{start}"));
    cruise["sailings"][0]["startDate"] = json!(start);
    cruise
}

/// The bodies of the pages of a made-up run of `total` cruises, 24 to a page, the last holding
/// what is left.
pub(crate) fn pages_of(total: usize) -> Vec<Vec<u8>> {
    (0..total)
        .step_by(24)
        .map(|first| {
            let mut value = recorded_days();
            value["data"]["cruiseSearch"]["results"]["cruises"] =
                (first..(first + 24).min(total)).map(cruise_n).collect();
            value["data"]["cruiseSearch"]["results"]["total"] = json!(total);
            serde_json::to_vec(&value).expect("The value serialises")
        })
        .collect()
}
