//! A search's alert state, as `docs/history-table.md`'s "A search's alert state" gives it: this
//! crate decides it and the `watch` crate stores it.

use std::fmt;

use sailing::{Date, FailureReason};
use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};

/// Why a search is failing: a D9 [`FailureReason`], or that no check ran for the day (D96).
///
/// It is written and read as its snake-case name, such as `refused` or `no_check`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum AlertReason {
    /// A check ran and failed, for this D9 reason.
    Failure(FailureReason),
    /// No check ran for the day, which counts as failing (D9, D96).
    NoCheck,
}

impl AlertReason {
    /// The name of [`AlertReason::NoCheck`] on the wire.
    const NO_CHECK: &'static str = "no_check";

    /// The reason's snake-case name: `FailureReason::as_str`, or `no_check`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Failure(reason) => reason.as_str(),
            Self::NoCheck => Self::NO_CHECK,
        }
    }

    /// The reason a snake-case name stands for, or `None` for a name that is none of them.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        if name == Self::NO_CHECK {
            return Some(Self::NoCheck);
        }
        let deserializer: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
            name.into_deserializer();
        FailureReason::deserialize(deserializer)
            .ok()
            .map(Self::Failure)
    }

    /// The reason in a few lowercase words, for a person.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Failure(FailureReason::Unreachable) => "the site could not be reached",
            Self::Failure(FailureReason::Refused) => "the site refused the request",
            Self::Failure(FailureReason::Challenge) => "the site asked for a bot challenge",
            Self::Failure(FailureReason::MaintenancePage) => "the site showed a maintenance page",
            Self::Failure(FailureReason::HttpStatus) => {
                "the site answered with an unexpected status"
            }
            Self::Failure(FailureReason::NotJson) => "the answer was not JSON",
            Self::Failure(FailureReason::UnexpectedShape) => {
                "the answer was not in the expected shape"
            }
            Self::Failure(FailureReason::FiltersNotEchoed) => {
                "the answer did not repeat the search's filters"
            }
            Self::Failure(FailureReason::Incomplete) => "the answer held only part of the results",
            Self::Failure(FailureReason::OtherMarket) => {
                "the site answered for another market, or did not say which"
            }
            Self::Failure(FailureReason::EmptyUnconfirmed) => {
                "the results were empty and the site did not say so"
            }
            Self::Failure(FailureReason::NotImplemented) => "the line's reader is not written yet",
            Self::Failure(FailureReason::BrowserError) => "the browser failed",
            Self::NoCheck => "no check ran that day",
        }
    }
}

impl fmt::Display for AlertReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for AlertReason {
    type Error = StateError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::from_name(&name).ok_or(StateError::UnknownReason(name))
    }
}

impl From<AlertReason> for String {
    fn from(reason: AlertReason) -> Self {
        reason.as_str().to_owned()
    }
}

/// What a state says about its search: healthy, or failing with the details of the failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertStatus {
    /// The search's last decided day was not failing.
    Healthy,
    /// The search's last decided day was failing.
    Failing {
        /// Why it failed on its last decided day.
        reason: AlertReason,
        /// The first failing day of this run of failures.
        since: Date,
        /// The last day the admins were emailed about this failure.
        last_told: Date,
    },
}

/// One search's alert state: the last UTC day it was decided for, and whether it was failing.
///
/// **It is the state `docs/history-table.md`'s "A search's alert state" gives**, shared with the
/// `watch` crate: its JSON is
/// `{"failing":true,"reason":"other_market","since":"2026-12-03","lastTold":"2026-12-03",
/// "lastDay":"2026-12-03"}` while failing, and `{"failing":false,"reason":null,"since":null,
/// "lastTold":null,"lastDay":"2026-12-04"}` while healthy, every field always written. On read,
/// `reason`, `since` and `lastTold` MAY be absent, meaning `null`.
///
/// **Not failing is exactly `failing: false` with `reason`, `since` and `lastTold` all `null`;
/// failing is `failing: true` with all three set.** Any other combination is refused on read, as is
/// a failing state whose days are out of order: `since` MUST NOT be after `lastTold`, nor
/// `lastTold` after `lastDay`. A search with no stored state is a healthy one never decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Wire", into = "Wire")]
pub struct AlertState {
    last_day: Date,
    status: AlertStatus,
}

impl AlertState {
    /// A healthy state, decided for `last_day`.
    #[must_use]
    pub const fn healthy(last_day: Date) -> Self {
        Self {
            last_day,
            status: AlertStatus::Healthy,
        }
    }

