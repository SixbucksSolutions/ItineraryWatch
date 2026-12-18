//! The users and their identities (E0.7-T01-S02; D17, D66, D92, D104): a [`User`], its
//! [`Identity`] item, and the [`AccountStore`] they are kept in, with an in-memory
//! [`MemoryAccountStore`].
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The crate makes no request, uses no AWS SDK and reads no clock. `store::DynamoStore` is the
//! table's [`AccountStore`]; `docs/history-table.md` lays its items out. It depends on the `watch`
//! crate for [`EmailAddress`](watch::EmailAddress) only, and MUST NOT depend on any AWS crate.
//!
//! # The design calls
//!
//! - **Our own ids hide the identity provider's** (D104). A [`UserId`] is **a version 4 UUID in
//!   lowercase with hyphens**, which the API makes ([`UserId::random`]); parsing refuses any other
//!   version, uppercase, braces, a URN and the form with no hyphens. It converts to and from
//!   [`uuid::Uuid`], for the `watch` crate's owner and watches (E0.7-T01-S03).
//! - **The provider's user id is held in one item only**, the identity item, `IDENTITY#<provider>|
//!   <its id>`, `META`, which points at the user's id. **No response, path, log, panic message,
//!   `Debug` output, error text or other item MAY hold it.** [`Subject`] is the id: its `Debug` is
//!   `Subject(..)`, it has no `Display`, and [`Subject::expose`] is the one way to its text, which
//!   only the table's keys and the identity item use. A provider added later adds a [`Provider`]
//!   and items beside Clerk's, pointing at the same users.
//! - **A user** holds its id, the address from a claim in the session token ([`EmailAddress`](
//!   watch::EmailAddress), whose `Debug` hides it) and a [`TimeZone`], or none: a time is then
//!   shown in UTC, labelled (D96). **A time zone is checked for its shape only**: this crate holds
//!   no time zone database, and the API checks a name against the one compiled into it before it
//!   makes a [`TimeZone`].
//! - **A user is made with its identity item as the commit point** ([`AccountStore::make_user`]),
//!   as a check's item is (D66): the user item first, the identity item last, each on the
//!   condition that no item has its key. An identity that exists always has its user; a user with
//!   no identity is never reached from one.
//! - **A write to an existing user puts the whole item on a condition** that it still holds what
//!   was read ([`AccountStore::refresh_email`], [`AccountStore::set_time_zone`],
//!   [`AccountStore::set_admin`]), so that it never makes a user without an identity and two
//!   writes never lose each other's field. No store needs more than `GetItem`, `PutItem`, `Query`
//!   and `DeleteItem`.
//! - **An admin** (E0.9-T01-S03, D147) **is marked on the user** ([`User::is_admin`], written
//!   only while `true`) **and by an admins' item**, `ADMINS`, `USER#<uuid>`, so that
//!   [`AccountStore::admins`] finds every admin with one `Query`. [`AccountStore::set_admin`]
//!   writes the flag first and the admins' item last, on every call, so that the next call puts
//!   right one cut off between them.
//! - **Every user who signs in is named by a users' item** (E0.12-T02-S05, D252), `USERS`,
//!   `USER#<uuid>`, holding the user's id and nothing else, so that [`AccountStore::users`] finds
//!   them with one `Query` and no scan. [`AccountStore::list_user`] puts it with no condition, last
//!   on every login. A user's address is read from their own user item, never from this one.

mod error;
mod identity;
mod ids;
mod memory;
mod store;
mod user;

pub use error::{SubjectError, TimeZoneError, UserIdError};
pub use identity::{Identity, IdentityRecord, Provider, Subject};
pub use ids::UserId;
pub use memory::{MemoryAccountError, MemoryAccountStore};
pub use store::{AccountStore, MadeUser};
pub use user::{TimeZone, User};
