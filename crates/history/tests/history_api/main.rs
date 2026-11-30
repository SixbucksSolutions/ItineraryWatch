//! Integration tests of the `history` crate's public API (E0.4-T01-S01): the pure comparison, the
//! store and the recording of a check, over the in-memory store, for each of the epic's design
//! calls. No test reaches the network, reads a clock or uses a fixture file: every time is a fixed
//! `UtcSeconds`.

mod already_checked;
mod baseline;
mod common;
mod compare_pure;
mod failed;
mod half_written;
mod listed_again;
mod sailing_changes;
mod same_record;
mod sharing;
