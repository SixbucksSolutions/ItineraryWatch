//! Integration tests of the Celebrity adapter's public API (E0.3-T02-S01), over a fake `Fetch` that
//! serves the recorded and constructed fixtures and records every request. No test reaches the
//! network.

mod common;
mod days;
mod failures;
mod paging;
mod records;
mod request;
mod sailing_checks;
