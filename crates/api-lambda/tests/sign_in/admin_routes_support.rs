//! What the admin routes' tests share (E0.9-T02-S01; D113, D147, D150, D152): the admin and the
//! non-admin callers, the checks the history is seeded with, the watches the searches are made
//! through, and the stores that count every call made to them.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! **The fixed `NOW` is 2027-01-15 08:00:00 UTC**, so "today" is [`day_ago`]`(0)` and a check
//! "yesterday" is `day_ago(1)`. **A watch is made through `POST /watches`**, so that a search is
//! held as a real one is, and its search id is the adapter's (`checker::line_search_id`).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use account::{AccountStore, Identity, MadeUser, TimeZone, User, UserId};
use dispatcher_lambda::{Delivery, Message, Queue};
use history::{
    Change, Check, CheckRecord, MemoryStore, Outcome, SearchId, SearchState, UtcSeconds, Version,
    Write, record_check,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
};
use serde_json::{Value, json};
use store::{Settings, SettingsStore};
use uuid::Uuid;
use watch::{
    AlertState, Claim, DayResult, EmailAddress, OwnedWatch, OwnedWatchStore, OwnerClaim,
    ResultWrite, UnreadableWatch, Watch, WatchId, WatchStore, WatchWrite,
};

use crate::common::{Harness, Reply, Token, at, other_key};

/// Seconds from the Unix epoch to the start of 2027-01-15 UTC, the day of `NOW`.
pub(crate) const TODAY_START: i64 = 1_799_971_200;

/// A text no answer may echo: an input of a bad `PATCH` carries it.
pub(crate) const MARK: &str = "zz-marker";

/// The day `days` before the function's current UTC day, which is 2027-01-15.
pub(crate) fn day_ago(days: u8) -> Date {
    Date::new(2027, 1, 15 - days).expect("A real date")
}

/// The instant `seconds` into the day `days` before today.
pub(crate) fn read_at(days: u8, seconds: i64) -> UtcSeconds {
    UtcSeconds(TODAY_START - 86_400 * i64::from(days) + seconds)
}

/// The RFC 3339 UTC text, with `Z`, of [`read_at`]`(days, seconds)`: how `GET /sailings?watch=`
/// writes `readAt`.
pub(crate) fn stamp(days: u8, seconds: i64) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        day_ago(days),
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// An admin: Alice's good token whose `admin` claim is the JSON value `true`.
pub(crate) fn admin() -> Token {
    Token::alice().with("admin", json!(true))
}

/// Callers that are not an admin, by what they are, as the `Authorization` header they send: no
/// header, an empty one, garbage, a token signed by a key the API does not trust (which claims to
/// be an admin), an admin's token that has expired, and a signed-in user whose `admin` claim is
/// missing, `null`, `false`, the text `"true"` or the number 1.
pub(crate) fn non_admins() -> Vec<(&'static str, Option<String>)> {
    vec![
        ("no Authorization", None),
        ("an empty Authorization", Some(String::new())),
        ("garbage", Some("Bearer garbage".to_owned())),
        (
            "a token of another key",
            Some(admin().signed_by(other_key()).bearer()),
        ),
        (
            "an expired admin's token",
            Some(admin().with("exp", json!(at(-600))).bearer()),
        ),
        ("a user with no claim", Some(Token::alice().bearer())),
        (
            "a user whose claim is null",
            Some(Token::alice().with("admin", json!(null)).bearer()),
        ),
        (
            "a user whose claim is false",
            Some(Token::alice().with("admin", json!(false)).bearer()),
        ),
        (
            "a user whose claim is the text true",
            Some(Token::alice().with("admin", json!("true")).bearer()),
        ),
        (
            "a user whose claim is the number 1",
            Some(Token::alice().with("admin", json!(1)).bearer()),
        ),
    ]
}

impl Harness {
    /// `method` and `path` with `authorization` as the whole header (or none) and `body`, as
    /// every answer is checked.
    pub(crate) fn call_as(
        &mut self,
        method: &str,
        path: &str,
        authorization: Option<&str>,
        body: Option<&str>,
    ) -> Reply {
        let mut request = crate::common::request(method, path, None, body);
        request.authorization = authorization.map(str::to_owned);
        self.send(&request)
    }

    /// `GET path` as an admin.
    pub(crate) fn admin_get(&mut self, path: &str) -> Reply {
        self.get(path, Some(&admin()))
    }

    /// `PATCH /admin/settings` as an admin, with `body`.
    pub(crate) fn admin_patch(&mut self, body: &str) -> Reply {
        self.call("PATCH", "/admin/settings", Some(&admin()), Some(body))
    }

