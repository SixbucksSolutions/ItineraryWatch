//! Integration tests of the `api-lambda` crate's public API (E0.7-T02-S01, E0.7-T03-S01; D104,
//! D106, D108, D112): the token's verifier, the routes over `Api::handle`, memory stores and a fake
//! queue, the watches' routes, `/` as the one 404 (D139), the CORS preflight's 204 (D127), and the
//! payload 2.0 parse. Every token is signed by a test RSA key made at test time, and the clock is a
//! fixed `now`. No test reaches the network, an AWS service, a cruise line or Clerk.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! Every response of every test goes through `common::check_every_response`: it carries
//! `Cache-Control: private, no-store`, an error is `{"error", "message"}`, no body but the
//! caller's own user holds an address, no body holds the token or the Clerk id, and a 204 has no
//! body.

mod act_as;
mod admin;
mod admin_routes;
mod admin_routes_lines;
mod admin_routes_searches;
mod admin_routes_settings;
mod admin_routes_support;
mod admin_users;
mod api_facts;
mod checks;
mod common;
mod config;
mod deadline;
mod event;
mod failures;
mod isolation;
mod login;
mod login_case;
mod patch;
mod preflight;
mod protocol;
mod sailings;
mod sailings_changes;
mod users;
mod verifier_accepts;
mod verifier_refuses;
mod watch_isolation;
mod watch_queue;
mod watches;
