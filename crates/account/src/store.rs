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
/// - **The admins are found with one `Query`** of their items, `ADMINS`, `USER#<uuid>`, which
///   [`AccountStore::set_admin`] puts and deletes; no store scans the users (D147, 3).
/// - **The users are found with one `Query`** of their items, `USERS`, `USER#<uuid>`, which
///   [`AccountStore::list_user`] puts on every login (E0.12-T02-S05, D252); no store scans the
///   users for them either.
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

    /// Marks the user `id` an admin or not (D147, 3; E0.9-T01-S03), and gives the user as stored:
    /// `None`, writing nothing at all, when no such user is stored.
    ///
    /// **Two writes, in this order:**
    ///
    /// 1. **The user item's flag** ([`User::is_admin`]), written as any write to an existing user
    ///    is, on a condition that the user still holds what was read, and **no write when the flag
    ///    is already `admin`**.
    /// 2. **The admins' item for the user, `ADMINS`, `USER#<uuid>`, put while `admin` is `true`
    ///    and deleted while it is `false`, on every call**, whether or not the flag changed;
    ///    deleting one that is not stored is not an error.
    ///
    /// **Why this order:** the admins' item is written last and on every call, so whatever a call
    /// cut off between the two writes leaves, or an item put or deleted by hand, the next call for
    /// the user puts the admins' item right, whatever the flag then holds; and an admins' item is
    /// only ever put once its user is read as stored. A call cut off between them leaves, until
    /// the user's next call, a flag set with no admins' item (the user is not yet found as an
    /// admin) or a flag cleared with the item still stored (the user is still found, and their
    /// item says they are not one).
    ///
    /// # Errors
    ///
    /// When the store cannot be read or written, or the user changed too often while it was
    /// written. The flag MAY have been written when the admins' item's write fails.
    fn set_admin(&mut self, id: &UserId, admin: bool) -> Result<Option<User>, Self::Error>;

    /// The ids the admins' items name (`ADMINS`, `USER#<uuid>`), read with one `Query` of
    /// `pk = ADMINS`, every page, in no promised order (D147, 3). **It reads no user**: an id
    /// MAY name a user that is no longer stored, or whose flag a call cut off has not yet
    /// cleared, and the reader decides what to do with each.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or an item cannot be read as an admins' item.
    fn admins(&self) -> Result<Vec<UserId>, Self::Error>;

    /// Puts the users' item for the user `id`, `USERS`, `USER#<uuid>`, which holds the user's id
    /// and nothing else (E0.12-T02-S05, D252): **one write, with no condition**, so that putting
    /// it again changes nothing. It reads nothing, and does not check that the user is stored:
    /// `POST /login` calls it last, once the user and its identity are, on every login, so that
    /// the next login puts right one cut off before it.
    ///
    /// # Errors
    ///
    /// When the store cannot be written.
    fn list_user(&mut self, id: &UserId) -> Result<(), Self::Error>;

    /// The ids the users' items name (`USERS`, `USER#<uuid>`), read with one `Query` of
    /// `pk = USERS`, every page, in no promised order (E0.12-T02-S05, D252). **It reads no user**:
    /// an id MAY name a user that is no longer stored, and the reader decides what to do with it.
    /// A user who has not signed in since v0.12 has no such item, and is not named.
    ///
    /// # Errors
    ///
    /// When the store cannot be read, or an item cannot be read as a users' item.
    fn users(&self) -> Result<Vec<UserId>, Self::Error>;
}
