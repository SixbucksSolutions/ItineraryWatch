//! Integration tests of the `store` crate's public API (E0.4-T02-S01): the `DynamoDB` store's
//! round trips, conditions, reads and pagination, its sailing key's encoding, and its parity with
//! `history::MemoryStore`, (E0.6-T01-S03) its watches, days and alert states, (E0.7-T01-S04) its
//! searches' attempts, (E0.8-T06-S01) its sailings' ids and their lookups, and (E0.9-T01-S04) its
//! settings item, over the layout in `docs/history-table.md`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The store's tests run against `DynamoDB` Local, on localhost only.** The endpoint comes from
//!   `ITINERARYWATCH_DYNAMODB_LOCAL`, which MUST be `http://localhost:<port>` or
//!   `http://127.0.0.1:<port>`; any other value makes a test panic, so no test can reach AWS. No
//!   test reads an AWS credential or makes any other request.
//! - **A test whose variable is not set skips and says so on stderr**, and passes, except where
//!   `CI` is set, where it fails: CI starts `DynamoDB` Local as a service container, and a broken
//!   container MUST NOT be read as a pass.
//! - **Each test makes its own table**, so the tests run at once. The key encoding's and the
//!   endpoint guard's tests need no `DynamoDB` and always run.
//!
//! The tests are one binary with a module for each concern, as the `history` crate's are, so that
//! the harness, the fixtures and the snapshot are written once.

/// Starts the harness for the test that calls it, or returns from the test when it skips.
macro_rules! start {
    () => {{
        fn marker() {}
        match $crate::common::Harness::start($crate::common::test_name(std::any::type_name_of_val(
            &marker,
        ))) {
            Some(harness) => harness,
            None => return,
        }
    }};
}

mod common;

mod accounts;
mod attempts;
mod conditions;
mod cut_off;
mod emptying;
mod guard;
mod key_encoding;
mod layout;
mod owned_watches;
mod pagination;
mod parity;
mod reads;
mod round_trips;
mod sailing_ids;
mod settings;
mod watches;
