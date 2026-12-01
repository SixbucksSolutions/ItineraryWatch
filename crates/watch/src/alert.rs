//! A search's alert state, as `docs/history-table.md`'s "A search's alert state" gives it (D96):
//! the `alert` crate decides it and this crate stores it.

use report::FailureReason;
use sailing::Date;
use serde::de::IntoDeserializer;
use serde::{Deserialize, Serialize};

use crate::RecordError;

/// One search's alert state: whether its last decided day was failing, and the facts the owner's
/// alert rule needs the next day. One is stored for each checked search.
///
/// **A search with no stored state is a healthy one**: it has never been decided, and its first
/// failing day alerts. **Not failing is exactly `failing: false` with `reason`, `since` and
/// `lastTold` all `null`**; failing is `failing: true` with all three set. Any other combination
/// is refused, on read too, and so is a failing state whose reason is not a D9 reason's snake-case
/// name or `no_check`, or whose days run backwards: `since` MUST be no later than `lastTold`,
/// which MUST be no later than `lastDay`. Every field is written, `null` included; on read
/// `reason`, `since` and `lastTold` MAY be absent, meaning `null`.
///
/// ```json
/// {"failing":true,"reason":"other_market","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-03"}
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "AlertStateWire", rename_all = "camelCase")]
pub struct AlertState {
    failing: bool,
    reason: Option<String>,
    since: Option<Date>,
    last_told: Option<Date>,
    last_day: Date,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AlertStateWire {
    failing: bool,
    reason: Option<String>,
    since: Option<Date>,
    last_told: Option<Date>,
    last_day: Date,
}

impl AlertState {
    /// A healthy state, decided for `last_day`.
    #[must_use]
    pub const fn healthy(last_day: Date) -> Self {
        Self {
            failing: false,
            reason: None,
            since: None,
            last_told: None,
            last_day,
        }
    }

    /// A failing state: the D9 reason in snake case (or `no_check`), the first failing day of this
    /// run of failures, the last day the owner was emailed about it, and the last day decided.
    ///
    /// # Errors
    ///
    /// [`RecordError::FailingStateIncomplete`] when `reason` is empty,
    /// [`RecordError::UnknownAlertReason`] when it is neither a [`FailureReason`]'s snake-case name
    /// nor `no_check`, as the `alert` crate refuses it, and
    /// [`RecordError::FailingStateDaysBackwards`] unless `since` is no later than `last_told`,
    /// which is no later than `last_day`.
    pub fn failing(
        reason: impl Into<String>,
        since: Date,
        last_told: Date,
        last_day: Date,
    ) -> Result<Self, RecordError> {
        let reason = reason.into();
        if reason.is_empty() {
            return Err(RecordError::FailingStateIncomplete);
        }
        if !is_known_reason(&reason) {
            return Err(RecordError::UnknownAlertReason);
        }
        if since > last_told || last_told > last_day {
            return Err(RecordError::FailingStateDaysBackwards);
        }
        Ok(Self {
            failing: true,
            reason: Some(reason),
            since: Some(since),
            last_told: Some(last_told),
            last_day,
        })
    }

    /// Whether the search's last decided day was failing.
    #[must_use]
    pub const fn is_failing(&self) -> bool {
        self.failing
    }

    /// While failing, the reason.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// While failing, the first failing day of this run of failures.
    #[must_use]
    pub const fn since(&self) -> Option<Date> {
        self.since
    }

    /// While failing, the last day the owner was emailed about it.
    #[must_use]
    pub const fn last_told(&self) -> Option<Date> {
        self.last_told
    }

    /// The last UTC day this state was decided for.
    #[must_use]
    pub const fn last_day(&self) -> Date {
        self.last_day
    }
}

/// The name of the reason that no check ran for the day (D96), beside D9's.
const NO_CHECK: &str = "no_check";

/// Whether `name` is `no_check` or a [`FailureReason`]'s snake-case name, the reasons the
/// `alert` crate decides.
fn is_known_reason(name: &str) -> bool {
    let deserializer: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        name.into_deserializer();
    name == NO_CHECK || FailureReason::deserialize(deserializer).is_ok()
}

impl TryFrom<AlertStateWire> for AlertState {
    type Error = RecordError;

    fn try_from(wire: AlertStateWire) -> Result<Self, Self::Error> {
        if wire.failing {
            match (wire.reason, wire.since, wire.last_told) {
                (Some(reason), Some(since), Some(last_told)) => {
                    Self::failing(reason, since, last_told, wire.last_day)
                }
                _ => Err(RecordError::FailingStateIncomplete),
            }
        } else if wire.reason.is_some() || wire.since.is_some() || wire.last_told.is_some() {
            Err(RecordError::HealthyStateHoldsFailure)
        } else {
            Ok(Self::healthy(wire.last_day))
        }
    }
}