    /// Puts `settings` in the harness's settings store, as an earlier `PATCH` would have.
    pub(crate) fn set_settings(&mut self, reminder_days: Option<u8>, paused: &[CruiseLine]) {
        let settings =
            Settings::new(reminder_days, paused.iter().copied()).expect("The settings are valid");
        self.settings
            .put_settings(&settings)
            .expect("The memory store takes it");
    }
}

/// A sailing of `line`, number `number`, which differs from every other number's.
pub(crate) fn sailing(line: CruiseLine, number: u8) -> Sailing {
    let departure = Date::new(2028, 1, 1 + number).expect("A real date");
    Sailing {
        cruise_line: line,
        ship: format!("Ship {number}"),
        departure,
        itinerary: Itinerary {
            code: format!("CODE{number}"),
            title: "12 Night Test Voyage".to_owned(),
        },
        days: vec![Day::port(
            departure,
            Port {
                name: "Nassau".to_owned(),
                arrival: None,
                departure: None,
            },
        )],
    }
}

/// What a check carries besides its day: its requests and, from v0.9 on, how long it took.
#[derive(Clone, Copy)]
pub(crate) struct Cost {
    pub(crate) requests: u32,
    pub(crate) elapsed_ms: Option<u64>,
}

/// A check's cost of `requests` requests and `elapsed_ms` milliseconds.
pub(crate) const fn cost(requests: u32, elapsed_ms: u64) -> Cost {
    Cost {
        requests,
        elapsed_ms: Some(elapsed_ms),
    }
}

/// A check's cost from before v0.9, which has no `elapsedMs`.
pub(crate) const fn old_cost(requests: u32) -> Cost {
    Cost {
        requests,
        elapsed_ms: None,
    }
}

/// Records the check of `search` for the day `days` before today, read at `seconds` into it.
pub(crate) fn record(
    history: &mut MemoryStore,
    search: &SearchId,
    days: u8,
    seconds: i64,
    cost: Cost,
    outcome: Outcome,
) {
    let check = Check {
        day: day_ago(days),
        read_at: read_at(days, seconds),
        requests: cost.requests,
        elapsed_ms: cost.elapsed_ms,
        outcome,
    };
    record_check(history, search, &check).expect("The check is recorded");
}

/// Records a check of `search` that read `count` sailings of `line`, read at 06:05:07.
pub(crate) fn record_read(
    history: &mut MemoryStore,
    search: &SearchId,
    line: CruiseLine,
    days: u8,
    cost: Cost,
    count: u8,
) {
    let sailings = (1..=count).map(|number| sailing(line, number)).collect();
    record(
        history,
        search,
        days,
        6 * 3600 + 5 * 60 + 7,
        cost,
        Outcome::Read(sailings),
    );
}

/// Records a check of `search` that failed for `reason`, read at 07:15:30, whose detail is text
/// no answer may show.
pub(crate) fn record_failed(
    history: &mut MemoryStore,
    search: &SearchId,
    days: u8,
    cost: Cost,
    reason: FailureReason,
) {
    record(
        history,
        search,
        days,
        7 * 3600 + 15 * 60 + 30,
        cost,
        Outcome::Failed(Failure {
            reason,
            detail: "Detail-text-no-answer-may-show".to_owned(),
        }),
    );
}

/// A search's JSON, as a watch's body holds it.
pub(crate) fn search_json(line: &str, url: &str) -> Value {
    json!({"cruiseLine": line, "url": url})
}

/// Asserts that `body` holds none of `texts`.
pub(crate) fn assert_holds_none(body: &str, texts: &[String]) {
    for text in texts {
        assert!(!body.contains(text.as_str()), "The body holds {text}");
    }
}

/// A count of calls that threads MAY add to at once: the history is read from several threads
/// (E0.12-T02-S03), so a `Cell` will not do.
#[derive(Debug, Default)]
pub(crate) struct Calls(AtomicUsize);

impl Calls {
    /// The calls counted.
    pub(crate) fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    /// Counts one call.
    pub(crate) fn add_one(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// A store, a history and a queue that count every call made to them, and fail each one, so that
/// a test can prove a non-admin's request makes none.
#[derive(Debug, Default)]
pub(crate) struct Untouchable {
    pub(crate) calls: Calls,
}

impl Untouchable {
    /// Counts one call, and fails it.
    fn touched<T>(&self) -> Result<T, Touched> {
        self.calls.add_one();
        Err(Touched)
    }
}

/// The error every call to [`Untouchable`] gives.
#[derive(Debug)]
pub(crate) struct Touched;

impl std::fmt::Display for Touched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The store was touched")
    }
}

impl std::error::Error for Touched {}

impl AccountStore for Untouchable {
    type Error = Touched;

    fn user_for_identity(&self, _identity: &Identity) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn user(&self, _id: &UserId) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn make_user(
        &mut self,
        _identity: &Identity,
        _email: &EmailAddress,
    ) -> Result<MadeUser, Touched> {
        self.touched()
    }

