//! The daily decision (D96 4): one search, one UTC day, its stored state and its check, to its new
//! state and whether the owner is alerted.

use std::fmt;

use history::{CheckRecord, CheckResult, UtcSeconds};
use sailing::{CruiseLine, Date};

use crate::days::{days_after, days_counted};
use crate::state::{AlertReason, AlertState, AlertStatus};

/// How many days after the owner was last told a search that keeps failing is told again.
const REMINDER_DAYS: u32 = 7;

/// What an alert says happened to a search, with what its email needs to say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    /// The search's first failing day after a healthy day, or with no state.
    StartedFailing {
        /// Why it failed.
        reason: AlertReason,
    },
    /// The search keeps failing, and its reason is not the one it had.
    ReasonChanged {
        /// The reason it had.
        from: AlertReason,
        /// The reason it has.
        to: AlertReason,
    },
    /// The search keeps failing for the same reason, and the owner was last told 7 or more days
    /// ago.
    Reminder {
        /// Why it fails.
        reason: AlertReason,
        /// The first failing day of this run of failures.
        since: Date,
        /// How many days it has failed, from `since` to the day, both counted.
        days: u32,
    },
    /// The search was failing, and was read.
    Recovered {
        /// The first failing day of the run of failures that ended.
        since: Date,
        /// How many days it failed, from `since` to the last day it was decided as failing, both
        /// counted.
        days: u32,
    },
}

/// One alert, for the owner's email: which search, what happened, and the check it rests on.
///
/// **`detail` is the failure's own sentence, and goes in the owner's email only. It MUST NOT reach
/// a log, a function's answer or a job summary (D92).** `Debug` leaves it out.
#[derive(Clone, PartialEq, Eq)]
pub struct Alert {
    /// The search's cruise line.
    pub line: CruiseLine,
    /// The search's URL, whole.
    pub url: String,
    /// What happened.
    pub kind: AlertKind,
    /// The failing check's detail, where the day's check failed; `None` when it was read, or no
    /// check ran.
    pub detail: Option<String>,
    /// When the day's check read the search; `None` when no check ran that day.
    pub checked_at: Option<UtcSeconds>,
}

impl fmt::Debug for Alert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Alert")
            .field("line", &self.line)
            .field("url", &self.url)
            .field("kind", &self.kind)
            .field("detail", &self.detail.as_ref().map(|_| "<left out>"))
            .field("checked_at", &self.checked_at)
            .finish()
    }
}

/// What deciding one search for one day gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The day was decided now.
    Decided {
        /// The search's new state, with `lastDay` the day.
        state: AlertState,
        /// The alert for the owner, if the rule gives one.
        alert: Option<Alert>,
    },
    /// The stored state's `lastDay` is the day or a later one, so the day is already decided (a
    /// second run of the notifier). Nothing is decided and no alert is given.
    AlreadyDecided {
        /// The stored state, unchanged.
        state: AlertState,
    },
}

/// Why a day cannot be decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecideError {
    /// The check is for another day than the one being decided.
    CheckForAnotherDay {
        /// The day being decided.
        day: Date,
        /// The day the check is for.
        check_day: Date,
    },
}

impl fmt::Display for DecideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CheckForAnotherDay { day, check_day } => write!(
                f,
                "The check is for {check_day}, not for {day}, the day being decided"
            ),
        }
    }
}

impl std::error::Error for DecideError {}

