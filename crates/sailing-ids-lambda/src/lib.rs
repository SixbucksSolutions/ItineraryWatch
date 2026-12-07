//! The sailing ids' backfill Lambda function's logic (E0.8-T06-S01, D143, 4): every sailing the
//! data table holds given its `UUIDv4` id, the ids it already has kept, and counts answered.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The payload MUST be exactly `{"backfill":true}`** ([`backfill_requested`]), and nothing
//!   else; any other payload is refused before any read, with a sentence that repeats nothing it
//!   holds. **The table MUST come from `ITINERARYWATCH_TABLE` alone**, read by
//!   `checker_lambda::table_config`; a missing or malformed configuration refuses the invocation
//!   before any read.
//! - **Every sailing is found by its first version** ([`EverySailing`]): over `store::DynamoStore`,
//!   its one `Scan`, filtered on `begins_with(pk, :sailing) AND sk = :first` with `pk` alone
//!   projected.
//! - **Each sailing's id MUST be made by `history::ensure_sailing_id`**, D104's identity pattern,
//!   so that a sailing a check lists while the backfill runs still ends with exactly one id. A
//!   sailing that already has one keeps it: **a second run MUST change nothing** and finds every
//!   id.
//! - **Its role MAY call `dynamodb:Scan`, `GetItem`, `PutItem` and `DeleteItem` on the data table,
//!   and nothing else** (D143, 4).
//! - **The answer is counts only** ([`Backfilled`]), and so is every log line, but a refusal's
//!   sentence or a store error's fixed sentence for its kind, which names no sailing. It makes no
//!   request to a cruise line, and reads no clock.
//!
//! ```json
//! { "sailings": 41, "made": 3, "found": 38 }
//! ```

use std::fmt;

use history::{EnsuredId, MemoryStore, SailingIdStore, ensure_sailing_id};
use sailing::SailingKey;
use serde::Serialize;
use serde_json::Value;
use store::{DynamoStore, StoreError};

/// The payload's one key.
const BACKFILL_KEY: &str = "backfill";

/// Why an invocation read nothing at all. Its text is a sentence for a person, which names a
/// variable but never holds a credential or anything the payload holds.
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
    /// The payload is not exactly `{"backfill":true}`.
    Payload(&'static str),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(variable) => write!(
                f,
                "The function's configuration has no {variable}, so nothing was read or written."
            ),
            Self::Malformed { variable, why } => write!(
                f,
                "The function's {variable} is malformed, so nothing was read or written: {why}"
            ),
            Self::Payload(why) => write!(
                f,
                "The invocation's payload is refused, so nothing was read or written: {why}"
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
            // The checker's payload and clock are never read here.
            checker_lambda::Refused::Payload(_) | checker_lambda::Refused::Clock => {
                Self::Payload("It is not the backfill's payload.")
            }
        }
    }
}

/// Checks that the payload asks for the backfill: **exactly `{"backfill":true}`**.
///
/// # Errors
///
/// [`Refused::Payload`] with why, for any other payload: not an object, another key or a key
/// more, or a `backfill` that is not `true`.
pub fn backfill_requested(payload: &Value) -> Result<(), Refused> {
    let Value::Object(fields) = payload else {
        return Err(Refused::Payload("It is not a JSON object."));
    };
    let Some(backfill) = fields.get(BACKFILL_KEY) else {
        return Err(Refused::Payload(
            "It has no `backfill`; the backfill's payload is exactly {\"backfill\":true}.",
        ));
    };
    if fields.len() != 1 {
        return Err(Refused::Payload("It holds a key other than `backfill`."));
    }
    if *backfill != Value::Bool(true) {
        return Err(Refused::Payload("Its `backfill` is not `true`."));
    }
    Ok(())
}

/// A store that can find every sailing it holds, by its first version, as well as make their ids.
pub trait EverySailing: SailingIdStore {
    /// Every sailing with a first version, each once, in key order.
    ///
    /// # Errors
    ///
    /// The store's error when its read fails.
    fn every_sailing(&self) -> Result<Vec<SailingKey>, Self::Error>;
}

impl EverySailing for DynamoStore {
    fn every_sailing(&self) -> Result<Vec<SailingKey>, StoreError> {
        self.sailing_keys()
    }
}

impl EverySailing for MemoryStore {
    fn every_sailing(&self) -> Result<Vec<SailingKey>, history::MemoryError> {
        Ok(self.sailing_keys())
    }
}

/// What a backfill did, as counts only: the function's whole answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Backfilled {
    /// The sailings the table holds, found by their first versions.
    pub sailings: usize,
    /// The ids this run made: the sailings that had none when it read them.
    pub made: usize,
    /// The ids this run found already made, by a check or an earlier run.
    pub found: usize,
}

/// Gives every sailing `store` holds its id, in key order, on the calling thread, and counts what
/// it did. It stops at the first error: the ids made before it stay, and a run after it finds them.
///
/// # Errors
///
/// The store's error when the sailings cannot be found, or a sailing's id cannot be read or made.
pub fn backfill<S: EverySailing>(store: &mut S) -> Result<Backfilled, S::Error> {
    let keys = store.every_sailing()?;
    let mut done = Backfilled {
        sailings: keys.len(),
        ..Backfilled::default()
    };
    for key in &keys {
        match ensure_sailing_id(store, key)? {
            EnsuredId::Made(_) => done.made += 1,
            EnsuredId::Found(_) => done.found += 1,
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests;
