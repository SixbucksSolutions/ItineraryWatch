//! An in-memory [`AccountStore`], for tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use watch::EmailAddress;

use crate::{AccountStore, Identity, MadeUser, TimeZone, User, UserId};

/// An in-memory store with the table's behaviour: a user is made with its identity written last,
/// an identity that has a user is not made again, a write to a user that is not stored writes
/// nothing, and an admin's flag is written before their admins' item, which every
/// [`AccountStore::set_admin`] puts or deletes; a users' item ([`AccountStore::list_user`]) is
/// one write with no condition.
///
/// [`MemoryAccountStore::cut_off_after`] makes it refuse every [`AccountStore`] write after a
/// given number, as if the API stopped there, so that a test can leave a user item with no
/// identity, as a call cut off between the two writes does, or an admin's flag with no admins'
/// item; [`MemoryAccountStore::reconnect`]
/// lets writes through again. [`MemoryAccountStore::remove_user`] deletes a user item behind
/// the store's back, as one deleted by hand would be, so that a test can leave an identity
/// pointing at a missing user, which [`AccountStore::user_for_identity`] answers with
/// [`MemoryAccountError::MissingUser`], as the table's store does. Its `Debug` holds no address
/// and no provider's id.
#[derive(Clone, Debug, Default)]
pub struct MemoryAccountStore {
    users: BTreeMap<UserId, User>,
    identities: BTreeMap<Identity, UserId>,
    admins: BTreeSet<UserId>,
    listed: BTreeSet<UserId>,
    allowed: Option<usize>,
}

/// Why a [`MemoryAccountStore`] refused a read or a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryAccountError {
    /// The store was cut off with [`MemoryAccountStore::cut_off_after`], and stored nothing.
    CutOff,
    /// An identity points at a user that is not stored, which the trait makes an error (D108).
    MissingUser,
}

impl fmt::Display for MemoryAccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::CutOff => "The store is cut off, and stored nothing",
            Self::MissingUser => "An identity points at a user that is not stored",
        })
    }
}

impl std::error::Error for MemoryAccountError {}

impl MemoryAccountStore {
    /// An empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets `writes` more [`AccountStore`] writes through (each of a user item, an identity item
    /// an admins' item, put or deleted, and a users' item put is one), then refuses every one with
    /// [`MemoryAccountError::CutOff`], storing nothing, until [`MemoryAccountStore::reconnect`].
    pub fn cut_off_after(&mut self, writes: usize) {
        self.allowed = Some(writes);
    }

    /// Lets every write through again.
    pub fn reconnect(&mut self) {
        self.allowed = None;
    }

    /// The id of every user item stored, with or without an identity, in order, for a test to look
    /// at.
    #[must_use]
    pub fn user_ids(&self) -> Vec<UserId> {
        self.users.keys().copied().collect()
    }

    /// Deletes the user item `id` and nothing else, as a user item deleted by hand would be,
    /// leaving any identity that points at it pointing at a missing user, for a test. It is not
    /// an [`AccountStore`] write, so a cut-off store still lets it through.
    pub fn remove_user(&mut self, id: &UserId) {
        self.users.remove(id);
    }

    /// Puts or deletes the admins' item for `id` behind the store's back, as one put or deleted
    /// by hand would be, for a test. It is not an [`AccountStore`] write, so a cut-off store still
    /// lets it through.
    pub fn mark_admin_by_hand(&mut self, id: UserId, admin: bool) {
        if admin {
            self.admins.insert(id);
        } else {
            self.admins.remove(&id);
        }
    }

    /// How many identity items are stored.
    #[must_use]
    pub fn identity_count(&self) -> usize {
        self.identities.len()
    }

