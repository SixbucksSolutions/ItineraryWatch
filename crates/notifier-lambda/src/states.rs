//! A search's alert state between the `alert` crate, which decides it, and the `watch` crate,
//! which stores it: one JSON (`docs/history-table.md`, "A search's alert state"), so each is
//! converted to the other through it.

/// The stored state as the `alert` crate's, through their one JSON.
///
/// # Errors
///
/// A sentence, were the two crates' JSON ever to differ; a test pins that they do not.
pub fn to_alert_state(state: &watch::AlertState) -> Result<alert::AlertState, String> {
    serde_json::to_value(state)
        .and_then(serde_json::from_value)
        .map_err(|error| format!("Its stored alert state is not the alert crate's: {error}"))
}

/// The decided state as the `watch` crate's, to store, through their one JSON.
///
/// # Errors
///
/// A sentence, were the two crates' JSON ever to differ; a test pins that they do not.
pub fn to_watch_state(state: &alert::AlertState) -> Result<watch::AlertState, String> {
    serde_json::to_value(state)
        .and_then(serde_json::from_value)
        .map_err(|error| format!("Its decided alert state is not the watch crate's: {error}"))
}

#[cfg(test)]
mod state_tests {
    use alert::AlertReason;
    use sailing::{Date, FailureReason};

    use super::{to_alert_state, to_watch_state};

    fn day(of_month: u8) -> Date {
        Date::new(2026, 12, of_month).expect("A real date")
    }

    #[test]
    fn each_crates_state_is_the_others_byte_for_byte_both_ways() {
        let pairs = [
            (
                watch::AlertState::healthy(day(4)),
                alert::AlertState::healthy(day(4)),
                r#"{"failing":false,"reason":null,"since":null,"lastTold":null,"lastDay":"2026-12-04"}"#,
            ),
            (
                watch::AlertState::failing("other_market", day(3), day(3), day(5))
                    .expect("A state"),
                alert::AlertState::failing(
                    AlertReason::Failure(FailureReason::OtherMarket),
                    day(3),
                    day(3),
                    day(5),
                )
                .expect("A state"),
                r#"{"failing":true,"reason":"other_market","since":"2026-12-03","lastTold":"2026-12-03","lastDay":"2026-12-05"}"#,
            ),
            (
                watch::AlertState::failing("no_check", day(1), day(2), day(2)).expect("A state"),
                alert::AlertState::failing(AlertReason::NoCheck, day(1), day(2), day(2))
                    .expect("A state"),
                r#"{"failing":true,"reason":"no_check","since":"2026-12-01","lastTold":"2026-12-02","lastDay":"2026-12-02"}"#,
            ),
        ];
        for (stored, decided, json) in pairs {
            assert_eq!(serde_json::to_string(&stored).expect("JSON"), json);
            assert_eq!(serde_json::to_string(&decided).expect("JSON"), json);
            assert_eq!(to_alert_state(&stored), Ok(decided));
            assert_eq!(to_watch_state(&decided), Ok(stored));
        }
    }
}
