//! Integration tests of the Norwegian adapter's public API (E0.5-T02-S01), over a fake `Fetch`
//! that serves the recorded fixtures and constructed variants of them, and records every request.
//! No test reaches the network.

mod cache;
mod canonical;
mod common;
mod events;
mod failures;
mod joy;
mod limits;
mod market;
mod requests;
mod sailings;
mod search;
