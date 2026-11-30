//! Integration tests of the `checker` crate's public API (E0.4-T02-S02): one check of one search,
//! through the real Celebrity adapter and the in-memory store, over a fake `Fetch` that answers
//! from `fixtures/celebrity/` and counts its calls. No test reaches the network or an AWS service,
//! and only the test of `SystemClock` itself reads the system clock: every other time is a
//! closure's or a fixed `UtcSeconds`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.

mod clock;
mod common;
mod failed_reads;
mod refusals;
mod rehearsal;
mod requests;
mod search_id;
mod store_errors;