    /// Takes one write from the allowance, or refuses it when the store is cut off.
    fn admit(&mut self) -> Result<(), MemoryAccountError> {
        match &mut self.allowed {
            Some(0) => Err(MemoryAccountError::CutOff),
            Some(left) => {
                *left -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Puts `changed` over the stored user `id`, when one is stored and differs from it: that
    /// user as stored.
    fn change(
        &mut self,
        id: &UserId,
        change: impl FnOnce(&User) -> User,
    ) -> Result<Option<User>, MemoryAccountError> {
        let Some(stored) = self.users.get(id) else {
            return Ok(None);
        };
        let changed = change(stored);
        if &changed == stored {
            return Ok(Some(changed));
        }
        self.admit()?;
        self.users.insert(*id, changed.clone());
        Ok(Some(changed))
    }
}

impl AccountStore for MemoryAccountStore {
    type Error = MemoryAccountError;

    fn user_for_identity(&self, identity: &Identity) -> Result<Option<User>, Self::Error> {
        match self.identities.get(identity) {
            None => Ok(None),
            Some(id) => self
                .users
                .get(id)
                .cloned()
                .map(Some)
                .ok_or(MemoryAccountError::MissingUser),
        }
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, Self::Error> {
        Ok(self.users.get(id).cloned())
    }

    fn make_user(
        &mut self,
        identity: &Identity,
        email: &EmailAddress,
    ) -> Result<MadeUser, Self::Error> {
        if let Some(existing) = self.identities.get(identity) {
            return Ok(MadeUser::Existing(*existing));
        }
        let user = User::new(UserId::random(), email.clone(), None);
        // The user first, the identity last: the identity is the commit point.
        self.admit()?;
        self.users.insert(*user.id(), user.clone());
        self.admit()?;
        self.identities.insert(identity.clone(), *user.id());
        Ok(MadeUser::Made(user))
    }

    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &EmailAddress,
    ) -> Result<Option<User>, Self::Error> {
        self.change(id, |user| user.with_email(email.clone()))
    }

    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, Self::Error> {
        self.change(id, |user| user.with_time_zone(time_zone.cloned()))
    }

    fn set_admin(&mut self, id: &UserId, admin: bool) -> Result<Option<User>, Self::Error> {
        // The flag first, then the admins' item on every call, as the trait orders them.
        let Some(user) = self.change(id, |user| user.with_admin(admin))? else {
            return Ok(None);
        };
        self.admit()?;
        self.mark_admin_by_hand(*id, admin);
        Ok(Some(user))
    }

    fn admins(&self) -> Result<Vec<UserId>, Self::Error> {
        Ok(self.admins.iter().copied().collect())
    }

    fn list_user(&mut self, id: &UserId) -> Result<(), Self::Error> {
        // One write, with no condition, as the table's `PutItem` is.
        self.admit()?;
        self.listed.insert(*id);
        Ok(())
    }

    fn users(&self) -> Result<Vec<UserId>, Self::Error> {
        Ok(self.listed.iter().copied().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(text: &str) -> EmailAddress {
        EmailAddress::new(text).expect("A real address")
    }

    fn clerk(text: &str) -> Identity {
        Identity::clerk(text).expect("An identity")
    }

    fn zone(name: &str) -> TimeZone {
        TimeZone::new(name).expect("A zone")
    }

    fn made(result: MadeUser) -> User {
        match result {
            MadeUser::Made(user) => user,
            MadeUser::Existing(_) => panic!("A user was made"),
        }
    }

    #[test]
    fn a_user_is_made_with_the_address_and_no_time_zone_and_is_found_both_ways() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        assert_eq!(store.user_for_identity(&identity), Ok(None));
        let user = made(
            store
                .make_user(&identity, &email("one@example.com"))
                .expect("Made"),
        );
        assert_eq!(user.email().expose(), "one@example.com");
        assert_eq!(user.time_zone(), None);
        assert_eq!(store.user_for_identity(&identity), Ok(Some(user.clone())));
        assert_eq!(store.user(user.id()), Ok(Some(user.clone())));
        assert_eq!(store.user_ids(), [*user.id()]);
        assert_eq!(store.identity_count(), 1);
        assert_eq!(store.user(&UserId::random()), Ok(None));
    }

    #[test]
    fn an_identity_with_a_user_is_not_made_a_second_one_and_the_existing_id_is_given() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        let user = made(
            store
                .make_user(&identity, &email("one@example.com"))
                .expect("Made"),
        );
        assert_eq!(
            store.make_user(&identity, &email("other@example.com")),
            Ok(MadeUser::Existing(*user.id()))
        );
        assert_eq!(store.user_ids().len(), 1);
        assert_eq!(
            store
                .user(user.id())
                .expect("Read")
                .expect("A user")
                .email()
                .expose(),
            "one@example.com",
            "The address is refreshed by refresh_email only"
        );
        // Another identity is another user.
        let second = made(
            store
                .make_user(&clerk("user_2exampletwo"), &email("two@example.com"))
                .expect("Made"),
        );
        assert_ne!(second.id(), user.id());
        assert_eq!(store.identity_count(), 2);
    }

    #[test]
    fn a_user_made_with_the_cut_off_after_its_own_item_has_no_identity_and_is_never_found_by_it() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        store.cut_off_after(1);
        assert_eq!(
            store.make_user(&identity, &email("one@example.com")),
            Err(MemoryAccountError::CutOff)
        );
        // The user item was written, and the identity, the commit point, was not.
        assert_eq!(store.user_ids().len(), 1);
        assert_eq!(store.identity_count(), 0);
        assert_eq!(store.user_for_identity(&identity), Ok(None));

        // A cut-off before either write writes nothing.
        let mut store = MemoryAccountStore::new();
        store.cut_off_after(0);
        assert_eq!(
            store.make_user(&identity, &email("one@example.com")),
            Err(MemoryAccountError::CutOff)
        );
        assert_eq!(store.user_ids(), Vec::new());
    }

    #[test]
    fn after_a_cut_off_the_next_call_makes_one_user_the_identity_reaches() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        store.cut_off_after(1);
        store
            .make_user(&identity, &email("one@example.com"))
            .expect_err("Cut off");
        let orphan = store.user_ids()[0];
        store.reconnect();
        let user = made(
            store
                .make_user(&identity, &email("one@example.com"))
                .expect("Made"),
        );
        assert_ne!(user.id(), &orphan, "The next call made its own user");
        assert_eq!(store.user_for_identity(&identity), Ok(Some(user.clone())));
        assert_eq!(store.user_ids().len(), 2, "The orphan is left, unreached");
        assert_eq!(
            store.make_user(&identity, &email("one@example.com")),
            Ok(MadeUser::Existing(*user.id()))
        );
    }

    #[test]
    fn the_address_is_refreshed_and_an_unchanged_one_writes_nothing() {
        let mut store = MemoryAccountStore::new();
        let user = made(
            store
                .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
                .expect("Made"),
        );
        store.cut_off_after(0);
        // The same address is no write, so a cut-off store still answers.
        let same = store
            .refresh_email(user.id(), &email("one@example.com"))
            .expect("No write")
            .expect("A user");
        assert_eq!(same, user);
        assert_eq!(
            store.refresh_email(user.id(), &email("two@example.com")),
            Err(MemoryAccountError::CutOff)
        );
        store.reconnect();
        let moved = store
            .refresh_email(user.id(), &email("two@example.com"))
            .expect("Written")
            .expect("A user");
        assert_eq!(moved.email().expose(), "two@example.com");
        assert_eq!(store.user(user.id()), Ok(Some(moved)));
        assert_eq!(
            store.refresh_email(&UserId::random(), &email("two@example.com")),
            Ok(None),
            "No user is made by a refresh"
        );
        assert_eq!(store.user_ids().len(), 1);
    }

    #[test]
    fn a_time_zone_is_set_replaced_and_cleared_and_the_address_is_kept() {
        let mut store = MemoryAccountStore::new();
        let user = made(
            store
                .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
                .expect("Made"),
        );
        let lisbon = zone("Europe/Lisbon");
        let set = store
            .set_time_zone(user.id(), Some(&lisbon))
            .expect("Set")
            .expect("A user");
        assert_eq!(set.time_zone(), Some(&lisbon));
        assert_eq!(set.email().expose(), "one@example.com");
        let tokyo = zone("Asia/Tokyo");
        let replaced = store
            .set_time_zone(user.id(), Some(&tokyo))
            .expect("Set")
            .expect("A user");
        assert_eq!(replaced.time_zone(), Some(&tokyo));
        let cleared = store
            .set_time_zone(user.id(), None)
            .expect("Cleared")
            .expect("A user");
        assert_eq!(cleared, user);
        assert_eq!(
            store.set_time_zone(&UserId::random(), Some(&tokyo)),
            Ok(None),
            "No user is made by a time zone"
        );
        assert_eq!(store.user_ids().len(), 1);
    }

    #[test]
    fn a_user_made_an_admin_and_then_not_is_flagged_and_listed_then_neither() {
        let mut store = MemoryAccountStore::new();
        let user = made(
            store
                .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
                .expect("Made"),
        );
        assert_eq!(store.admins(), Ok(Vec::new()));
        let admin = store
            .set_admin(user.id(), true)
            .expect("Set")
            .expect("A user");
        assert!(admin.is_admin());
        assert_eq!(store.user(user.id()), Ok(Some(admin.clone())));
        assert_eq!(store.admins(), Ok(vec![*user.id()]));
        // Again: the flag is unchanged, and the admins' item is put again, a write.
        store.cut_off_after(1);
        assert_eq!(store.set_admin(user.id(), true), Ok(Some(admin.clone())));
        assert_eq!(
            store.set_admin(user.id(), true),
            Err(MemoryAccountError::CutOff)
        );
        store.reconnect();
        let cleared = store
            .set_admin(user.id(), false)
            .expect("Cleared")
            .expect("A user");
        assert_eq!(cleared, user);
        assert_eq!(store.user(user.id()), Ok(Some(user.clone())));
        assert_eq!(store.admins(), Ok(Vec::new()));
        // Clearing again deletes an item that is not stored, which is no error.
        assert_eq!(store.set_admin(user.id(), false), Ok(Some(user)));
        assert_eq!(store.admins(), Ok(Vec::new()));
    }

    #[test]
    fn a_user_that_is_not_stored_is_marked_nothing() {
        let mut store = MemoryAccountStore::new();
        let nobody = UserId::random();
        assert_eq!(store.set_admin(&nobody, true), Ok(None));
        assert_eq!(store.admins(), Ok(Vec::new()));
        assert_eq!(store.user_ids(), Vec::new());
    }

    #[test]
    fn more_than_one_admin_is_listed_and_the_others_are_not() {
        let mut store = MemoryAccountStore::new();
        let mut ids = Vec::new();
        for (subject, address, admin) in [
            ("user_2exampleone", "one@example.com", true),
            ("user_2exampletwo", "two@example.com", false),
            ("user_2examplethree", "three@example.com", true),
        ] {
            let user = made(
                store
                    .make_user(&clerk(subject), &email(address))
                    .expect("Made"),
            );
            store.set_admin(user.id(), admin).expect("Set");
            if admin {
                ids.push(*user.id());
            }
        }
        let mut admins = store.admins().expect("Read");
        admins.sort_unstable();
        ids.sort_unstable();
        assert_eq!(admins, ids);
    }

    #[test]
    fn a_call_cut_off_between_the_flag_and_the_admins_item_is_put_right_by_the_next() {
        let mut store = MemoryAccountStore::new();
        let user = made(
            store
                .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
                .expect("Made"),
        );
        // Made an admin, cut off after the flag: flagged, not yet listed.
        store.cut_off_after(1);
        assert_eq!(
            store.set_admin(user.id(), true),
            Err(MemoryAccountError::CutOff)
        );
        assert!(
            store
                .user(user.id())
                .expect("Read")
                .expect("A user")
                .is_admin()
        );
        assert_eq!(store.admins(), Ok(Vec::new()));
        store.reconnect();
        // The next call finds the flag already set, and still puts the admins' item.
        store.set_admin(user.id(), true).expect("Set");
        assert_eq!(store.admins(), Ok(vec![*user.id()]));

        // No longer an admin, cut off after the flag: cleared, still listed.
        store.cut_off_after(1);
        assert_eq!(
            store.set_admin(user.id(), false),
            Err(MemoryAccountError::CutOff)
        );
        assert!(
            !store
                .user(user.id())
                .expect("Read")
                .expect("A user")
                .is_admin()
        );
        assert_eq!(store.admins(), Ok(vec![*user.id()]));
        store.reconnect();
        store.set_admin(user.id(), false).expect("Cleared");
        assert_eq!(store.admins(), Ok(Vec::new()));

        // An admins' item put by hand for a user who is not one is deleted by their next call.
        store.mark_admin_by_hand(*user.id(), true);
        store.set_admin(user.id(), false).expect("Cleared");
        assert_eq!(store.admins(), Ok(Vec::new()));
    }

    #[test]
    fn the_flag_survives_the_other_writes() {
        let mut store = MemoryAccountStore::new();
        let user = made(
            store
                .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
                .expect("Made"),
        );
        store.set_admin(user.id(), true).expect("Set");
        let moved = store
            .refresh_email(user.id(), &email("two@example.com"))
            .expect("Written")
            .expect("A user");
        assert!(moved.is_admin());
        let zoned = store
            .set_time_zone(user.id(), Some(&zone("Asia/Tokyo")))
            .expect("Set")
            .expect("A user");
        assert!(zoned.is_admin());
        assert_eq!(store.admins(), Ok(vec![*user.id()]));
    }

    #[test]
    fn an_identity_pointing_at_a_missing_user_is_an_error_not_no_user() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        let user = made(
            store
                .make_user(&identity, &email("one@example.com"))
                .expect("Made"),
        );
        store.remove_user(user.id());
        assert_eq!(
            store.user_for_identity(&identity),
            Err(MemoryAccountError::MissingUser)
        );
        assert_eq!(
            store.user_for_identity(&clerk("user_2exampletwo")),
            Ok(None)
        );
        let error = MemoryAccountError::MissingUser;
        let text = format!("{store:?} {error} {error:?}");
        assert!(!text.contains("example.com"), "{text}");
        assert!(!text.contains("2example"), "{text}");
    }

