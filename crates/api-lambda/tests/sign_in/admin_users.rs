//! The list of users (E0.12-T02-S05; D212, D252): the users' item, `USERS`, `USER#<uuid>`, that
//! `POST /login` puts last on every login, and `GET /admin/users`, the users who are not admins,
//! for an admin alone.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every login puts the user's users' item**, the first and every later one, so that putting
//!   it again changes nothing and a login cut off before it is put right by the next.
//! - **A user from before v0.12 is not listed until they sign in**: no scan is made.
//! - **`GET /admin/users` answers `{"users": [{"id", "email"}]}`**, the users who are not admins,
//!   sorted by address then id, each address from the user's own item; a listed user whose item is
//!   missing is left out, and an unreadable one is a 500. **Its answer holds no address but the
//!   listed users'.**
//! - **To anyone but an admin it is the one 404**, as every admin route is (`admin_routes.rs`
//!   holds the matrix of callers and methods).

use account::{AccountStore, Identity, MadeUser, MemoryAccountStore, TimeZone, User, UserId};
use serde_json::{Value, json};
use watch::EmailAddress;

use crate::admin_routes_support::{admin, non_admins};
use crate::common::{ALICE_EMAIL, BOB_EMAIL, BOB_SUBJECT, Harness, Token};

/// The users' ids `AccountStore::users` names, sorted, as its order is not promised.
fn listed(store: &impl AccountStore) -> Vec<UserId> {
    let mut ids = store.users().unwrap_or_else(|_| panic!("The store reads"));
    ids.sort_unstable();
    ids
}

/// A token for a user with `subject` and `email`, who is not an admin.
fn user(subject: &str, email: &str) -> Token {
    Token::for_user(subject, Some(email))
}

#[test]
fn every_login_puts_the_users_item_once_whatever_the_logins() {
    let mut harness = Harness::new();
    assert_eq!(listed(&harness.store), Vec::new());
    let alice = harness.login_as(&admin());
    let bob = harness.login_as(&Token::bob());
    // Again: the same items, one a user.
    assert_eq!(harness.login_as(&Token::bob()), bob);
    assert_eq!(harness.login_as(&admin()), alice);
    let mut wanted = vec![alice, bob];
    wanted.sort_unstable();
    // An admin is listed too: the list is every user who signed in, and the route leaves admins
    // out.
    assert_eq!(listed(&harness.store), wanted);
}

#[test]
fn a_login_cut_off_before_the_users_item_is_put_right_by_the_next() {
    let mut harness = Harness::new();
    // A first login writes the user, the identity and the admins' item's delete, then the users'
    // item: cut off after three writes, the users' item is not put.
    harness.store.cut_off_after(3);
    let reply = harness.login(&Token::bob());
    assert_eq!(reply.status(), 500, "{}", reply.body());
    assert_eq!(harness.store.user_ids().len(), 1, "The user was made");
    assert_eq!(listed(&harness.store), Vec::new());

    harness.store.reconnect();
    let bob = harness.login_as(&Token::bob());
    assert_eq!(listed(&harness.store), vec![bob]);
}

#[test]
fn a_user_from_before_v0_12_is_listed_only_after_their_next_login() {
    let mut harness = Harness::new();
    // A user made before v0.12: their items, and no users' item.
    let identity = Identity::clerk(BOB_SUBJECT).expect("An identity");
    let MadeUser::Made(made) = harness
        .store
        .make_user(
            &identity,
            &EmailAddress::new(BOB_EMAIL).expect("An address"),
        )
        .expect("Made")
    else {
        panic!("A user was made");
    };
    harness.login_as(&admin());
    let before = harness.admin_get("/admin/users");
    assert_eq!(before.json(), json!({ "users": [] }));

    assert_eq!(harness.login_as(&Token::bob()), *made.id());
    let after = harness.admin_get("/admin/users");
    assert_eq!(
        after.json(),
        json!({ "users": [{ "id": made.id().to_string(), "email": BOB_EMAIL }] })
    );
}

#[test]
fn an_admin_gets_the_users_who_are_not_admins_sorted_by_address_with_no_other_address() {
    let mut harness = Harness::new();
    // The ids are random, so the address decides the order, never the id.
    let mut wanted: Vec<(String, UserId)> = Vec::new();
    for (subject, email) in [
        ("user_test21", "zed@example.com"),
        ("user_test22", "amy@example.com"),
        ("user_test23", "mia@example.com"),
    ] {
        let id = harness.login_as(&user(subject, email));
        wanted.push((email.to_owned(), id));
    }
    wanted.sort();
    // Two admins: Alice, who asks, and another, neither of whom is listed.
    harness.login_as(&admin());
    let other_admin = Token::bob().with("admin", json!(true));
    harness.login_as(&other_admin);

    let reply = harness.admin_get("/admin/users");

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    let expected: Vec<Value> = wanted
        .iter()
        .map(|(email, id)| json!({ "id": id.to_string(), "email": email }))
        .collect();
    assert_eq!(reply.json(), json!({ "users": expected }));
    // No address but the listed users': neither admin's.
    for address in [ALICE_EMAIL, BOB_EMAIL] {
        assert!(!reply.body().contains(address), "{address}");
    }
    assert_eq!(reply.body().matches('@').count(), 3);
}