/// Decides one search for one UTC day, by D96's rule (the module's docs say it in full).
///
/// `state` is the search's stored state, `None` when it has none, which is a healthy search never
/// decided. `check` is the search's stored check for `day`, `None` when none ran that day, which
/// counts as failing, [`AlertReason::NoCheck`] (D9, D96).
///
/// A day equal to or before the stored state's `lastDay` is [`Decision::AlreadyDecided`], with the
/// stored state unchanged. Otherwise the new state has `lastDay` the day.
///
/// **The failure's `detail` goes into the alert for the owner's email only, and MUST NOT reach a
/// log or a function's answer (D92).**
///
/// # Errors
///
/// [`DecideError::CheckForAnotherDay`] when `check`'s day is not `day`, whatever `state` says.
pub fn decide(
    day: Date,
    line: CruiseLine,
    url: &str,
    state: Option<&AlertState>,
    check: Option<&CheckRecord>,
) -> Result<Decision, DecideError> {
    if let Some(check) = check
        && check.day != day
    {
        return Err(DecideError::CheckForAnotherDay {
            day,
            check_day: check.day,
        });
    }
    if let Some(state) = state
        && state.last_day() >= day
    {
        return Ok(Decision::AlreadyDecided { state: *state });
    }

    let today = match check.map(|check| &check.result) {
        None => Some(AlertReason::NoCheck),
        Some(CheckResult::Failed(failure)) => Some(AlertReason::Failure(failure.reason)),
        Some(CheckResult::Read { .. }) => None,
    };
    let status = state.map_or(AlertStatus::Healthy, AlertState::status);
    let (new_state, kind) = match (status, today) {
        (AlertStatus::Healthy, None) => (AlertState::healthy(day), None),
        (AlertStatus::Healthy, Some(reason)) => (
            failing(reason, day, day, day),
            Some(AlertKind::StartedFailing { reason }),
        ),
        (
            AlertStatus::Failing {
                reason: was,
                since,
                last_told: _,
            },
            Some(reason),
        ) if was != reason => (
            failing(reason, since, day, day),
            Some(AlertKind::ReasonChanged {
                from: was,
                to: reason,
            }),
        ),
        (
            AlertStatus::Failing {
                reason,
                since,
                last_told,
            },
            Some(_),
        ) => {
            if days_after(last_told, day) >= REMINDER_DAYS {
                (
                    failing(reason, since, day, day),
                    Some(AlertKind::Reminder {
                        reason,
                        since,
                        days: days_counted(since, day),
                    }),
                )
            } else {
                (failing(reason, since, last_told, day), None)
            }
        }
        (AlertStatus::Failing { since, .. }, None) => {
            let last_failing_day = state.map_or(day, AlertState::last_day);
            (
                AlertState::healthy(day),
                Some(AlertKind::Recovered {
                    since,
                    days: days_counted(since, last_failing_day),
                }),
            )
        }
    };

    let alert = kind.map(|kind| Alert {
        line,
        url: url.to_owned(),
        kind,
        detail: check.and_then(|check| match &check.result {
            CheckResult::Failed(failure) => Some(failure.detail.clone()),
            CheckResult::Read { .. } => None,
        }),
        checked_at: check.map(|check| check.read_at),
    });
    Ok(Decision::Decided {
        state: new_state,
        alert,
    })
}

/// A failing state whose days are in order by construction: `since` is not after `last_told`, which
/// is not after `day`, since a stored state's days are never after its `lastDay`, which is before
/// `day`. It cannot panic, and it is not checked again.
fn failing(reason: AlertReason, since: Date, last_told: Date, day: Date) -> AlertState {
    AlertState::failing_in_order(reason, since, last_told, day)
}

#[cfg(test)]
mod tests {
    use history::{CheckRecord, CheckResult, UtcSeconds};
    use sailing::{CruiseLine, Date, Failure, FailureReason};

    use super::{AlertKind, AlertState, DecideError, Decision, decide};
    use crate::state::AlertReason;

    const URL: &str = "https://www.example.com/cruises?search=1&sort=asc";

    fn date(text: &str) -> Date {
        text.parse().expect("A test date")
    }

    fn day(offset: u16) -> Date {
        date("2026-12-03").add_days(offset).expect("A test date")
    }

    fn reason(reason: FailureReason) -> AlertReason {
        AlertReason::Failure(reason)
    }