    /// A failing state, decided for `last_day`.
    ///
    /// # Errors
    ///
    /// [`StateError::DaysOutOfOrder`] when `since` is after `last_told`, or `last_told` after
    /// `last_day`.
    pub fn failing(
        reason: AlertReason,
        since: Date,
        last_told: Date,
        last_day: Date,
    ) -> Result<Self, StateError> {
        if since > last_told || last_told > last_day {
            return Err(StateError::DaysOutOfOrder);
        }
        Ok(Self {
            last_day,
            status: AlertStatus::Failing {
                reason,
                since,
                last_told,
            },
        })
    }

    /// A failing state whose days the caller has already put in order.
    pub(crate) const fn failing_in_order(
        reason: AlertReason,
        since: Date,
        last_told: Date,
        last_day: Date,
    ) -> Self {
        Self {
            last_day,
            status: AlertStatus::Failing {
                reason,
                since,
                last_told,
            },
        }
    }

    /// The last UTC day this state was decided for, failing or not.
    #[must_use]
    pub const fn last_day(&self) -> Date {
        self.last_day
    }

    /// Whether the search is healthy, or failing and how.
    #[must_use]
    pub const fn status(&self) -> AlertStatus {
        self.status
    }

    /// Whether the search's last decided day was failing.
    #[must_use]
    pub const fn is_failing(&self) -> bool {
        matches!(self.status, AlertStatus::Failing { .. })
    }
}

/// The state's JSON: every field written, `reason`, `since` and `lastTold` possibly `null`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Wire {
    failing: bool,
    #[serde(default)]
    reason: Option<AlertReason>,
    #[serde(default)]
    since: Option<Date>,
    #[serde(default)]
    last_told: Option<Date>,
    last_day: Date,
}

impl TryFrom<Wire> for AlertState {
    type Error = StateError;

    fn try_from(wire: Wire) -> Result<Self, Self::Error> {
        match (wire.failing, wire.reason, wire.since, wire.last_told) {
            (false, None, None, None) => Ok(Self::healthy(wire.last_day)),
            (false, ..) => Err(StateError::HealthyWithFailureFields),
            (true, Some(reason), Some(since), Some(last_told)) => {
                Self::failing(reason, since, last_told, wire.last_day)
            }
            (true, ..) => Err(StateError::FailingWithoutFailureFields),
        }
    }
}

impl From<AlertState> for Wire {
    fn from(state: AlertState) -> Self {
        match state.status {
            AlertStatus::Healthy => Self {
                failing: false,
                reason: None,
                since: None,
                last_told: None,
                last_day: state.last_day,
            },
            AlertStatus::Failing {
                reason,
                since,
                last_told,
            } => Self {
                failing: true,
                reason: Some(reason),
                since: Some(since),
                last_told: Some(last_told),
                last_day: state.last_day,
            },
        }
    }
}

/// Why a state, or a reason, cannot be read. Its text is for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateError {
    /// A reason's name is none of D9's, nor `no_check`.
    UnknownReason(String),
    /// `failing` is false, and `reason`, `since` or `lastTold` is set.
    HealthyWithFailureFields,
    /// `failing` is true, and `reason`, `since` or `lastTold` is missing.
    FailingWithoutFailureFields,
    /// A failing state's `since` is after its `lastTold`, or its `lastTold` after its `lastDay`.
    DaysOutOfOrder,
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownReason(name) => write!(f, "The alert reason {name:?} is not known"),
            Self::HealthyWithFailureFields => f.write_str(
                "An alert state that is not failing MUST have no reason, since or lastTold",
            ),
            Self::FailingWithoutFailureFields => f.write_str(
                "An alert state that is failing MUST have a reason, a since and a lastTold",
            ),
            Self::DaysOutOfOrder => f.write_str(
                "A failing alert state's days MUST run since, lastTold, lastDay, never backwards",
            ),
        }
    }
}

impl std::error::Error for StateError {}

#[cfg(test)]
mod tests {
    use report::FailureReason;
    use sailing::Date;

    use super::{AlertReason, AlertState, AlertStatus, StateError};

    const FAILING: &str = r#"{"failing":true,"reason":"other_market","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#;
    const HEALTHY: &str =
        r#"{"failing":false,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-04"}"#;

    const EVERY_FAILURE: [FailureReason; 13] = [
        FailureReason::Unreachable,
        FailureReason::Refused,
        FailureReason::Challenge,
        FailureReason::MaintenancePage,
        FailureReason::HttpStatus,
        FailureReason::NotJson,
        FailureReason::UnexpectedShape,
        FailureReason::FiltersNotEchoed,
        FailureReason::Incomplete,
        FailureReason::OtherMarket,
        FailureReason::EmptyUnconfirmed,
        FailureReason::NotImplemented,
        FailureReason::BrowserError,
    ];

    fn date(text: &str) -> Date {
        text.parse().expect("A test date")
    }

