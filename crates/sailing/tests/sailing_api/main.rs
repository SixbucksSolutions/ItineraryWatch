//! Integration tests of the `sailing` crate's public API (E0.3-T01-S02, E0.3-T01-S03): the common
//! sailing record, its days and their stops, its dates and times, its JSON wire format and the
//! adapter interface. No test reaches the network.

mod adapter;
mod common;
mod dates;
mod day;
mod record;
mod wire;
