//! Integration tests of the `summary` crate's public API (E0.6-T01-S01), written from the story's
//! contract: when there is a summary (D7, D9), its subject, its exact text, the order of its
//! sections and changes, the lines that say how a changed sailing differs, D67's times and each
//! refusal. Every sailing is constructed in the tests: no test reads a fixture file, reaches the
//! network or reads a clock.

mod common;
mod details;
mod links;
mod not_checked;
mod order;
mod refusals;
mod subject;
mod text;
mod times;
mod when;
