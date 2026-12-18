//! The admin routes (E0.9-T02-S01, E0.12-T02-S05; D57, D89, D108, D112, D113, D117, D147, D150,
//! D152, D252): `GET /admin/searches`, every search the watches hold with its standing; `GET
//! /admin/lines`, each cruise line's use today; `GET` and `PATCH /admin/settings`, the instance's
//! settings; and `GET /admin/users`, the users who are not admins.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every admin route MUST pass `Api::admin` before it reads anything** (D147, 1), which
//!   `crate::api` calls before it calls any function here: a caller who is not an admin, signed in
//!   or not, gets the one 404 (D113), and **an admin path answers a method it does not serve with
//!   the same 404**, with no 405 and no `Allow` (D152), so that no one else can tell it exists.
//! - **No route here MAY read a cruise line, queue anything, or write anything but
//!   `PATCH /admin/settings`'s one `put_settings`.** The searches come from the watches
//!   ([`days_searches`], one paged `Query` of `WATCHES`), each search's checks from the history
//!   through [`history::Store`] (`Query`s only, which the API's role holds), and the settings
//!   from [`SettingsStore`] (one `Query`).
//! - **No answer MAY hold a watch's title, owner, user id or id, or an address**, and nothing here
//!   is logged: a search belongs to no user (D147, 2). **The one exception is `GET /admin/users`**
//!   (E0.12-T02-S05, D212, D252), [`users`], which answers the users who are not admins, each by
//!   id and address, for an admin to choose whom to act as.
//! - **While an admin acts as another user, every route here is the one 404** (D252):
//!   `crate::api` answers it before any function here is called.
//! - A search is named by its id, line and the least of the watches' URLs for it in byte order
//!   (D108).
//! - **Unreadable settings are a 500 on every route here**, as any store error is, since a
//!   search's `paused` and a line's cannot be told without them.
//! - **Each call stays within D117's 20 seconds** (`crate::REQUEST_DEADLINE`, which the binary
//!   gives every store), and makes, in order:
//!   - `GET /admin/searches`: the settings (1 `Query`), the watches (1 `Query`, paged), and for
//!     each search its checks (`Store::checks`, 1 `Query`, paged; a check item is well under 4 KB,
//!     so one page of 1 MB holds over 250 days of checks at the worst and about a year and more
//!     in practice). So 2 + the searches' count calls, one after another.
//!   - `GET /admin/lines`: the settings, the watches, and for each search its latest check
//!     (`Store::latest_check`, 1 `Query`, newest first, limit 1). So 2 + the searches' count.
//!   - `GET /admin/settings`: the settings alone, 1 `Query`.
//!   - `PATCH /admin/settings`: one `PutItem`, after the body is checked, and no read.
//!
//!   **At the instance's scale, a family's handful of searches**, each call is a few tens of
//!   milliseconds; a store call cut off by the deadline is a 500, as any store error.
//! - **`GET /admin/searches` decides failing from the checks, not the alert state** (D152): a
//!   search is failing when its latest check failed; it has failed since the first failed check
//!   after its last read one, or since its first check if it was never read; a search with no
//!   check is listed, not failing, with no latest check. **Failing searches come first, then each
//!   group by search id** (D112). **A search whose line is paused MUST be shown paused, not
//!   failing** (D147, 5, and the epic's "decided as paused, not failing"): `paused` true,
//!   `failing` false and `failingSince` null whatever its checks, sorted with the searches that
//!   are not failing, and still with its `latestCheck` and `lastReadDay`, so that the web app can
//!   show what its last check was.
//! - **`GET /admin/lines` counts today as the function's current UTC day** (D101, D152): per line,
//!   in the `sailing` crate's order, every supported line even with no check, the searches whose
//!   latest check is today's, the sum of their `requests`, and the sum of their `elapsedMs` when
//!   every one carries it, else `null` (a check before v0.9 has none), `0` with no check. **Its
//!   caps are the adapters' own constants** (D57, D89), never copies of them.
//! - **`PATCH /admin/settings` replaces the settings whole** (`Settings::from_json`, then
//!   `put_settings`), and answers what it stored as `GET` answers it. **Each of
//!   [`SettingsError`]'s cases is its own 400 code with the API's own words** (D150), never the
//!   store's text and no part of the body.

