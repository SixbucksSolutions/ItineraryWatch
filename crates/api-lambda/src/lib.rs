//! The API Lambda function's library (E0.7-T02-S01; D92, D104, D106, D108): API Gateway's HTTP
//! API payload format 2.0 in and out ([`ApiRequest`], [`ApiResponse`]), Clerk's session token
//! verified with no network call ([`Verifier`]), and the routes ([`Api`]): `GET /`, the demo page;
//! `POST /login`; and `GET` and `PATCH /users/{id}`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The configuration MUST be checked whole before any request is answered**
//!   ([`config_from`]): the table ([`TABLE_VARIABLE`]), Clerk's issuer ([`ISSUER_VARIABLE`]), its
//!   PEM public key ([`PUBLIC_KEY_VARIABLE`]), the authorized parties
//!   ([`AUTHORIZED_PARTIES_VARIABLE`]) and the publishable key ([`PUBLISHABLE_KEY_VARIABLE`]). **A
//!   refusal names the variable and MUST NOT hold its value.**
//! - **The token is read from the `Authorization` header only, never from a cookie** (D106), and
//!   is verified as [`Verifier`]'s rustdoc says: RS256 only, the issuer exactly, 5 seconds' leeway,
//!   `azp` one of the configured origins exactly and `sts` exactly `active`.
//! - **Authentication comes before the route's 404** for `/login` and `/users/{id}`, and every
//!   refusal is the same 401, so an unauthenticated caller learns nothing.
//! - **The API MUST read only the user its caller's identity points at** (D108), and answers 404
//!   for any other id, a malformed one, and a caller with no user yet.
//! - **No response body other than the caller's own user MAY hold an address, and none MAY hold
//!   the token or the `sub`** (D92, D104). A store's error is a 500 with no detail.
//! - **Every response carries `Cache-Control: private, no-store`** (D104), and every error is
//!   JSON, `{"error": "<code>", "message": "<a sentence>"}`.
//! - **The demo page is one HTML document with one inline script** (D106), sent with a
//!   Content-Security-Policy whose `script-src` holds that script's SHA-256, computed from the
//!   same constant the page embeds. It MUST be removed when v0.8's web app ships.
//! - **The library makes no request and reads no clock or environment**: the binary gives it the
//!   variables, the store and the time.

mod api;
mod config;
mod event;
mod page;
mod token;

pub use api::{Api, Handled};
pub use config::{
    AUTHORIZED_PARTIES_VARIABLE, Config, ConfigError, ISSUER_VARIABLE, PUBLIC_KEY_VARIABLE,
    PUBLISHABLE_KEY_VARIABLE, TABLE_VARIABLE, TokenSettings, config_from,
};
pub use event::{ApiRequest, ApiResponse, BadEvent};
pub use token::{Caller, LEEWAY_SECONDS, Refusal, Verifier};