    #[test]
    fn neither_the_store_nor_its_errors_show_an_address_or_a_provider_id() {
        let mut store = MemoryAccountStore::new();
        let identity = clerk("user_2exampleone");
        store
            .make_user(&identity, &email("one@example.com"))
            .expect("Made");
        store.cut_off_after(0);
        let error = store
            .make_user(&clerk("user_2exampletwo"), &email("two@example.com"))
            .expect_err("Cut off");
        let text = format!("{store:?} {error} {error:?}");
        assert!(!text.contains("example.com"), "{text}");
        assert!(!text.contains("2example"), "{text}");
    }

    #[test]
    fn a_users_item_is_put_once_whatever_the_calls_and_is_one_write() {
        let mut store = MemoryAccountStore::new();
        assert_eq!(store.users(), Ok(Vec::new()));
        let one = UserId::random();
        let two = UserId::random();
        store.list_user(&one).expect("Put");
        store.list_user(&one).expect("Put again");
        store.list_user(&two).expect("Put");
        let mut listed = store.users().expect("Read");
        listed.sort_unstable();
        let mut wanted = vec![one, two];
        wanted.sort_unstable();
        assert_eq!(listed, wanted);
        // It reads no user: neither id has a user item.
        assert_eq!(store.user_ids(), Vec::<UserId>::new());
        // One write: a store with one write left puts it, and then refuses the next.
        let three = UserId::random();
        store.cut_off_after(1);
        store.list_user(&three).expect("The one write left");
        assert_eq!(
            store.list_user(&UserId::random()),
            Err(MemoryAccountError::CutOff)
        );
        assert_eq!(store.users().expect("Read").len(), 3);
    }
}