#[test]
fn a_listed_user_whose_item_is_missing_is_left_out() {
    let mut harness = Harness::new();
    harness.login_as(&admin());
    let bob = harness.login_as(&Token::bob());
    let carol = harness.login_as(&user("user_test24", "carol@example.com"));
    harness.store.remove_user(&bob);

    let reply = harness.admin_get("/admin/users");

    assert_eq!(
        reply.json(),
        json!({ "users": [{ "id": carol.to_string(), "email": "carol@example.com" }] })
    );
}

#[test]
fn two_users_of_one_address_are_sorted_by_id() {
    let mut harness = Harness::new();
    harness.login_as(&admin());
    let one = harness.login_as(&user("user_test25", "same@example.com"));
    let two = harness.login_as(&user("user_test26", "same@example.com"));
    let mut ids = [one, two];
    ids.sort_unstable();

    let reply = harness.admin_get("/admin/users");

    let answered: Vec<&str> = reply.json()["users"]
        .as_array()
        .expect("A list")
        .iter()
        .map(|user| user["id"].as_str().expect("An id"))
        .map(|id| if id == one.to_string() { "one" } else { "two" })
        .collect();
    let sorted: Vec<&str> = ids
        .iter()
        .map(|id| if *id == one { "one" } else { "two" })
        .collect();
    assert_eq!(answered, sorted);
}

#[test]
fn many_users_are_each_read_and_listed() {
    let mut harness = Harness::new();
    harness.login_as(&admin());
    // More users than are read at once (8), so that the concurrent reads are all made.
    let mut wanted = Vec::new();
    for number in 0..20 {
        let email = format!("user{number:02}@example.com");
        let id = harness.login_as(&user(&format!("user_test{}", 30 + number), &email));
        wanted.push(json!({ "id": id.to_string(), "email": email }));
    }

    let reply = harness.admin_get("/admin/users");

    assert_eq!(reply.json(), json!({ "users": wanted }));
}

#[test]
fn a_caller_who_is_not_an_admin_gets_the_one_404_and_no_address() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness.login_as(&Token::bob());
    for (who, authorization) in non_admins() {
        let unknown = harness.call_as("GET", "/nowhere", authorization.as_deref(), None);
        let reply = harness.call_as("GET", "/admin/users", authorization.as_deref(), None);
        assert_eq!(reply.0, unknown.0, "{who}");
        assert!(!reply.body().contains('@'), "{who}");
    }
}

/// An error a user read gives in [`OneUnreadable`].
#[derive(Debug)]
struct Unreadable;

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("A user item could not be read")
    }
}

impl std::error::Error for Unreadable {}

/// A memory store whose read of one user's item fails.
struct OneUnreadable {
    inner: MemoryAccountStore,
    unreadable: Option<UserId>,
}

impl AccountStore for OneUnreadable {
    type Error = Unreadable;

    fn user_for_identity(&self, identity: &Identity) -> Result<Option<User>, Unreadable> {
        self.inner
            .user_for_identity(identity)
            .map_err(|_| Unreadable)
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, Unreadable> {
        if self.unreadable == Some(*id) {
            return Err(Unreadable);
        }
        self.inner.user(id).map_err(|_| Unreadable)
    }

    fn make_user(
        &mut self,
        identity: &Identity,
        email: &EmailAddress,
    ) -> Result<MadeUser, Unreadable> {
        self.inner
            .make_user(identity, email)
            .map_err(|_| Unreadable)
    }

    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &EmailAddress,
    ) -> Result<Option<User>, Unreadable> {
        self.inner.refresh_email(id, email).map_err(|_| Unreadable)
    }

    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&TimeZone>,
    ) -> Result<Option<User>, Unreadable> {
        self.inner
            .set_time_zone(id, time_zone)
            .map_err(|_| Unreadable)
    }

    fn set_admin(&mut self, id: &UserId, admin: bool) -> Result<Option<User>, Unreadable> {
        self.inner.set_admin(id, admin).map_err(|_| Unreadable)
    }

    fn admins(&self) -> Result<Vec<UserId>, Unreadable> {
        self.inner.admins().map_err(|_| Unreadable)
    }

    fn list_user(&mut self, id: &UserId) -> Result<(), Unreadable> {
        self.inner.list_user(id).map_err(|_| Unreadable)
    }

    fn users(&self) -> Result<Vec<UserId>, Unreadable> {
        self.inner.users().map_err(|_| Unreadable)
    }
}

#[test]
fn a_user_item_that_cannot_be_read_is_a_500_with_no_detail() {
    let mut harness = Harness::with_store(OneUnreadable {
        inner: MemoryAccountStore::new(),
        unreadable: None,
    });
    harness.login_as(&admin());
    let bob = harness.login_as(&Token::bob());
    harness.login_as(&user("user_test27", "carol@example.com"));
    harness.store.unreadable = Some(bob);

    let reply = harness.get("/admin/users", Some(&admin()));

    reply.assert_error(500, "internal_error");
    assert!(!reply.body().contains('@'));
}