    fn read(on: Date) -> CheckRecord {
        CheckRecord {
            day: on,
            read_at: UtcSeconds(1_780_000_000),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Read { sailings: 3 },
        }
    }

    fn failed(on: Date, why: FailureReason) -> CheckRecord {
        CheckRecord {
            day: on,
            read_at: UtcSeconds(1_780_000_100),
            requests: 1,
            elapsed_ms: None,
            result: CheckResult::Failed(Failure {
                reason: why,
                detail: format!("The site said {why} today."),
            }),
        }
    }

    /// Decides `on` and returns the new state and the alert's kind, which MUST be a decision.
    fn step(
        state: Option<AlertState>,
        on: Date,
        check: Option<&CheckRecord>,
    ) -> (AlertState, Option<AlertKind>) {
        match decide(on, CruiseLine::Celebrity, URL, state.as_ref(), check).expect("Decided") {
            Decision::Decided { state, alert } => (state, alert.map(|alert| alert.kind)),
            Decision::AlreadyDecided { .. } => panic!("Already decided {on}"),
        }
    }

    /// Runs `days` from `first`, each failing with `why` or read, from `state`: the days that
    /// alerted, with what.
    fn run(
        mut state: Option<AlertState>,
        first: u16,
        days: u16,
        why: Option<FailureReason>,
    ) -> (Option<AlertState>, Vec<(u16, AlertKind)>) {
        let mut alerts = Vec::new();
        for offset in first..first + days {
            let on = day(offset);
            let check = why.map_or_else(|| read(on), |why| failed(on, why));
            let (next, kind) = step(state, on, Some(&check));
            alerts.extend(kind.map(|kind| (offset, kind)));
            state = Some(next);
        }
        (state, alerts)
    }

    #[test]
    fn a_first_failure_from_no_state_alerts_and_is_told_today() {
        let on = day(0);
        let check = failed(on, FailureReason::OtherMarket);
        let decision = decide(on, CruiseLine::Norwegian, URL, None, Some(&check)).expect("Decided");
        let Decision::Decided { state, alert } = decision else {
            panic!("Not decided")
        };
        assert_eq!(
            state,
            AlertState::failing(reason(FailureReason::OtherMarket), on, on, on).expect("State")
        );
        let alert = alert.expect("An alert");
        assert_eq!(alert.line, CruiseLine::Norwegian);
        assert_eq!(alert.url, URL);
        assert_eq!(
            alert.kind,
            AlertKind::StartedFailing {
                reason: reason(FailureReason::OtherMarket)
            }
        );
        assert_eq!(
            alert.detail.as_deref(),
            Some("The site said other_market today.")
        );
        assert_eq!(alert.checked_at, Some(UtcSeconds(1_780_000_100)));
    }

    #[test]
    fn a_first_failure_after_a_healthy_day_alerts() {
        let healthy = AlertState::healthy(day(0));
        let (state, kind) = step(
            Some(healthy),
            day(1),
            Some(&failed(day(1), FailureReason::Refused)),
        );
        assert_eq!(
            kind,
            Some(AlertKind::StartedFailing {
                reason: reason(FailureReason::Refused)
            })
        );
        assert_eq!(
            state,
            AlertState::failing(reason(FailureReason::Refused), day(1), day(1), day(1))
                .expect("State")
        );
    }

    #[test]
    fn a_healthy_search_read_alerts_nothing_with_or_without_state() {
        let (state, kind) = step(None, day(0), Some(&read(day(0))));
        assert_eq!((state, kind), (AlertState::healthy(day(0)), None));
        let (state, kind) = step(Some(state), day(1), Some(&read(day(1))));
        assert_eq!((state, kind), (AlertState::healthy(day(1)), None));
    }

