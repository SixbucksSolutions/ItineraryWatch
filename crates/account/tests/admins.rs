//! The admin flag on a user and `AccountStore::admins` (E0.9-T01-S03), through the crate's public
//! API and `MemoryAccountStore`: a user item with no `admin` reads as not an admin, as every item
//! written before this story does; a store with no admin has an empty `admins()`; and no user the
//! store makes is an admin.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! The memory store has no way to make an admin on its own: the flag is written by the API's
//! `POST /login`, and its tests (`api-lambda`'s `sign_in::admin`) read `admins()` after it.

use account::{AccountStore, Identity, MadeUser, MemoryAccountStore, User, UserId};
use serde_json::json;
use watch::EmailAddress;

fn email(text: &str) -> EmailAddress {
    EmailAddress::new(text).expect("A real address")
}

fn clerk(text: &str) -> Identity {
    Identity::clerk(text).expect("An identity")
}

fn made(result: MadeUser) -> User {
    match result {
        MadeUser::Made(user) => user,
        MadeUser::Existing(_) => panic!("A user was made"),
    }
}

#[test]
fn an_empty_store_has_no_admins() {
    let store = MemoryAccountStore::new();

    assert_eq!(store.admins(), Ok(Vec::new()));
}

#[test]
fn a_store_whose_users_are_all_not_admins_has_no_admins() {
    let mut store = MemoryAccountStore::new();
    for (subject, address) in [
        ("user_2exampleone", "one@example.com"),
        ("user_2exampletwo", "two@example.com"),
        ("user_2examplethree", "three@example.com"),
    ] {
        store
            .make_user(&clerk(subject), &email(address))
            .expect("Made");
    }

    assert_eq!(store.user_ids().len(), 3);
    assert_eq!(store.admins(), Ok(Vec::new()));
}

#[test]
fn a_user_the_store_makes_is_not_an_admin() {
    let mut store = MemoryAccountStore::new();

    let user = made(
        store
            .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
            .expect("Made"),
    );

    assert!(!user.is_admin());
    let read = store
        .user(user.id())
        .expect("Read")
        .expect("The user is stored");
    assert!(!read.is_admin());
    let by_identity = store
        .user_for_identity(&clerk("user_2exampleone"))
        .expect("Read")
        .expect("The identity has a user");
    assert!(!by_identity.is_admin());
}

#[test]
fn a_user_item_written_without_admin_reads_as_not_an_admin() {
    let id = UserId::random();
    let without = json!({"id": id.to_string(), "email": "one@example.com", "timeZone": null});

    let user: User = serde_json::from_value(without).expect("A user item with no `admin` reads");

    assert!(!user.is_admin());
    assert_eq!(user.id(), &id);
}

#[test]
fn a_user_item_with_no_time_zone_and_no_admin_reads_as_not_an_admin() {
    let id = UserId::random();
    let bare = json!({"id": id.to_string(), "email": "one@example.com"});

    let user: User =
        serde_json::from_value(bare).expect("A user item with only its id and address reads");

    assert!(!user.is_admin());
}

#[test]
fn a_user_item_with_admin_false_reads_as_not_an_admin() {
    let id = UserId::random();
    let item =
        json!({"id": id.to_string(), "email": "one@example.com", "timeZone": null, "admin": false});

    let user: User = serde_json::from_value(item).expect("A user item with `admin` false reads");

    assert!(!user.is_admin());
}

#[test]
fn a_user_item_with_admin_true_reads_as_an_admin() {
    let id = UserId::random();
    let item =
        json!({"id": id.to_string(), "email": "one@example.com", "timeZone": null, "admin": true});

    let user: User = serde_json::from_value(item).expect("A user item with `admin` true reads");

    assert!(user.is_admin());
}

#[test]
fn with_admin_sets_and_clears_the_flag_and_keeps_every_other_field() {
    let mut store = MemoryAccountStore::new();
    let user = made(
        store
            .make_user(&clerk("user_2exampleone"), &email("one@example.com"))
            .expect("Made"),
    );

    let admin = user.with_admin(true);
    assert!(admin.is_admin());
    assert_eq!(admin.id(), user.id());
    assert_eq!(admin.email().expose(), "one@example.com");
    assert_eq!(admin.time_zone(), user.time_zone());
    assert_ne!(admin, user, "The flag is part of the user");

    let cleared = admin.with_admin(false);
    assert!(!cleared.is_admin());
    assert_eq!(cleared, user);
    assert!(
        !user.is_admin(),
        "A change makes another user and keeps the first"
    );
}

#[test]
fn a_flag_survives_a_change_of_address_or_time_zone() {
    let id = UserId::random();
    let user = User::new(id, email("one@example.com"), None).with_admin(true);

    let moved = user.with_email(email("two@example.com"));
    let zoned = user.with_time_zone(Some(account::TimeZone::new("Asia/Tokyo").expect("A zone")));

    assert!(moved.is_admin());
    assert!(zoned.is_admin());
}

#[test]
fn a_flag_written_and_read_back_is_the_flag_that_was_written() {
    let id = UserId::random();
    for admin in [true, false] {
        let user = User::new(id, email("one@example.com"), None).with_admin(admin);

        let json = serde_json::to_value(&user).expect("Written");
        let read: User = serde_json::from_value(json).expect("Read");

        assert_eq!(read.is_admin(), admin);
        assert_eq!(read, user);
    }
}

#[test]
fn a_flag_that_is_not_a_boolean_is_refused() {
    let id = UserId::random();
    for admin in [json!("true"), json!(1), json!([true])] {
        let item = json!({"id": id.to_string(), "email": "one@example.com", "timeZone": null, "admin": admin});

        assert!(
            serde_json::from_value::<User>(item).is_err(),
            "An `admin` of {admin} read as a user"
        );
    }
}
