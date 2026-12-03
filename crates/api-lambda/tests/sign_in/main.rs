//! Integration tests of the `api-lambda` crate's public API (E0.7-T02-S01; D104, D106, D108): the
//! token's verifier, the routes over `Api::handle` and a memory store, the demo page, and the
//! payload 2.0 parse. Every token is signed by a test RSA key made at test time, and the clock is
//! a fixed `now`. No test reaches the network, an AWS service or Clerk.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Every response of every test goes through `common::check_every_response`: it carries
//! `Cache-Control: private, no-store`, an error is `{"error", "message"}`, no body but the
//! caller's own user holds an address, and no body holds the token or the Clerk id.

mod checks;
mod common;
mod config;
mod event;
mod failures;
mod isolation;
mod login;
mod page;
mod patch;
mod protocol;
mod users;
mod verifier_accepts;
mod verifier_refuses;