    #[test]
    fn a_day_with_no_check_counts_as_failing_with_no_check() {
        let decision = decide(day(0), CruiseLine::Celebrity, URL, None, None).expect("Decided");
        let Decision::Decided { state, alert } = decision else {
            panic!("Not decided")
        };
        assert_eq!(
            state,
            AlertState::failing(AlertReason::NoCheck, day(0), day(0), day(0)).expect("State")
        );
        let alert = alert.expect("An alert");
        assert_eq!(
            alert.kind,
            AlertKind::StartedFailing {
                reason: AlertReason::NoCheck
            }
        );
        assert_eq!((alert.detail, alert.checked_at), (None, None));
        // The next day with no check is the same failure, and is not told again.
        let (state, kind) = step(Some(state), day(1), None);
        assert_eq!(kind, None);
        assert_eq!(
            state.status(),
            AlertState::failing(AlertReason::NoCheck, day(0), day(0), day(1))
                .expect("State")
                .status()
        );
    }

    #[test]
    fn a_failure_then_a_missing_check_changes_the_reason() {
        let (state, _) = run(None, 0, 1, Some(FailureReason::Refused));
        let (state, kind) = step(state, day(1), None);
        assert_eq!(
            kind,
            Some(AlertKind::ReasonChanged {
                from: reason(FailureReason::Refused),
                to: AlertReason::NoCheck
            })
        );
        assert_eq!(
            state,
            AlertState::failing(AlertReason::NoCheck, day(0), day(1), day(1)).expect("State")
        );
    }

    #[test]
    fn a_reminder_is_due_on_exactly_the_seventh_day_and_not_the_sixth() {
        // Failing since 2026-12-03, told that day.
        let (state, alerts) = run(None, 0, 7, Some(FailureReason::Refused));
        // Days 0 to 6: only the first alerted; on day 6, 6 days after the telling, nothing.
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(state.expect("State").last_day(), day(6));
        let (state, alerts) = run(None, 0, 8, Some(FailureReason::Refused));
        // Day 7, 2026-12-10, is the seventh day after 2026-12-03: 8 days failing, both counted.
        assert_eq!(
            alerts[1],
            (
                7,
                AlertKind::Reminder {
                    reason: reason(FailureReason::Refused),
                    since: date("2026-12-03"),
                    days: 8
                }
            )
        );
        assert_eq!(day(7), date("2026-12-10"));
        assert_eq!(
            state.expect("State"),
            AlertState::failing(reason(FailureReason::Refused), day(0), day(7), day(7))
                .expect("State")
        );
    }

    #[test]
    fn a_run_of_twenty_failing_days_alerts_on_the_first_and_every_seventh_after() {
        let (state, alerts) = run(None, 0, 20, Some(FailureReason::Challenge));
        let why = reason(FailureReason::Challenge);
        assert_eq!(
            alerts,
            vec![
                (0, AlertKind::StartedFailing { reason: why }),
                (
                    7,
                    AlertKind::Reminder {
                        reason: why,
                        since: day(0),
                        days: 8
                    }
                ),
                (
                    14,
                    AlertKind::Reminder {
                        reason: why,
                        since: day(0),
                        days: 15
                    }
                ),
            ]
        );
        assert_eq!(
            state.expect("State"),
            AlertState::failing(why, day(0), day(14), day(19)).expect("State")
        );
    }

    #[test]
    fn a_reminder_counts_across_a_month_and_a_year() {
        let since = date("2026-12-28");
        let mut state = Some(
            AlertState::failing(reason(FailureReason::NotJson), since, since, since)
                .expect("State"),
        );
        let mut told = Vec::new();
        for offset in 1..=7 {
            let on = since.add_days(offset).expect("A day");
            let (next, kind) = step(state, on, Some(&failed(on, FailureReason::NotJson)));
            told.extend(kind.map(|kind| (on, kind)));
            state = Some(next);
        }
        assert_eq!(
            told,
            vec![(
                date("2027-01-04"),
                AlertKind::Reminder {
                    reason: reason(FailureReason::NotJson),
                    since,
                    days: 8
                }
            )]
        );
    }

