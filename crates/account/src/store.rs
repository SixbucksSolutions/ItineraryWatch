//! The store the users and their identities are kept in.

use watch::EmailAddress;

use crate::{Identity, TimeZone, User, UserId};

/// What making a user for an identity gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MadeUser {
    /// A new user was made, with its identity item written last as the commit point.
    Made(User),
    /// The identity already had a user, so nothing was made: its id. **The caller then uses that
    /// user**, as `POST /login` does for a caller it has seen before.
    Existing(UserId),
}

/// Where the users and their identity items are kept: the in-memory
/// [`MemoryAccountStore`](crate::MemoryAccountStore) here, and `store::DynamoStore` over the table
/// (`docs/history-table.md`).
///
/// RFC 2119 keywords; the capitals are load-bearing.
///
/// - **Every read MUST be strongly consistent** (for `DynamoDB`, `ConsistentRead`): a login that
///   follows a login MUST see the user the first one made.
/// - **A user is made with its identity item as the commit point** ([`AccountStore::make_user`]):
///   the user is written first and the identity last, so that **an identity that exists always
///   has its user**, and a user written without its identity is never reached from an identity.
/// - **A write to an existing user MUST put the whole user on a condition that it still holds
///   what was read**, so that it never makes a user without an identity, and never loses another
///   write's change to the other field.
/// - **No method returns, and no error holds, an email address or a provider's id in text**
///   (D92, D104).
pub trait AccountStore {
    /// Why a read or a write failed.
    type Error: std::error::Error;

    /// The user `identity` points at, if the identity item exists.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, an item cannot be read as its type, or the identity points
    /// at a user that is not stored.
    fn user_for_identity(&self, identity: &Identity) -> Result<Option<User>, Self::Error>;

    /// The user `id` names, if stored. **It does not check that the user has an identity**: the
    /// API only reads an id that an identity pointed it at, or that the caller sent, and answers
    /// 404 unless the id is the caller's own.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or the item cannot be read as a user.
    fn user(&self, id: &UserId) -> Result<Option<User>, Self::Error>;

    /// Makes a user for `identity` with `email` and no time zone, a new [`UserId::random`] id,
    /// unless the identity already has one: [`MadeUser::Existing`] gives its id, and nothing is
    /// written.
    ///
    /// **The user item is written first, on the condition that no item has its key, and the
    /// identity item last, on the same condition, as the commit point** (D66, D104). A call cut
    /// off between them leaves a user item that no identity points at, which nothing reads; a
    /// call that loses the race for the identity to another call removes its own user item where
    /// it can, and gives the winner's id.
    ///
    /// # Errors
    ///
    /// When the store cannot be read or written, or an item cannot be read as its type.
    fn make_user(
        &mut self,
        identity: &Identity,
        email: &EmailAddress,
    ) -> Result<MadeUser, Self::Error>;

    /// Gives the user `id` the address `email`, and gives the user as stored: `None`, writing
    /// nothing, when no such user is stored, and no write when the address is already `email`.
    ///
    /// # Errors
    ///
    /// When the store cannot be read or written, or the user changed too often while it was
    /// written.
    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &EmailAddress,
    ) -> Result<Option<User>, Self::Error>;

    /// Sets the user `id`'s time zone, or clears it with `None`, and gives the user as stored:
    /// `None`, writing nothing, when no such user is stored, and no write when the time zone is
    /// already the one given. The name is not looked up here (`TimeZone`'s rustdoc).
    ///
    /// # Errors
    ///
    /// When the store cannot be read or written, or the user changed too often while it was
    /// written.
    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, Self::Error>;
}