    fn refresh_email(
        &mut self,
        _id: &UserId,
        _email: &EmailAddress,
    ) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn set_time_zone(
        &mut self,
        _id: &UserId,
        _time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn set_admin(&mut self, _id: &UserId, _admin: bool) -> Result<Option<User>, Touched> {
        self.touched()
    }

    fn admins(&self) -> Result<Vec<UserId>, Touched> {
        self.touched()
    }

    fn list_user(&mut self, _id: &UserId) -> Result<(), Touched> {
        self.touched()
    }

    fn users(&self) -> Result<Vec<UserId>, Touched> {
        self.touched()
    }
}

impl WatchStore for Untouchable {
    type Error = Touched;

    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, Touched> {
        self.touched()
    }

    fn claim_day(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<Claim, Touched> {
        self.touched()
    }

    fn record_result(
        &mut self,
        _watch: &WatchId,
        _day: Date,
        _result: &DayResult,
    ) -> Result<ResultWrite, Touched> {
        self.touched()
    }

    fn claim_owner_day(
        &mut self,
        _day: Date,
        _claimed_at: UtcSeconds,
    ) -> Result<OwnerClaim, Touched> {
        self.touched()
    }

    fn record_owner_result(
        &mut self,
        _day: Date,
        _result: &DayResult,
    ) -> Result<ResultWrite, Touched> {
        self.touched()
    }

    fn alert_state(&self, _search: &SearchId) -> Result<Option<AlertState>, Touched> {
        self.touched()
    }

    fn put_alert_state(&mut self, _search: &SearchId, _state: &AlertState) -> Result<(), Touched> {
        self.touched()
    }
}

impl OwnedWatchStore for Untouchable {
    fn owned_watch(&self, _owner: Uuid, _id: &WatchId) -> Result<Option<OwnedWatch>, Touched> {
        self.touched()
    }

    fn put_owned_watch(&mut self, _watch: &OwnedWatch) -> Result<WatchWrite, Touched> {
        self.touched()
    }

    fn replace_owned_watch(&mut self, _watch: &OwnedWatch) -> Result<WatchWrite, Touched> {
        self.touched()
    }

    fn delete_owned_watch(&mut self, _owner: Uuid, _id: &WatchId) -> Result<WatchWrite, Touched> {
        self.touched()
    }
}

impl history::Store for Untouchable {
    type Error = Touched;

    fn search_state(&self, _search: &SearchId) -> Result<SearchState, Touched> {
        self.touched()
    }

    fn listing(
        &self,
        _search: &SearchId,
        _key: &SailingKey,
    ) -> Result<Option<history::Listing>, Touched> {
        self.touched()
    }

    fn listings(
        &self,
        _search: &SearchId,
    ) -> Result<BTreeMap<SailingKey, history::Listing>, Touched> {
        self.touched()
    }

    fn latest_check(&self, _search: &SearchId) -> Result<Option<CheckRecord>, Touched> {
        self.touched()
    }

    fn latest_versions(
        &self,
        _keys: &[SailingKey],
    ) -> Result<BTreeMap<SailingKey, Version>, Touched> {
        self.touched()
    }

    fn version(&self, _key: &SailingKey, _number: u32) -> Result<Option<Version>, Touched> {
        self.touched()
    }

    fn check(&self, _search: &SearchId, _day: Date) -> Result<Option<CheckRecord>, Touched> {
        self.touched()
    }

    fn put(&mut self, _search: &SearchId, _write: &Write) -> Result<(), Touched> {
        self.touched()
    }

    fn put_check_if_absent(
        &mut self,
        _search: &SearchId,
        _check: &CheckRecord,
    ) -> Result<bool, Touched> {
        self.touched()
    }

    fn checks(&self, _search: &SearchId) -> Result<Vec<CheckRecord>, Touched> {
        self.touched()
    }

    fn changes(&self, _search: &SearchId) -> Result<Vec<Change>, Touched> {
        self.touched()
    }

    fn versions(&self, _key: &SailingKey) -> Result<Vec<Version>, Touched> {
        self.touched()
    }
}

impl history::SailingIds for Untouchable {
    fn sailing_id(&self, _key: &SailingKey) -> Result<Option<Uuid>, Touched> {
        self.touched()
    }

    fn sailing_lookup(&self, _id: Uuid) -> Result<Option<SailingKey>, Touched> {
        self.touched()
    }
}

impl Queue for Untouchable {
    fn send_batch(&mut self, _batch: &[Message]) -> Result<Vec<Delivery>, String> {
        self.calls.add_one();
        Err("touched".to_owned())
    }
}

impl SettingsStore for Untouchable {
    type Error = Touched;

    fn settings(&self) -> Result<Settings, Touched> {
        self.touched()
    }

    fn put_settings(&mut self, _settings: &Settings) -> Result<(), Touched> {
        self.touched()
    }
}
