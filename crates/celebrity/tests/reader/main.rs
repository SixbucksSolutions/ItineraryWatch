//! Integration tests of the Celebrity reader's public API, over a fake `Fetch` that serves the
//! recorded and constructed fixtures and records every request. No test reaches the network.

mod common;
mod market;
mod read_failures;
mod read_results;
mod read_variants;
mod search_request;
