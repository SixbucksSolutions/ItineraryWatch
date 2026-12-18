//! Whether the instance's daily checks have stopped (E0.12-T02-S03; D9, D147, D152, D247): the
//! two facts `GET /watches` and `GET /sailings?watch={id}` each answer, `lastCheckDay` and
//! `checksStopped`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The stored fact is the check item**, `SEARCH#<id>` and `CHECK#<day>`, which a day's check
//!   writes whether its read worked or failed (D9), so that a failing search never looks stopped.
//!   **An attempt is not counted.**
//! - **`lastCheckDay` is the newest check day over every distinct search the watches hold**
//!   (`checker::days_searches_of`, everyone's watches, as `GET /admin/lines` takes them), **leaving
//!   out each search whose line the settings pause**, so that a paused line never looks stopped.
//!   It is `null` when no such search has a check: a new instance, every line paused, or no
//!   watches.
//! - **`checksStopped` is true when `lastCheckDay` is before yesterday**, by the UTC day of the
//!   request ([`stopped`]): a run missed on the day before yesterday is said from 00:00 UTC. **No
//!   check at all is not stopped.** It is never true for one failing search, one paused line or one
//!   search that has no check yet.
//! - **It is read as `GET /admin/lines` reads**: the settings (one consistent `Query`), the watches
//!   (the one `Query` of `WATCHES`, which the route makes for its own sake and hands in), and, for
//!   each distinct unpaused search, its latest check (`Store::latest_check`, one `Query`, newest
//!   first, limit 1). **No scan, no write and no new item.** **Those latest-check reads MUST be
//!   made at once** ([`crate::parallel::concurrently`]), so that they end by the request's
//!   deadline together rather than one after another. **Unreadable settings, or a failed read, are
//!   a 500**, as on the admin routes.
//! - **The answer holds nothing of another user's watches but this date and this flag**: no title,
//!   search, URL or id. The searches of everyone's watches are read, and none of them is named.

use std::collections::BTreeMap;

use checker::{DaySearch, DaysSearches};
use history::{CheckRecord, SearchId, Store};
use sailing::Date;
use serde_json::{Map, Value};
use store::SettingsStore;

use crate::api::Failure;
use crate::parallel::concurrently;

/// The seconds in a UTC day, which counts no leap second.
const DAY_SECONDS: u64 = 86_400;

/// The two facts the routes answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChecksFacts {
    /// The newest check day of any unpaused search the watches hold, or none.
    pub(crate) last_check_day: Option<Date>,
    /// Whether the instance's daily checks have not run: [`stopped`].
    pub(crate) stopped: bool,
}

impl ChecksFacts {
    /// Puts `lastCheckDay` and `checksStopped` into the answer's top-level object.
    pub(crate) fn put_into(self, fields: &mut Map<String, Value>) {
        fields.insert(
            "lastCheckDay".to_owned(),
            self.last_check_day
                .map_or(Value::Null, |day| Value::String(day.to_string())),
        );
        fields.insert("checksStopped".to_owned(), Value::Bool(self.stopped));
    }
}

/// The facts, and the latest check of each unpaused search that was read to find them, which a
/// route that needs the same check MAY use in place of reading it again.
#[derive(Debug)]
pub(crate) struct InstanceChecks {
    /// The facts.
    pub(crate) facts: ChecksFacts,
    /// Each unpaused search's latest check, or `None` for one with no check.
    latest: BTreeMap<SearchId, Option<CheckRecord>>,
}

impl InstanceChecks {
    /// The latest check of `search`, `Some(None)` when it has none, if it was read here: a paused
    /// line's search was not.
    pub(crate) fn latest(&self, search: &SearchId) -> Option<&Option<CheckRecord>> {
        self.latest.get(search)
    }
}

/// The UTC day of `now`, in Unix seconds, through the one UTC formatter.
pub(crate) fn day_of(now: u64) -> Result<Date, Failure> {
    i64::try_from(now)
        .ok()
        .and_then(|seconds| checker_lambda::utc_day(history::UtcSeconds(seconds)))
        .ok_or(Failure::Store)
}

/// The UTC day `days` before the day of `now`.
pub(crate) fn days_before(now: u64, days: u64) -> Result<Date, Failure> {
    day_of(now.saturating_sub(days.saturating_mul(DAY_SECONDS)))
}

/// Whether the checks have stopped: the newest check day is before `yesterday`. No check is not
/// stopped.
pub(crate) fn stopped(last_check_day: Option<Date>, yesterday: Date) -> bool {
    last_check_day.is_some_and(|last| last < yesterday)
}