use std::cmp::Reverse;

use account::AccountStore;
use checker::days_searches;
use history::{CheckRecord, CheckResult, SailingIds};
use sailing::{CruiseLine, Date};
use serde_json::{Value, json};
use store::{Settings, SettingsError, SettingsStore};
use watch::WatchStore;

use crate::api::{Answer, Failure};
use crate::checks::day_of;
use crate::parallel::concurrently;
use crate::sailings::check_json;

/// Every supported cruise line, in the `sailing` crate's order of lines, which `GET /admin/lines`
/// answers each of. [`line_index`]'s exhaustive match makes a new line a compile error until it is
/// added here.
const LINES: [CruiseLine; 2] = [CruiseLine::Celebrity, CruiseLine::Norwegian];

/// Where `line` is in [`LINES`].
const fn line_index(line: CruiseLine) -> usize {
    match line {
        CruiseLine::Celebrity => 0,
        CruiseLine::Norwegian => 1,
    }
}

/// A line's name as the API writes it, in the `sailing` crate's JSON.
const fn line_json_name(line: CruiseLine) -> &'static str {
    match line {
        CruiseLine::Celebrity => "celebrity",
        CruiseLine::Norwegian => "norwegian",
    }
}

/// A line's fixed caps on one read (D57, D89), from its adapter's constants.
fn caps(line: CruiseLine) -> Value {
    match line {
        CruiseLine::Celebrity => json!({
            "maxPages": celebrity::MAX_PAGES,
            "pageSize": celebrity::PAGE_SIZE,
        }),
        CruiseLine::Norwegian => json!({
            "maxRequests": norwegian::MAX_REQUESTS,
            "deadlineSeconds": norwegian::DEADLINE.as_secs(),
        }),
    }
}

/// The settings, or the 500 every store error is.
fn read_settings<S: SettingsStore>(settings: &S) -> Result<Settings, Failure> {
    settings.settings().map_err(|_| Failure::Store)
}

/// `GET /admin/settings`: the stored settings, or the defaults when no item is stored.
pub(crate) fn settings<S: SettingsStore>(settings: &S) -> Result<Answer, Failure> {
    Ok(Answer::Admin(read_settings(settings)?.to_json()))
}

/// `PATCH /admin/settings`: the body checked whole, then put whole; the settings it stored.
pub(crate) fn change_settings<S: SettingsStore>(
    settings: &mut S,
    body: Option<&[u8]>,
) -> Result<Answer, Failure> {
    let value: Value = body
        .and_then(|bytes| serde_json::from_slice(bytes).ok())
        .ok_or_else(|| refused(SettingsError::NotAnObject))?;
    let new = Settings::from_json(&value).map_err(refused)?;
    settings.put_settings(&new).map_err(|_| Failure::Store)?;
    Ok(Answer::Admin(new.to_json()))
}

/// The 400 for a refused settings body: its own code and the API's own words for each case, never
/// the store's text and no part of the body.
fn refused(error: SettingsError) -> Failure {
    let (code, message) = match error {
        SettingsError::NotAnObject => (
            "invalid_body",
            "The body MUST be a JSON object: {\"reminderDays\": <1 to 30, or null>, \
             \"pausedLines\": [<line>, ...]}."
                .to_owned(),
        ),
        SettingsError::Missing(field) => {
            ("missing_field", format!("The body MUST hold `{field}`."))
        }
        SettingsError::UnknownField => (
            "unknown_field",
            "The body MUST hold only `reminderDays` and `pausedLines`.".to_owned(),
        ),
        SettingsError::WrongType(field) => (
            "wrong_type",
            match field {
                "reminderDays" => "`reminderDays` MUST be a whole number or null.".to_owned(),
                "pausedLines" => "`pausedLines` MUST be a list of cruise lines' names.".to_owned(),
                _ => format!("`{field}` is not of the type it MUST be."),
            },
        ),
        SettingsError::ReminderDaysOutOfRange => (
            "reminder_days_out_of_range",
            format!(
                "`reminderDays` MUST be from {} to {}, or null for never.",
                store::MIN_REMINDER_DAYS,
                store::MAX_REMINDER_DAYS
            ),
        ),
        SettingsError::UnsupportedLine => (
            "unsupported_line",
            format!(
                "Each entry of `pausedLines` MUST be a supported cruise line: {}.",
                LINES.map(line_json_name).join(", ")
            ),
        ),
        SettingsError::DuplicateLine(line) => (
            "duplicate_line",
            format!(
                "`pausedLines` MUST NOT list `{}` twice.",
                line_json_name(line)
            ),
        ),
        _ => ("invalid_settings", "The settings were refused.".to_owned()),
    };
    Failure::InvalidSettings { code, message }
}