    #[test]
    fn a_changed_reason_alerts_keeps_since_and_restarts_the_reminder_count_from_that_day() {
        let (state, _) = run(None, 0, 2, Some(FailureReason::Refused));
        // Day 2: the reason changes.
        let (state, kind) = step(
            state,
            day(2),
            Some(&failed(day(2), FailureReason::OtherMarket)),
        );
        assert_eq!(
            kind,
            Some(AlertKind::ReasonChanged {
                from: reason(FailureReason::Refused),
                to: reason(FailureReason::OtherMarket)
            })
        );
        assert_eq!(
            state,
            AlertState::failing(reason(FailureReason::OtherMarket), day(0), day(2), day(2))
                .expect("State")
        );
        // Days 3 to 8 are within 7 days of day 2; day 9 is the 7th after it.
        let (state, alerts) = run(Some(state), 3, 7, Some(FailureReason::OtherMarket));
        assert_eq!(
            alerts,
            vec![(
                9,
                AlertKind::Reminder {
                    reason: reason(FailureReason::OtherMarket),
                    since: day(0),
                    days: 10
                }
            )]
        );
        assert_eq!(state.expect("State").last_day(), day(9));
    }

    #[test]
    fn a_reason_that_changes_back_alerts_again() {
        let (state, alerts) = run(None, 0, 1, Some(FailureReason::Refused));
        assert_eq!(alerts.len(), 1);
        let (state, alerts) = run(state, 1, 1, Some(FailureReason::Challenge));
        assert!(matches!(alerts[..], [(1, AlertKind::ReasonChanged { .. })]));
        let (_, alerts) = run(state, 2, 1, Some(FailureReason::Refused));
        assert_eq!(
            alerts,
            vec![(
                2,
                AlertKind::ReasonChanged {
                    from: reason(FailureReason::Challenge),
                    to: reason(FailureReason::Refused)
                }
            )]
        );
    }

    #[test]
    fn a_recovery_after_one_day_says_one_day() {
        let (state, _) = run(None, 0, 1, Some(FailureReason::Refused));
        let decision = decide(
            day(1),
            CruiseLine::Celebrity,
            URL,
            state.as_ref(),
            Some(&read(day(1))),
        )
        .expect("Decided");
        let Decision::Decided { state, alert } = decision else {
            panic!("Not decided")
        };
        assert_eq!(state, AlertState::healthy(day(1)));
        let alert = alert.expect("An alert");
        assert_eq!(
            alert.kind,
            AlertKind::Recovered {
                since: day(0),
                days: 1
            }
        );
        assert_eq!(alert.detail, None);
        assert_eq!(alert.checked_at, Some(UtcSeconds(1_780_000_000)));
    }

    #[test]
    fn a_recovery_after_twenty_days_counts_to_the_last_failing_day() {
        let (state, _) = run(None, 0, 20, Some(FailureReason::Refused));
        let (state, kind) = step(state, day(20), Some(&read(day(20))));
        assert_eq!(
            kind,
            Some(AlertKind::Recovered {
                since: day(0),
                days: 20
            })
        );
        assert_eq!(state, AlertState::healthy(day(20)));
    }

    #[test]
    fn a_recovery_after_a_gap_counts_to_the_last_day_decided_as_failing() {
        // Decided as failing on days 0 to 2, then not decided until day 6, when it is read.
        let (state, _) = run(None, 0, 3, Some(FailureReason::Refused));
        let (state, kind) = step(state, day(6), Some(&read(day(6))));
        assert_eq!(
            kind,
            Some(AlertKind::Recovered {
                since: day(0),
                days: 3
            })
        );
        assert_eq!(state, AlertState::healthy(day(6)));
    }

