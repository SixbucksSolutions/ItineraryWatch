//! Integration tests of the Norwegian reader's public API, over a fake transport that serves the
//! fixtures in `fixtures/norwegian/` and records every request. No test reaches the network.

mod common;
mod failures;
mod market;
mod read;
mod sailings_limit;
mod search_request;