/// A search's standing, from its checks and whether its line is paused: whether it is failing,
/// since when, and its last read day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Standing {
    /// Its latest check failed, and its line is not paused.
    failing: bool,
    /// While failing, the day of the first failed check after its last read one, or of its first
    /// check if it was never read.
    failing_since: Option<Date>,
    /// The day of its latest read check.
    last_read_day: Option<Date>,
}

/// Where the latest read check is in `checks`, oldest day first: the one place a search's last
/// read check is decided, for `GET /admin/searches` and `GET /sailings?watch=` alike (D247).
fn last_read_at(checks: &[CheckRecord]) -> Option<usize> {
    checks
        .iter()
        .rposition(|check| matches!(check.result, CheckResult::Read { .. }))
}

/// The day of the latest read check of `checks`, oldest day first, or none: a search's
/// `lastReadDay` as `GET /admin/searches` decides it.
pub(crate) fn last_read_day(checks: &[CheckRecord]) -> Option<Date> {
    last_read_at(checks).map(|at| checks[at].day)
}

/// The standing of a search whose checks are `checks`, oldest day first, as
/// [`history::Store::checks`] gives them (D152). **A search whose line is `paused` is never
/// failing** (D147, 5): it has no `failing_since`, and keeps its last read day.
fn standing(checks: &[CheckRecord], paused: bool) -> Standing {
    let last_read = last_read_at(checks);
    let failing = !paused
        && checks
            .last()
            .is_some_and(|check| matches!(check.result, CheckResult::Failed(_)));
    // Every check after the last read one failed, so the first of them is when it started.
    let failing_since = failing
        .then(|| checks.get(last_read.map_or(0, |at| at + 1)))
        .flatten()
        .map(|check| check.day);
    Standing {
        failing,
        failing_since,
        last_read_day: last_read.map(|at| checks[at].day),
    }
}

/// `GET /admin/searches`: every search the watches hold, failing first, then by search id, each
/// with its line, its least URL, whether its line is paused, its standing and its latest check.
pub(crate) fn searches<W, H, S>(watches: &W, history: &H, settings: &S) -> Result<Answer, Failure>
where
    W: WatchStore,
    H: SailingIds,
    S: SettingsStore,
{
    let settings = read_settings(settings)?;
    // An unreadable watch item, or a URL its adapter refuses, names no search: it is left out, as
    // the dispatcher leaves it out of the day's checks.
    let held = days_searches(watches).map_err(|_| Failure::Store)?;
    let mut listed = Vec::with_capacity(held.searches.len());
    for search in held.searches {
        let checks = history.checks(&search.id).map_err(|_| Failure::Store)?;
        let standing = standing(&checks, settings.is_paused(search.cruise_line));
        listed.push((search, standing, checks.last().map(check_json)));
    }
    // `days_searches` gives them by id; a stable sort keeps that order within each group. A paused
    // search is never failing, so it sorts with those that are not.
    listed.sort_by_key(|(_, standing, _)| Reverse(standing.failing));
    let searches: Vec<Value> = listed
        .into_iter()
        .map(|(search, standing, latest)| {
            json!({
                "id": search.id.as_str(),
                "cruiseLine": search.cruise_line,
                "url": search.url,
                "paused": settings.is_paused(search.cruise_line),
                "failing": standing.failing,
                "failingSince": standing.failing_since,
                "lastReadDay": standing.last_read_day,
                "latestCheck": latest,
            })
        })
        .collect();
    Ok(Answer::Admin(json!({ "searches": searches })))
}