    #[test]
    fn a_failure_after_a_recovery_is_a_new_run() {
        let (state, _) = run(None, 0, 3, Some(FailureReason::Refused));
        let (state, _) = run(state, 3, 1, None);
        let (state, alerts) = run(state, 4, 1, Some(FailureReason::Refused));
        assert_eq!(
            alerts,
            vec![(
                4,
                AlertKind::StartedFailing {
                    reason: reason(FailureReason::Refused)
                }
            )]
        );
        assert_eq!(
            state.expect("State"),
            AlertState::failing(reason(FailureReason::Refused), day(4), day(4), day(4))
                .expect("State")
        );
    }

    #[test]
    fn a_failing_state_with_no_telling_due_keeps_everything_but_its_last_day() {
        let (state, _) = run(None, 0, 1, Some(FailureReason::Refused));
        let (state, kind) = step(state, day(3), Some(&failed(day(3), FailureReason::Refused)));
        assert_eq!(kind, None);
        assert_eq!(
            state,
            AlertState::failing(reason(FailureReason::Refused), day(0), day(0), day(3))
                .expect("State")
        );
    }

    #[test]
    fn a_day_equal_to_the_last_day_is_already_decided_with_the_state_unchanged() {
        let state = AlertState::failing(reason(FailureReason::Refused), day(0), day(0), day(3))
            .expect("State");
        // The same check again, a read in its place, and no check: none changes anything.
        for check in [
            Some(failed(day(3), FailureReason::Refused)),
            Some(failed(day(3), FailureReason::OtherMarket)),
            Some(read(day(3))),
            None,
        ] {
            assert_eq!(
                decide(
                    day(3),
                    CruiseLine::Celebrity,
                    URL,
                    Some(&state),
                    check.as_ref()
                ),
                Ok(Decision::AlreadyDecided { state })
            );
        }
        let healthy = AlertState::healthy(day(3));
        assert_eq!(
            decide(
                day(3),
                CruiseLine::Celebrity,
                URL,
                Some(&healthy),
                Some(&failed(day(3), FailureReason::Refused))
            ),
            Ok(Decision::AlreadyDecided { state: healthy })
        );
    }

    #[test]
    fn a_day_before_the_last_day_is_already_decided_with_the_state_unchanged() {
        let state = AlertState::failing(reason(FailureReason::Refused), day(0), day(0), day(3))
            .expect("State");
        for earlier in [day(2), day(0)] {
            assert_eq!(
                decide(
                    earlier,
                    CruiseLine::Celebrity,
                    URL,
                    Some(&state),
                    Some(&read(earlier))
                ),
                Ok(Decision::AlreadyDecided { state })
            );
        }
    }

    #[test]
    fn a_check_for_another_day_is_an_error_whatever_the_state_says() {
        let state = AlertState::healthy(day(3));
        for (on, check_day) in [
            (day(4), day(3)),
            (day(4), day(5)),
            (day(2), day(3)),
            (day(3), day(2)),
        ] {
            for stored in [None, Some(&state)] {
                assert_eq!(
                    decide(
                        on,
                        CruiseLine::Celebrity,
                        URL,
                        stored,
                        Some(&read(check_day))
                    ),
                    Err(DecideError::CheckForAnotherDay { day: on, check_day })
                );
            }
        }
        assert_eq!(
            DecideError::CheckForAnotherDay {
                day: day(4),
                check_day: day(3)
            }
            .to_string(),
            "The check is for 2026-12-06, not for 2026-12-07, the day being decided"
        );
    }

    #[test]
    fn debug_leaves_out_the_detail() {
        let check = failed(day(0), FailureReason::Refused);
        let Decision::Decided { alert, .. } =
            decide(day(0), CruiseLine::Celebrity, URL, None, Some(&check)).expect("Decided")
        else {
            panic!("Not decided")
        };
        let shown = format!("{:?}", alert.expect("An alert"));
        assert!(!shown.contains("The site said"), "{shown}");
        assert!(shown.contains("StartedFailing"), "{shown}");
    }
}