/// The instance's checks as of `now`: `held` is every search the watches hold, read by the caller
/// from the one `Query` of `WATCHES`.
///
/// # Errors
///
/// [`Failure::Store`] when the settings cannot be read, or a latest check cannot.
pub(crate) fn instance_checks<S, H>(
    settings: &S,
    history: &H,
    held: &DaysSearches,
    now: u64,
) -> Result<InstanceChecks, Failure>
where
    S: SettingsStore,
    H: Store + Sync,
{
    let yesterday = days_before(now, 1)?;
    let settings = settings.settings().map_err(|_| Failure::Store)?;
    let unpaused: Vec<&DaySearch> = held
        .searches
        .iter()
        .filter(|search| !settings.is_paused(search.cruise_line))
        .collect();
    let reads = concurrently(&unpaused, |search| {
        history.latest_check(&search.id).map_err(|_| Failure::Store)
    });
    let mut latest = BTreeMap::new();
    for (search, read) in unpaused.iter().zip(reads) {
        latest.insert(search.id.clone(), read?);
    }
    let last_check_day = latest.values().flatten().map(|check| check.day).max();
    Ok(InstanceChecks {
        facts: ChecksFacts {
            last_check_day,
            stopped: stopped(last_check_day, yesterday),
        },
        latest,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use history::{
        Change, CheckRecord, CheckResult, MemoryError, MemoryStore, SearchState, UtcSeconds,
        Version, Write,
    };
    use sailing::{CruiseLine, SailingKey};
    use store::{MemorySettingsStore, Settings};

    use super::*;

    /// 2027-01-15 08:00:00 UTC.
    const NOW: u64 = 1_800_000_000;

    fn day(text: &str) -> Date {
        text.parse().expect("A day")
    }

    #[test]
    fn a_missed_day_is_said_from_midnight_and_no_check_is_not_stopped() {
        let yesterday = day("2027-01-14");
        assert!(!stopped(None, yesterday));
        assert!(!stopped(Some(day("2027-01-15")), yesterday));
        assert!(!stopped(Some(day("2027-01-14")), yesterday));
        assert!(stopped(Some(day("2027-01-13")), yesterday));
        assert!(stopped(Some(day("2026-12-01")), yesterday));
        // A check dated after today, which no run makes, is not stopped either.
        assert!(!stopped(Some(day("2027-01-16")), yesterday));
    }

    #[test]
    fn the_days_are_those_of_utc_and_roll_over_at_midnight() {
        assert_eq!(day_of(NOW).expect("A day"), day("2027-01-15"));
        assert_eq!(days_before(NOW, 1).expect("A day"), day("2027-01-14"));
        assert_eq!(days_before(NOW, 6).expect("A day"), day("2027-01-09"));
        // 23:59:59 and 00:00:00 UTC, either side of a month's end.
        let midnight = 1_799_971_200 + 17 * DAY_SECONDS;
        assert_eq!(day_of(midnight - 1).expect("A day"), day("2027-01-31"));
        assert_eq!(day_of(midnight).expect("A day"), day("2027-02-01"));
        assert_eq!(days_before(midnight, 1).expect("A day"), day("2027-01-31"));
        assert_eq!(days_before(midnight, 6).expect("A day"), day("2027-01-26"));
    }

    fn check(on: &str) -> CheckRecord {
        CheckRecord {
            day: day(on),
            read_at: UtcSeconds(0),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 1 },
        }
    }

    /// A store that answers only the latest check, from a table, and counts how many of its
    /// calls run at once.
    struct Overlap {
        checks: BTreeMap<SearchId, CheckRecord>,
        running: AtomicUsize,
        most: AtomicUsize,
        calls: AtomicUsize,
    }

    impl Overlap {
        fn new(checks: &[(&SearchId, &str)]) -> Self {
            Self {
                checks: checks
                    .iter()
                    .map(|(search, on)| ((*search).clone(), check(on)))
                    .collect(),
                running: AtomicUsize::new(0),
                most: AtomicUsize::new(0),
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl Store for Overlap {
        type Error = MemoryError;

        fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, MemoryError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(40));
            self.running.fetch_sub(1, Ordering::SeqCst);
            Ok(self.checks.get(search).cloned())
        }

        fn search_state(&self, _: &SearchId) -> Result<SearchState, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn latest_versions(
            &self,
            _: &[SailingKey],
        ) -> Result<BTreeMap<SailingKey, Version>, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn version(&self, _: &SailingKey, _: u32) -> Result<Option<Version>, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn check(&self, _: &SearchId, _: Date) -> Result<Option<CheckRecord>, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn put(&mut self, _: &SearchId, _: &Write) -> Result<(), MemoryError> {
            unreachable!("Nothing is written")
        }

        fn put_check_if_absent(
            &mut self,
            _: &SearchId,
            _: &CheckRecord,
        ) -> Result<bool, MemoryError> {
            unreachable!("Nothing is written")
        }

        fn checks(&self, _: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn changes(&self, _: &SearchId) -> Result<Vec<Change>, MemoryError> {
            unreachable!("Only the latest check is read")
        }

        fn versions(&self, _: &SailingKey) -> Result<Vec<Version>, MemoryError> {
            unreachable!("Only the latest check is read")
        }
    }

    /// `count` searches, each its own, of `line`.
    fn searches(count: usize, line: CruiseLine) -> DaysSearches {
        DaysSearches {
            searches: (0..count)
                .map(|number| DaySearch {
                    id: SearchId::new(format!("{number:04}")).expect("An id"),
                    cruise_line: line,
                    url: format!("https://example.com/{number}"),
                })
                .collect(),
            ..DaysSearches::default()
        }
    }

    #[test]
    fn each_searchs_latest_check_is_read_at_once_not_one_after_another() {
        let held = searches(6, CruiseLine::Celebrity);
        let checks: Vec<(&SearchId, &str)> = held
            .searches
            .iter()
            .map(|search| (&search.id, "2027-01-14"))
            .collect();
        let history = Overlap::new(&checks);
        let started = std::time::Instant::now();
        let read = instance_checks(&MemorySettingsStore::new(), &history, &held, NOW)
            .expect("The checks are read");
        let took = started.elapsed();
        assert_eq!(history.calls.load(Ordering::SeqCst), 6, "One read a search");
        assert!(
            history.most.load(Ordering::SeqCst) > 1,
            "The reads ran one after another"
        );
        // Six reads of 40 milliseconds one after another take at least 240.
        assert!(took < Duration::from_millis(240), "The reads took {took:?}");
        assert_eq!(read.facts.last_check_day, Some(day("2027-01-14")));
        assert!(!read.facts.stopped);
    }

    #[test]
    fn the_newest_day_over_the_searches_decides_and_a_paused_line_is_left_out() {
        let mut held = searches(2, CruiseLine::Celebrity);
        held.searches.push(DaySearch {
            id: SearchId::new("0009").expect("An id"),
            cruise_line: CruiseLine::Norwegian,
            url: "https://example.com/n".to_owned(),
        });
        let [old, older, fresh] = [
            held.searches[0].id.clone(),
            held.searches[1].id.clone(),
            held.searches[2].id.clone(),
        ];
        // The two Celebrity searches are old, and the Norwegian one, paused, is today's.
        let history = Overlap::new(&[
            (&old, "2027-01-12"),
            (&older, "2027-01-11"),
            (&fresh, "2027-01-15"),
        ]);
        let mut settings = MemorySettingsStore::new();
        settings
            .put_settings(&Settings::new(Some(7), [CruiseLine::Norwegian]).expect("Settings"))
            .expect("Stored");
        let read = instance_checks(&settings, &history, &held, NOW).expect("Read");
        assert_eq!(read.facts.last_check_day, Some(day("2027-01-12")));
        assert!(read.facts.stopped);
        // The paused line's search is never read, and the unpaused ones' checks are kept.
        assert_eq!(history.calls.load(Ordering::SeqCst), 2);
        assert!(read.latest(&fresh).is_none());
        assert_eq!(
            read.latest(&old).and_then(Option::as_ref).map(|c| c.day),
            Some(day("2027-01-12"))
        );
    }

    #[test]
    fn no_check_at_all_is_not_stopped_with_no_day() {
        let history = MemoryStore::new();
        for held in [DaysSearches::default(), searches(3, CruiseLine::Celebrity)] {
            let read =
                instance_checks(&MemorySettingsStore::new(), &history, &held, NOW).expect("Read");
            assert_eq!(
                read.facts,
                ChecksFacts {
                    last_check_day: None,
                    stopped: false
                }
            );
        }
        // Every line paused: nothing is read, and nothing is stopped.
        let mut settings = MemorySettingsStore::new();
        settings
            .put_settings(
                &Settings::new(Some(7), [CruiseLine::Celebrity, CruiseLine::Norwegian])
                    .expect("Settings"),
            )
            .expect("Stored");
        let read = instance_checks(
            &settings,
            &history,
            &searches(3, CruiseLine::Celebrity),
            NOW,
        )
        .expect("Read");
        assert_eq!(read.facts.last_check_day, None);
        assert!(!read.facts.stopped);
    }

    #[test]
    fn a_search_that_has_no_check_is_kept_as_having_none() {
        let held = searches(2, CruiseLine::Celebrity);
        let history = Overlap::new(&[(&held.searches[0].id, "2027-01-14")]);
        let read =
            instance_checks(&MemorySettingsStore::new(), &history, &held, NOW).expect("Read");
        assert_eq!(read.latest(&held.searches[1].id), Some(&None));
    }

    #[test]
    fn the_facts_are_the_two_fields_and_a_null_for_no_day() {
        let mut fields = Map::new();
        ChecksFacts {
            last_check_day: Some(day("2027-01-14")),
            stopped: false,
        }
        .put_into(&mut fields);
        assert_eq!(
            Value::Object(fields),
            serde_json::json!({"lastCheckDay": "2027-01-14", "checksStopped": false})
        );
        let mut fields = Map::new();
        ChecksFacts {
            last_check_day: None,
            stopped: false,
        }
        .put_into(&mut fields);
        assert_eq!(
            Value::Object(fields),
            serde_json::json!({"lastCheckDay": null, "checksStopped": false})
        );
    }
}