/// One line's use on one day: its checks, their requests, and their time while every one of them
/// says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineUse {
    /// How many of the line's searches were checked that day.
    checks: u32,
    /// The sum of their requests.
    requests: u64,
    /// The sum of their `elapsedMs`, or `None` once one of them has none.
    elapsed_ms: Option<u64>,
}

impl Default for LineUse {
    /// No check: no request, and no time.
    fn default() -> Self {
        Self {
            checks: 0,
            requests: 0,
            elapsed_ms: Some(0),
        }
    }
}

impl LineUse {
    /// Counts one check, which made `requests` requests and took `elapsed_ms`, if it says.
    fn add(&mut self, requests: u32, elapsed_ms: Option<u64>) {
        self.checks = self.checks.saturating_add(1);
        self.requests = self.requests.saturating_add(u64::from(requests));
        self.elapsed_ms = self
            .elapsed_ms
            .zip(elapsed_ms)
            .map(|(sum, more)| sum.saturating_add(more));
    }
}

/// `GET /admin/lines`: for the UTC day of `now`, every supported line's checks, requests and time,
/// whether it is paused, and its caps.
pub(crate) fn lines<W, H, S>(
    watches: &W,
    history: &H,
    settings: &S,
    now: u64,
) -> Result<Answer, Failure>
where
    W: WatchStore,
    H: SailingIds,
    S: SettingsStore,
{
    let today = day_of(now)?;
    let settings = read_settings(settings)?;
    let held = days_searches(watches).map_err(|_| Failure::Store)?;
    let mut used = [LineUse::default(); LINES.len()];
    for search in held.searches {
        let latest = history
            .latest_check(&search.id)
            .map_err(|_| Failure::Store)?;
        if let Some(check) = latest.filter(|check| check.day == today) {
            used[line_index(search.cruise_line)].add(check.requests, check.elapsed_ms);
        }
    }
    let lines: Vec<Value> = LINES
        .iter()
        .zip(used)
        .map(|(&line, used)| {
            json!({
                "cruiseLine": line,
                "paused": settings.is_paused(line),
                "checks": used.checks,
                "requests": used.requests,
                "elapsedMs": used.elapsed_ms,
                "caps": caps(line),
            })
        })
        .collect();
    Ok(Answer::Admin(json!({ "day": today, "lines": lines })))
}

/// `GET /admin/users` (E0.12-T02-S05, D212, D252): **the users who are not admins**, each by its
/// `id` and its `email`, `{"users": [{"id", "email"}]}`, **sorted by address**, in the byte order
/// of the address as stored (in lower case since D200), then by id. The ids come from the users'
/// items (`AccountStore::users`, one `Query`), and **each address from the user's own item**
/// (`AccountStore::user`, one `GetItem` each), read [`concurrently`], at most 8 at once (D247). A
/// listed user whose item is missing is left out, as is one whose item's `admin` flag is true; an
/// item that cannot be read is a 500, as any store error.
pub(crate) fn users<A: AccountStore + Sync>(accounts: &A) -> Result<Answer, Failure> {
    let ids = accounts.users().map_err(|_| Failure::Store)?;
    // The store's error stays here: only whether the read worked crosses the threads.
    let read = concurrently(&ids, |id| accounts.user(id).map_err(|_| ()));
    let mut users = Vec::new();
    for user in read {
        match user {
            Err(()) => return Err(Failure::Store),
            Ok(Some(user)) if !user.is_admin() => users.push(user),
            Ok(_) => {}
        }
    }
    users.sort_by(|one, other| {
        one.email()
            .expose()
            .cmp(other.email().expose())
            .then_with(|| one.id().cmp(other.id()))
    });
    let users: Vec<Value> = users
        .iter()
        .map(|user| {
            json!({
                "id": user.id().to_string(),
                "email": user.email().expose(),
            })
        })
        .collect();
    Ok(Answer::Admin(json!({ "users": users })))
}

