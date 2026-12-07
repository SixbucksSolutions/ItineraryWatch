//! The admins' alert (E0.6-T01-S02, E0.9-T02-S02; D9, D96, D147): from a search's stored
//! [`AlertState`] and its check for a UTC day, the search's new state and whether to alert, and one
//! plain-text email of a day's alerts.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate is pure. It makes no request, uses no AWS SDK and no store, reads no clock and no
//! environment variable: every day, instant, time zone and setting comes in as input.
//!
//! # The rule (D96 4, with D147 4's reminder setting)
//!
//! **A search is failing on a day when its check for the day failed (D9), or when no check ran
//! that day**, which is [`AlertReason::NoCheck`]. **The admins are emailed:**
//!
//! - **On the search's first failing day** after a day it was healthy, or from no state at all:
//!   [`AlertKind::StartedFailing`].
//! - **On a day its failure's reason changes**: [`AlertKind::ReasonChanged`], with the old reason
//!   and the new.
//! - **While it keeps failing for the same reason, as often as the instance's [`Reminders`]
//!   setting says** (E0.9-T02-S02, D147 4), counted from the day the admins were last told:
//!   [`AlertKind::Reminder`], saying for how many days the search has failed, from the first
//!   failing day to the day, both counted. **With `Reminders::Every(n)` a reminder is due on
//!   exactly the `n`th day after the last telling, not the day before**: 1 is every day, and the
//!   default, [`Reminders::DEFAULT`], is every 7 days, D96's rule. **With [`Reminders::Never`] no
//!   reminder is sent.**
//! - **On the day it is read again**: [`AlertKind::Recovered`], saying since when it failed and for
//!   how many days, from its first failing day to the last day it was decided as failing, both
//!   counted.
//!
//! **The first failing day, a change of reason and the recovery MUST always be sent, whatever the
//! setting** (D147, 4).
//!
//! A healthy search read again, and a failing one that needs no telling, alert nothing.
//!
//! # A day is decided once
//!
//! [`decide`] takes the search's stored state, and **gives [`Decision::AlreadyDecided`] with that
//! state unchanged and no alert when the day is equal to or before the state's `lastDay`**, so that
//! a second run of the notifier on one UTC day, or one given an older day, decides every search
//! again and sends nothing. **A check whose own day is not the day being decided is an error**
//! ([`DecideError`]), whatever the state says.
//!
//! # The detail never leaves the email (D92)
//!
//! **An [`Alert`]'s `detail`, the failure's own sentence, goes in the admins' email only. It MUST
//! NOT reach a log, a function's answer or a job summary.** [`Alert`]'s and [`Email`]'s `Debug`
//! leave it out, and the caller MUST NOT print it either.
//!
//! # The system's time zone database is not used
//!
//! **Time zones come from the `jiff` library with the IANA database compiled into the binary**
//! ([`Zone`]). The workspace's `Cargo.toml` takes `jiff` with `default-features = false` and the
//! features `std` and `tzdb-bundle-always` only, so that none of the features that read
//! `/usr/share/zoneinfo`, `TZDIR` or a concatenated database (`tz-system`, `tzdb-zoneinfo`,
//! `tzdb-concatenated`) is built: the code that would read them is compiled out, since Lambda's
//! runtime may lack the database. **A feature of `jiff` MUST NOT be added in this crate's own
//! `Cargo.toml` or in the workspace's without checking that none of those three comes with it**; a
//! test fails when one of them is named, and another when the database `jiff` uses is not the
//! bundled one, which also catches one turned on by another crate of the build.

mod days;
mod decide;
mod render;
mod state;
mod zone;

pub use decide::{Alert, AlertKind, DecideError, Decision, Reminders, decide};
pub use render::{Email, line_name, render};
pub use state::{AlertReason, AlertState, AlertStatus, StateError};
pub use zone::{Zone, ZoneError, format_time};
