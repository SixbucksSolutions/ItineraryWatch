//! What the test modules share: the `DynamoDB` Local harness, the fixtures, a store that can be cut
//! off, and a snapshot of what a store holds.

mod cut_off;
mod fixtures;
mod harness;
mod snapshot;

pub(crate) use cut_off::{CutOff, CutOffError};
pub(crate) use fixtures::*;
pub(crate) use harness::{Harness, check_endpoint, require_endpoint, test_name};
pub(crate) use snapshot::{Snapshot, snapshot};