#[cfg(test)]
mod tests {
    use history::UtcSeconds;
    use sailing::{Failure as ReadFailure, FailureReason};
    use store::MemorySettingsStore;

    use super::*;

    fn day(text: &str) -> Date {
        text.parse().expect("A day")
    }

    fn read(on: &str) -> CheckRecord {
        CheckRecord {
            day: day(on),
            read_at: UtcSeconds(1_796_000_000),
            requests: 3,
            elapsed_ms: Some(1_200),
            result: CheckResult::Read { sailings: 4 },
        }
    }

    fn failed(on: &str) -> CheckRecord {
        CheckRecord {
            day: day(on),
            read_at: UtcSeconds(1_796_000_000),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Failed(ReadFailure {
                reason: FailureReason::Refused,
                detail: "A detail the admin routes never show.".to_owned(),
            }),
        }
    }

    #[test]
    fn a_search_with_no_check_is_not_failing_and_was_never_read() {
        assert_eq!(
            standing(&[], false),
            Standing {
                failing: false,
                failing_since: None,
                last_read_day: None,
            }
        );
    }

    #[test]
    fn a_search_whose_latest_check_was_read_is_not_failing() {
        let checks = [
            failed("2026-12-01"),
            read("2026-12-02"),
            failed("2026-12-03"),
            read("2026-12-04"),
        ];
        assert_eq!(
            standing(&checks, false),
            Standing {
                failing: false,
                failing_since: None,
                last_read_day: Some(day("2026-12-04")),
            }
        );
    }

    #[test]
    fn a_failing_search_has_failed_since_the_first_failure_after_its_last_read() {
        let checks = [
            failed("2026-12-01"),
            read("2026-12-02"),
            failed("2026-12-03"),
            read("2026-12-04"),
            failed("2026-12-05"),
            failed("2026-12-06"),
            failed("2026-12-07"),
        ];
        assert_eq!(
            standing(&checks, false),
            Standing {
                failing: true,
                failing_since: Some(day("2026-12-05")),
                last_read_day: Some(day("2026-12-04")),
            }
        );
        // A day with no check between failures changes nothing: the first failure counts.
        let gappy = [
            read("2026-12-01"),
            failed("2026-12-04"),
            failed("2026-12-07"),
        ];
        assert_eq!(
            standing(&gappy, false).failing_since,
            Some(day("2026-12-04"))
        );
    }

    #[test]
    fn a_search_never_read_has_failed_since_its_first_check() {
        let checks = [failed("2026-12-03"), failed("2026-12-05")];
        assert_eq!(
            standing(&checks, false),
            Standing {
                failing: true,
                failing_since: Some(day("2026-12-03")),
                last_read_day: None,
            }
        );
        assert_eq!(
            standing(&[failed("2026-12-07")], false).failing_since,
            Some(day("2026-12-07"))
        );
    }

    #[test]
    fn a_paused_lines_search_is_never_failing_and_keeps_its_last_read_day() {
        let failing = [
            read("2026-12-02"),
            failed("2026-12-05"),
            failed("2026-12-06"),
        ];
        // Proves the same checks are failing when the line is not paused.
        assert!(standing(&failing, false).failing);
        assert_eq!(
            standing(&failing, true),
            Standing {
                failing: false,
                failing_since: None,
                last_read_day: Some(day("2026-12-02")),
            }
        );
        // Never read, and with no check at all.
        assert_eq!(
            standing(&[failed("2026-12-07")], true),
            Standing {
                failing: false,
                failing_since: None,
                last_read_day: None,
            }
        );
        assert_eq!(standing(&[], true), standing(&[], false));
        // A read one is the same paused or not.
        let read_last = [failed("2026-12-05"), read("2026-12-06")];
        assert_eq!(standing(&read_last, true), standing(&read_last, false));
    }

