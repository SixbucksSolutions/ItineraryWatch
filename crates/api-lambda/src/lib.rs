//! The API Lambda function's library (E0.7-T02-S01, E0.7-T03-S01, E0.8-T01-S01, E0.8-T01-S02,
//! E0.8-T04-S01, E0.8-T06-S01, E0.9-T02-S01, E0.12-T02-S03, E0.12-T02-S05; D92, D104, D106, D108,
//! D112, D113, D120, D127, D139, D140, D143, D147, D152, D212, D247, D252):
//! API Gateway's HTTP API payload format 2.0 in and out ([`ApiRequest`], [`ApiResponse`]), Clerk's
//! session token verified with no network call ([`Verifier`]), and the routes ([`Api`]): `POST
//! /login`; `GET` and `PATCH /users/{id}`; `GET` and `POST /watches`; `GET`, `PATCH` and `DELETE
//! /watches/{id}`; read from the history alone, `GET /sailings/{id}?user={userId}`, a sailing's
//! history,
//! and `GET /sailings?watch={id}`, the sailings a watch's searches have listed; for an admin
//! only, `GET /admin/searches`, `GET /admin/lines`, `GET` and `PATCH /admin/settings`, and `GET
//! /admin/users`; `OPTIONS` on every path, the CORS preflight; and `X-Act-As`, an admin acting as
//! another user.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The configuration MUST be checked whole before any request is answered**
//!   ([`config_from`]): the table ([`TABLE_VARIABLE`]), Clerk's issuer ([`ISSUER_VARIABLE`]), its
//!   PEM public key ([`PUBLIC_KEY_VARIABLE`]), the authorized parties
//!   ([`AUTHORIZED_PARTIES_VARIABLE`]) and the checks queue's URL ([`QUEUE_VARIABLE`]). **The
//!   function holds no Clerk publishable key** since E0.8-T04-S01 (D139): only the demo page read
//!   it, and the web app keeps its own copy. **A refusal names the variable and MUST NOT
//!   hold its value.**
//! - **The warming ping, exactly [`WARMING_PING`], `{"warm":true}`, is answered at once and is not
//!   a request** (D129, #74, E0.8-T02-S03): [`Payload::read`] recognises it before reading a
//!   request, and the binary answers it with `null`, reading no token, store or queue, making no
//!   network call and logging nothing above debug. **It MUST NOT be logged as a failed request.**
//!   It comes after the configuration's check, so a misconfigured deploy writes an error line
//!   naming the variable to the function's log within 3 minutes, which Terry MAY read; nothing
//!   monitors or alarms on it.
//!   Every other payload that is not a payload format 2.0 request is still the 400
//!   ([`ApiResponse::bad_event`]).
//! - **The token is read from the `Authorization` header only, never from a cookie** (D106), and
//!   is verified as [`Verifier`]'s rustdoc says: RS256 only, the issuer exactly, 5 seconds' leeway,
//!   `azp` one of the configured origins exactly and `sts` exactly `active`. **Its `admin` claim
//!   makes an admin only when it is the JSON value `true`** ([`Caller::is_admin`], E0.9-T01-S03),
//!   and no value of it refuses a token.
//! - **`POST /login` marks the caller's user an admin or not from that claim, on every login**,
//!   the first included, through `account::AccountStore::set_admin`, then **puts the user's users'
//!   item last, through `account::AccountStore::list_user`** (E0.12-T02-S05, D252), and **the
//!   user's JSON, from it and from `GET` and `PATCH /users/{id}`, always holds `admin`, a boolean**
//!   (D147, 3).
//! - **Every admin route MUST first make the one admin check** (`Api::admin`, private): the
//!   caller whose token's `admin` claim is `true`, and **the one 404 to everyone else**, signed in
//!   or not (D113, D147, 1). **The admin routes** (E0.9-T02-S01), `GET /admin/searches`, `GET
//!   /admin/lines`, `GET` and `PATCH /admin/settings`, and `GET /admin/users` (E0.12-T02-S05), each
//!   make it first; `crate::admin`'s rustdoc gives their bodies and their reads. **No admin route
//!   MAY read a cruise line, queue anything, or write anything but `PATCH /admin/settings`'s
//!   settings item**, and no answer of theirs MAY hold a watch's title, owner or id, a user's id or
//!   an address, but `GET /admin/users`' list of the users who are not admins (D252).
//! - **`X-Act-As: <user id>` is checked in one place, on every request that carries it**
//!   (E0.12-T02-S05, D212, D252; `Api::respond`, private `Api::acting`): the caller's token MUST be
//!   an admin's, the value one `UUIDv4` in lowercase with hyphens, checked before anything is
//!   read, the admin MUST have a user of their own, and the named user's own item MUST be stored
//!   and not an admin's. **Anything else is the one 404**, byte for byte an unknown path's, a
//!   missing or refused token included. **While acting, the admin routes and `POST /login` are the
//!   one 404, with nothing written, and every other route answers as the acted user**, `?user=` on
//!   a sailing naming them. **The request's log line names the admin's user id and the acted
//!   user's id, and nothing else of either** ([`Handled::log_lines`]).
//! - **Authentication comes before the route's 404** for `/login`, `/users/{id}`, `/watches`,
//!   `/watches/{id}`, `/sailings` and `/sailings/{id}`, and every refusal is the same 401, so an
//!   unauthenticated caller learns nothing.
//! - **`GET /watches` and `GET /sailings?watch={id}` each answer `lastCheckDay` and
//!   `checksStopped`** (E0.12-T02-S03, D247): the newest check day over every search the watches
//!   hold whose line is not paused, and whether it is before yesterday by the UTC day. They are
//!   read as `GET /admin/lines` reads, the latest checks at once, and **tell a user nothing of
//!   another's watches but that date and that flag**. `GET /sailings?watch={id}` also answers each
//!   search's `lastReadDay` and each sailing's `changeDays` and `lastChangeDay`. `crate::checks`
//!   and `crate::sailings` say how. **The history [`Api::handle`] is given MUST be `Sync`**, since
//!   those reads are made from several threads.
//! - **`OPTIONS`, the CORS preflight, MUST be a 204 with no body on every path, one no route has
//!   included, before anything else** (D127, D152): before the path is routed, before
//!   authentication and before the 405, so that a preflight never tells one path from another.
//!   It MUST NOT read the token, any store, the history's and the settings' included, or the
//!   queue, and carries `Cache-Control` alone: no `Allow`, and no CORS header, since API Gateway
//!   adds the CORS configuration's headers, its max-age of a day among them, to the function's
//!   answer. **No `Allow` list MAY name `OPTIONS`.**
//! - **A method a known path does not answer is a 405 with `Allow`, before authentication**
//!   (D111), **except on an admin path, where it is the one 404, with no `Allow`, for every
//!   caller** (D152). A path no route has, `/` since E0.8-T04-S01 included, is the one 404
//!   whatever the method but `OPTIONS`.
//! - **The API MUST read only the user its caller's identity points at** (D108), or, while an
//!   admin acts as another user, that user, whom the check of `X-Act-As` read (D252), and answers
//!   404 for any other id, a malformed one, and a caller with no user yet.
//! - **A watch is read, changed and removed only by its owner, and every other case is the one
//!   404**: a malformed id, a free one, another user's and a v0.6 watch's alike, so that no route
//!   tells a free id from another's (D104, D108). **A watch's id is one the API makes**, never
//!   one its caller chose. `crate::watches`' rustdoc gives the rules of a watch's body.
//! - **A sailing's history is answered only to a caller one of whose own watches holds a search
//!   that has listed it**, listed today or not (D120, 5), **and every other case is the one 404**:
//!   a malformed id, a free one, a leftover lookup, a caller with no user, a sailing no search of
//!   the caller's has listed and a sailing with no version alike (D113). **A sailing is named by
//!   its `UUIDv4` id alone** (E0.8-T06-S01, D140), checked by `watch::parse_uuid_v4` (D108), and
//!   found through `history::sailing_by_id`, which answers only when the sailing's id item names
//!   the same id. **`/sailings/{line}/{ship}/{date}` is no route since then** (D140, 3): it is the
//!   one 404 a path no route has, with no redirect. **Its query MUST be exactly `user=<the caller's
//!   own user id>`** (D125), so that a browser's cache keys each user's answer apart; it is checked
//!   after authentication against the user the caller's identity points at, anything else is the
//!   one 404, and the id MUST NOT be logged. **`GET /sailings?watch={id}` answers only the caller's
//!   own owned watch**, its query exactly one `watch` parameter, and the one 404 for anything else,
//!   and gives each sailing's `id`, or `null` for one with none (D143, 6). Both read only the
//!   table, through the `history` crate's [`history::Store`] and [`history::SailingIds`], which
//!   [`Api::handle`] is given read-only: **neither MAY write, queue, make a sailing's id or make a
//!   request to a cruise line** (D120, 5). `crate::sailings`' rustdoc gives their bodies.
//! - **A search no watch held before a write is queued for its check at once**, through the
//!   dispatcher's [`dispatcher_lambda::Queue`] with its message (D112). **The write is the commit
//!   point**: a send the queue refuses leaves the answer a success, and [`Handled::unqueued`]
//!   names it by its search's id and error code for the log.
//! - **No response body other than the caller's own user, the acted user's own while acting, and
//!   `GET /admin/users`' list MAY hold an address, and none MAY hold the token or the `sub`** (D92,
//!   D104, D252). A watch's answer holds its own title and URLs, to its
//!   owner only. A store's error is a 500 with no detail.
//! - **Every response carries `Cache-Control: private, no-store`** (D104), **except a sailing's
//!   history, a 200 of `GET /sailings/{id}`, which carries `private, max-age=<n>`**, `n` the
//!   seconds until the next 12:00:00 UTC strictly after the request ([`max_age`]), by which the
//!   day's checks are done (D83, D117, D120, 8). No shared cache MAY store either. Every error is
//!   JSON, `{"error": "<code>", "message": "<a sentence>"}`. A removal and a preflight are each a
//!   204 with no body.
//! - **The API serves no page**: v0.7's demo page at `/` was removed by E0.8-T04-S01 (D120 9,
//!   D139), when the web app shipped. **`/` is no route**, so `GET`, `HEAD`, `DELETE` and every
//!   other method on it but `OPTIONS` get the one 404 an unknown path gets (D113); `OPTIONS` gets
//!   the preflight's 204, as on every path (D152).
//! - **Every request's store and queue calls MUST end within [`REQUEST_DEADLINE`] of the
//!   invocation's start** (E0.7-T04-S02, D111, D113), so that the function answers before API
//!   Gateway's 29-second integration timeout: the binary gives its three stores and its queue that
//!   deadline (`store::DynamoStore::with_deadline`, `dispatcher_lambda::SqsQueue::with_deadline`).
//!   A store call cut off is a 500 with no detail, as any store error; a send cut off after the
//!   write is a search not queued, logged by its id and the code `deadline`, and the answer stands.
//! - **The library reads no clock or environment, and makes no request but through the stores and
//!   the queue it is given**: the binary gives it the variables, the stores, the queue and the
//!   time, from which the UTC day of a queued check, and `GET /admin/lines`' day, is read. **No
//!   route makes a request to a cruise line**: a URL is checked by its adapter's
//!   `canonical_search`, which fetches nothing.

