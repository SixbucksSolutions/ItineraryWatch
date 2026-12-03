//! The invocation's payload, and why an invocation is refused before anything is read.

use std::fmt;

use rehearsal_lambda::Step;
use serde_json::Value;

use crate::Mode;

/// The payload's one key for a rehearsal.
const REHEARSAL_KEY: &str = "rehearsal";

/// Why an invocation read nothing and sent nothing at all. Its text is a sentence for a person,
/// which names a variable but never holds a credential, an address or anything the payload holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A variable the function needs is not set.
    Missing(&'static str),
    /// A variable is set to something the function cannot use.
    Malformed {
        /// The variable.
        variable: &'static str,
        /// Why, as a sentence that holds nothing of its value.
        why: String,
    },
    /// The payload is not exactly `{}` or `{"rehearsal": n}` with `n` from 1 to 4.
    Payload(&'static str),
    /// The clock reads before 1970-01-01, which a working clock never does.
    Clock,
    /// The day's run could not read the watches at all, so it could not know the day's searches
    /// (E0.7-T02-S02). Nothing was claimed or sent: a later run decides the day.
    Watches,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(variable) => write!(
                f,
                "The function's configuration has no {variable}, so nothing was read or sent."
            ),
            Self::Malformed { variable, why } => write!(
                f,
                "The function's {variable} is malformed, so nothing was read or sent: {why}"
            ),
            Self::Payload(why) => write!(
                f,
                "The invocation's payload is refused, so nothing was read or sent: {why}"
            ),
            Self::Clock => {
                f.write_str("The clock reads before 1970-01-01, so nothing was read or sent.")
            }
            Self::Watches => f.write_str(
                "The watches could not be read, so the day's searches are not known and nothing \
                 was claimed or sent.",
            ),
        }
    }
}

impl std::error::Error for Refused {}

impl From<checker_lambda::Refused> for Refused {
    fn from(refused: checker_lambda::Refused) -> Self {
        match refused {
            checker_lambda::Refused::Missing(variable) => Self::Missing(variable),
            checker_lambda::Refused::Malformed { variable, why } => {
                Self::Malformed { variable, why }
            }
            // The checker's payload is never read here; its sentence is not this function's.
            checker_lambda::Refused::Payload(_) => {
                Self::Payload("It is not the notifier's payload.")
            }
            checker_lambda::Refused::Clock => Self::Clock,
        }
    }
}

/// What the payload asks for, checked: **exactly `{}`, the day's run, or `{"rehearsal": n}`, `n` a
/// whole number from 1 to 4, a rehearsal of step `n`, and nothing else.**
///
/// Anything else is refused: a payload that is not an object; an object with another key, or with
/// `rehearsal` and another key; a `rehearsal` that is not a whole number (`"2"`, `2.0`, `2.5`,
/// `null`, `true`, a list) or is out of range (`0`, `5`, a negative number). **No sentence repeats
/// anything the payload holds**, so that the log line a refusal writes holds nothing a caller chose.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other payload.
pub fn mode(payload: &Value) -> Result<Mode, Refused> {
    let Value::Object(fields) = payload else {
        return Err(Refused::Payload("It is not a JSON object."));
    };
    if fields.is_empty() {
        return Ok(Mode::Day);
    }
    let Some(step) = fields.get(REHEARSAL_KEY) else {
        return Err(Refused::Payload(
            "It holds a key other than `rehearsal`; the day's run is `{}`.",
        ));
    };
    if fields.len() != 1 {
        return Err(Refused::Payload("It holds a key other than `rehearsal`."));
    }
    step.as_u64()
        .and_then(|number| u8::try_from(number).ok())
        .and_then(Step::new)
        .map(Mode::Rehearsal)
        .ok_or(Refused::Payload(
            "Its `rehearsal` is not a whole number from 1 to 4.",
        ))
}

#[cfg(test)]
mod payload_tests {
    use serde_json::json;

    use super::{Mode, Refused, Step, mode};

    #[test]
    fn the_days_run_and_each_step_are_read() {
        assert_eq!(mode(&json!({})), Ok(Mode::Day));
        for number in 1..=4 {
            assert_eq!(
                mode(&json!({ "rehearsal": number })),
                Ok(Mode::Rehearsal(Step::new(number).expect("A step")))
            );
        }
    }

    #[test]
    fn every_other_payload_is_refused_with_a_sentence_that_repeats_none_of_it() {
        for payload in [
            json!(null),
            json!([]),
            json!("{}"),
            json!(1),
            json!({ "rehearsal": 0 }),
            json!({ "rehearsal": 5 }),
            json!({ "rehearsal": 261 }),
            json!({ "rehearsal": -1 }),
            json!({ "rehearsal": 2.0 }),
            json!({ "rehearsal": 2.5 }),
            json!({ "rehearsal": "2" }),
            json!({ "rehearsal": null }),
            json!({ "rehearsal": true }),
            json!({ "rehearsal": [2] }),
            json!({ "rehearsal": 2, "zz-other": 1 }),
            json!({ "zz-other": 1 }),
            json!({ "step": 2 }),
            json!({ "search": 0 }),
        ] {
            let refused = mode(&payload).expect_err("Refused");
            assert!(matches!(refused, Refused::Payload(_)), "{refused}");
            let text = refused.to_string();
            assert!(
                text.starts_with("The invocation's payload is refused"),
                "{text}"
            );
            for held in ["zz-other", "261", "2.5", "\"2\""] {
                assert!(!text.contains(held), "{text}");
            }
        }
    }

    #[test]
    fn the_checkers_refusals_keep_their_variable_and_never_its_payload_sentence() {
        let refused = Refused::from(checker_lambda::Refused::Missing("ITINERARYWATCH_TABLE"));
        assert_eq!(refused, Refused::Missing("ITINERARYWATCH_TABLE"));
        assert!(refused.to_string().contains("ITINERARYWATCH_TABLE"));
        let refused = Refused::from(checker_lambda::Refused::Payload("zz-payload".to_owned()));
        assert!(!refused.to_string().contains("zz-payload"));
    }
}