    #[test]
    fn a_latest_check_is_the_sailings_routes_shape_with_no_detail() {
        assert_eq!(
            check_json(&failed("2026-12-07")),
            json!({
                "day": "2026-12-07",
                "readAt": "2026-11-30T00:53:20Z",
                "outcome": "failed",
                "reason": "refused",
            })
        );
        assert_eq!(
            check_json(&read("2026-12-07")),
            json!({
                "day": "2026-12-07",
                "readAt": "2026-11-30T00:53:20Z",
                "outcome": "read",
                "sailings": 4,
            })
        );
    }

    #[test]
    fn a_lines_use_sums_its_checks_and_their_time_only_while_every_one_says_it() {
        let none = LineUse::default();
        assert_eq!(
            none,
            LineUse {
                checks: 0,
                requests: 0,
                elapsed_ms: Some(0),
            }
        );
        let mut timed = none;
        timed.add(3, Some(1_200));
        timed.add(49, Some(0));
        timed.add(2, Some(3_920));
        assert_eq!(
            timed,
            LineUse {
                checks: 3,
                requests: 54,
                elapsed_ms: Some(5_120),
            }
        );
        // One check before v0.9 has no time, so the sum is none, whichever comes first.
        let mut early = none;
        early.add(3, None);
        early.add(2, Some(3_920));
        assert_eq!(early.elapsed_ms, None);
        assert_eq!(early.requests, 5);
        let mut late = none;
        late.add(2, Some(3_920));
        late.add(3, None);
        assert_eq!(late.elapsed_ms, None);
        assert_eq!(late.checks, 2);
        // Zero is a time, not its absence.
        let mut zero = none;
        zero.add(0, Some(0));
        assert_eq!(
            zero,
            LineUse {
                checks: 1,
                requests: 0,
                elapsed_ms: Some(0),
            }
        );
    }

    #[test]
    fn every_line_is_listed_once_in_the_sailing_crates_order() {
        let mut sorted = LINES;
        sorted.sort();
        assert_eq!(sorted, LINES);
        for (at, line) in LINES.into_iter().enumerate() {
            assert_eq!(line_index(line), at);
            assert_eq!(
                serde_json::to_value(line).expect("A line"),
                json!(line_json_name(line))
            );
        }
    }

    #[test]
    fn each_lines_caps_are_its_adapters_constants() {
        assert_eq!(
            caps(CruiseLine::Celebrity),
            json!({"maxPages": celebrity::MAX_PAGES, "pageSize": celebrity::PAGE_SIZE})
        );
        assert_eq!(
            caps(CruiseLine::Norwegian),
            json!({
                "maxRequests": norwegian::MAX_REQUESTS,
                "deadlineSeconds": norwegian::DEADLINE.as_secs(),
            })
        );
        // D57's and D89's values, so that a change to a constant is seen here too.
        assert_eq!(
            caps(CruiseLine::Celebrity),
            json!({"maxPages": 5, "pageSize": 24})
        );
        assert_eq!(
            caps(CruiseLine::Norwegian),
            json!({"maxRequests": 49, "deadlineSeconds": 780})
        );
    }

    /// The code and words of the 400 `body` is refused with.
    fn refusal(body: Option<&str>) -> (&'static str, String) {
        let mut store = MemorySettingsStore::new();
        match change_settings(&mut store, body.map(str::as_bytes)) {
            Err(Failure::InvalidSettings { code, message }) => {
                assert!(store.item().is_none(), "Nothing is written: {body:?}");
                (code, message)
            }
            _ => panic!("Refused: {body:?}"),
        }
    }