use std::time::Duration;

mod admin;
mod api;
mod checks;
mod config;
mod event;
mod log;
mod parallel;
mod sailings;
mod token;
mod watches;

pub use api::{Acted, Api, Handled};
pub use config::{
    AUTHORIZED_PARTIES_VARIABLE, Config, ConfigError, ISSUER_VARIABLE, PUBLIC_KEY_VARIABLE,
    QUEUE_VARIABLE, TABLE_VARIABLE, TokenSettings, config_from,
};
pub use event::{ApiRequest, ApiResponse, BadEvent, Payload, WARMING_PING, is_warming_ping};
pub use log::{Level, LogLine, method_name};
pub use sailings::{FRESH_UNTIL, max_age};
pub use token::{Caller, LEEWAY_SECONDS, Refusal, Verifier};
pub use watches::{HOLD_BACK_FROM, MAX_URL_BYTES};

/// How long after an invocation starts its store and queue calls MUST have ended (E0.7-T04-S02):
/// 20 seconds. The stack's timeouts are sized on it (`infra/itinerarywatch_infra/api.py`): 5
/// seconds more for the answer make the function's 25-second timeout, inside API Gateway's
/// 29-second integration timeout. A first login makes about five `DynamoDB` calls and a watch's
/// write about four calls and a send, each bounded at 15 seconds by the checker's constants, so
/// that no sum of their bounds fits; the deadline is what does.
pub const REQUEST_DEADLINE: Duration = Duration::from_secs(20);