    #[test]
    fn writes_and_reads_the_contract_example_of_a_failing_search_byte_for_byte() {
        let state = AlertState::failing(
            AlertReason::Failure(FailureReason::OtherMarket),
            date("2026-12-03"),
            date("2026-12-03"),
            date("2026-12-03"),
        )
        .expect("A failing state");
        assert_eq!(serde_json::to_string(&state).expect("Written"), FAILING);
        assert_eq!(
            serde_json::from_str::<AlertState>(FAILING).expect("Read"),
            state
        );
    }

    #[test]
    fn writes_and_reads_the_contract_example_of_a_healthy_search_byte_for_byte() {
        let state = AlertState::healthy(date("2026-12-04"));
        assert_eq!(serde_json::to_string(&state).expect("Written"), HEALTHY);
        assert_eq!(
            serde_json::from_str::<AlertState>(HEALTHY).expect("Read"),
            state
        );
    }

    #[test]
    fn reads_absent_optional_fields_as_null() {
        let state: AlertState =
            serde_json::from_str(r#"{"failing":false,"lastDay":"2026-12-04"}"#).expect("Read");
        assert_eq!(state, AlertState::healthy(date("2026-12-04")));
        assert_eq!(state.status(), AlertStatus::Healthy);
        assert!(!state.is_failing());
    }

    #[test]
    fn refuses_every_invalid_combination_on_read() {
        let refused = [
            // Healthy with a field set.
            r#"{"failing":false,"reason":"refused","since":null,"lastTold":null,"lastDay":"2026-12-04"}"#,
            r#"{"failing":false,"reason":null,"since":"2026-12-03","lastTold":null,"lastDay":"2026-12-04"}"#,
            r#"{"failing":false,"reason":null,"since":null,"lastTold":"2026-12-03","lastDay":"2026-12-04"}"#,
            // Failing with a field missing, null or absent.
            r#"{"failing":true,"reason":null,"since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"refused","since":null,"lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"reason":"refused","since":"2026-12-03","lastTold":null,"lastDay":"2026-12-03"}"#,
            r#"{"failing":true,"lastDay":"2026-12-03"}"#,
            // The days out of order.
            r#"{"failing":true,"reason":"refused","since":"2026-12-04","lastTold":"2026-12-03","lastDay":"2026-12-05"}"#,
            r#"{"failing":true,"reason":"refused","since":"2026-12-03","lastTold":"2026-12-06","lastDay":"2026-12-05"}"#,
            // An unknown reason, a missing lastDay, a day that is not a date, and a non-boolean.
            r#"{"failing":true,"reason":"on_fire","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}"#,
            r#"{"failing":false}"#,
            r#"{"failing":false,"lastDay":"2026-02-30"}"#,
            r#"{"failing":"no","lastDay":"2026-12-04"}"#,
            // A field the contract does not name, and a field twice.
            r#"{"failing":false,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-04","last_day":"2026-12-04"}"#,
            r#"{"failing":false,"lastDay":"2026-12-04","lastDay":"2026-12-05"}"#,
        ];
        for json in refused {
            assert!(
                serde_json::from_str::<AlertState>(json).is_err(),
                "Read when it should be refused: {json}"
            );
        }
    }

    #[test]
    fn refuses_a_failing_state_with_its_days_out_of_order() {
        let (a, b) = (date("2026-12-03"), date("2026-12-04"));
        let reason = AlertReason::NoCheck;
        assert_eq!(
            AlertState::failing(reason, b, a, b),
            Err(StateError::DaysOutOfOrder)
        );
        assert_eq!(
            AlertState::failing(reason, a, b, a),
            Err(StateError::DaysOutOfOrder)
        );
        assert!(AlertState::failing(reason, a, a, a).is_ok());
    }

    #[test]
    fn names_every_reason_and_reads_its_name_back() {
        for failure in EVERY_FAILURE {
            let reason = AlertReason::Failure(failure);
            assert_eq!(reason.as_str(), failure.as_str());
            assert_eq!(AlertReason::from_name(reason.as_str()), Some(reason));
            assert_eq!(
                serde_json::to_string(&reason).expect("Written"),
                format!("\"{failure}\"")
            );
            let words = reason.words();
            assert!(
                words.starts_with(|c: char| c.is_ascii_lowercase()),
                "{words}"
            );
            assert!(!words.ends_with('.'), "{words}");
        }
        assert_eq!(
            AlertReason::from_name("no_check"),
            Some(AlertReason::NoCheck)
        );
        assert_eq!(AlertReason::NoCheck.as_str(), "no_check");
        assert_eq!(AlertReason::NoCheck.to_string(), "no_check");
        assert_eq!(AlertReason::from_name("No_Check"), None);
        assert_eq!(AlertReason::from_name(""), None);
        assert_eq!(AlertReason::from_name("on_fire"), None);
    }
}