    #[test]
    fn each_refused_settings_body_has_its_own_code() {
        for (body, code) in [
            (None, "invalid_body"),
            (Some(""), "invalid_body"),
            (Some("{"), "invalid_body"),
            (Some("null"), "invalid_body"),
            (Some("[]"), "invalid_body"),
            (Some("7"), "invalid_body"),
            (Some(r#"{"pausedLines": []}"#), "missing_field"),
            (Some(r#"{"reminderDays": 7}"#), "missing_field"),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": [], "x": 1}"#),
                "unknown_field",
            ),
            (
                Some(r#"{"reminderDays": "7", "pausedLines": []}"#),
                "wrong_type",
            ),
            (
                Some(r#"{"reminderDays": 7.5, "pausedLines": []}"#),
                "wrong_type",
            ),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": "celebrity"}"#),
                "wrong_type",
            ),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": [1]}"#),
                "wrong_type",
            ),
            (
                Some(r#"{"reminderDays": 0, "pausedLines": []}"#),
                "reminder_days_out_of_range",
            ),
            (
                Some(r#"{"reminderDays": 31, "pausedLines": []}"#),
                "reminder_days_out_of_range",
            ),
            (
                Some(r#"{"reminderDays": -1, "pausedLines": []}"#),
                "reminder_days_out_of_range",
            ),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": ["carnival"]}"#),
                "unsupported_line",
            ),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": ["Celebrity"]}"#),
                "unsupported_line",
            ),
            (
                Some(r#"{"reminderDays": 7, "pausedLines": ["norwegian", "norwegian"]}"#),
                "duplicate_line",
            ),
        ] {
            assert_eq!(refusal(body).0, code, "{body:?}");
        }
    }

    #[test]
    fn a_refusals_words_name_the_field_or_line_and_hold_nothing_of_the_body() {
        let (_, missing) = refusal(Some(r#"{"pausedLines": []}"#));
        assert!(missing.contains("`reminderDays`"), "{missing}");
        let (_, missing) = refusal(Some(r#"{"reminderDays": 7}"#));
        assert!(missing.contains("`pausedLines`"), "{missing}");
        let (_, wrong) = refusal(Some(
            r#"{"reminderDays": "secret-value", "pausedLines": []}"#,
        ));
        assert!(
            wrong.contains("`reminderDays`") && wrong.contains("whole number"),
            "{wrong}"
        );
        assert!(!wrong.contains("secret-value"), "{wrong}");
        let (_, wrong) = refusal(Some(r#"{"reminderDays": 7, "pausedLines": {}}"#));
        assert!(wrong.contains("`pausedLines`"), "{wrong}");
        let (_, range) = refusal(Some(r#"{"reminderDays": 99, "pausedLines": []}"#));
        assert!(
            range.contains("1 to 30") && range.contains("null"),
            "{range}"
        );
        assert!(!range.contains("99"), "{range}");
        let (_, unknown) = refusal(Some(
            r#"{"reminderDays": 7, "pausedLines": [], "secretField": 1}"#,
        ));
        assert!(!unknown.contains("secretField"), "{unknown}");
        let (_, line) = refusal(Some(
            r#"{"reminderDays": 7, "pausedLines": ["secret-line"]}"#,
        ));
        assert!(!line.contains("secret-line"), "{line}");
        assert!(line.contains("celebrity, norwegian"), "{line}");
        let (_, twice) = refusal(Some(
            r#"{"reminderDays": 7, "pausedLines": ["celebrity", "celebrity"]}"#,
        ));
        assert!(twice.contains("`celebrity`"), "{twice}");
        let (_, body) = refusal(Some("{\"secret-text"));
        assert!(!body.contains("secret-text"), "{body}");
    }

    #[test]
    fn a_settings_body_is_stored_whole_and_answered_as_get_answers_it() {
        let mut store = MemorySettingsStore::new();
        let Ok(Answer::Admin(answer)) = change_settings(
            &mut store,
            Some(br#"{"reminderDays": null, "pausedLines": ["norwegian", "celebrity"]}"#),
        ) else {
            panic!("Stored");
        };
        // The lines in the `sailing` crate's order, as they are stored.
        let stored = json!({"reminderDays": null, "pausedLines": ["celebrity", "norwegian"]});
        assert_eq!(answer, stored);
        let Ok(Answer::Admin(read)) = settings(&store) else {
            panic!("Read");
        };
        assert_eq!(read, stored);
    }

    #[test]
    fn no_item_reads_as_the_defaults() {
        let Ok(Answer::Admin(read)) = settings(&MemorySettingsStore::new()) else {
            panic!("Read");
        };
        assert_eq!(read, json!({"reminderDays": 7, "pausedLines": []}));
    }
}
