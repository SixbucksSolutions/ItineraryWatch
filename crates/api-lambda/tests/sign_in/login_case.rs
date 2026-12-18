//! The address is lower-cased where it enters (E0.10-T01-S04, D164, D200): `POST /login` lower-cases
//! the token's `email` claim with Unicode `str::to_lowercase` right after reading it, before it is
//! compared with the stored address and before any write. A new user is stored with the lower-case
//! address, a stored address that is already the lower-case form is not written, and a stored
//! address with a capital is rewritten by the existing refresh at that user's next login, whatever
//! the case of the claim. The admin flag follows the token throughout.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! A [`CountingStore`] counts the calls that write an address, so that "no write" is asserted on
//! the call and not only on the stored value, which an in-memory store leaves unchanged when a
//! write puts back what it holds.

use account::{
    AccountStore, Identity, MadeUser, MemoryAccountError, MemoryAccountStore, User, UserId,
};
use watch::EmailAddress;

use crate::common::{ALICE_EMAIL, ALICE_SUBJECT, Harness, Token, assert_nothing_stored, caller_of};

/// A claim with capitals, and the lower-case address it MUST be stored as.
const CASES: [(&str, &str); 4] = [
    ("Alice@Example.com", "alice@example.com"),
    ("ALICE@EXAMPLE.COM", "alice@example.com"),
    ("alice@Example.com", "alice@example.com"),
    // Unicode, as the setup command's Python `str.lower()` agrees on it (D200, 2).
    ("\u{c9}LISE@Example.com", "\u{e9}lise@example.com"),
];

/// A memory store that counts the calls that write an address, for a test to look at.
struct CountingStore {
    inner: MemoryAccountStore,
    refreshes: usize,
    makes: usize,
    /// Whether the identity read finds no user, as one made by another login a moment later does:
    /// `make_user` then answers [`MadeUser::Existing`], as the table's store does.
    blind: bool,
}

impl CountingStore {
    /// A store holding what `inner` holds, with no call counted yet.
    const fn new(inner: MemoryAccountStore) -> Self {
        Self {
            inner,
            refreshes: 0,
            makes: 0,
            blind: false,
        }
    }
}

impl AccountStore for CountingStore {
    type Error = MemoryAccountError;

    fn user_for_identity(&self, identity: &Identity) -> Result<Option<User>, Self::Error> {
        if self.blind {
            return Ok(None);
        }
        self.inner.user_for_identity(identity)
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, Self::Error> {
        self.inner.user(id)
    }

    fn make_user(
        &mut self,
        identity: &Identity,
        email: &EmailAddress,
    ) -> Result<MadeUser, Self::Error> {
        self.makes += 1;
        self.inner.make_user(identity, email)
    }

    fn refresh_email(
        &mut self,
        id: &UserId,
        email: &EmailAddress,
    ) -> Result<Option<User>, Self::Error> {
        self.refreshes += 1;
        self.inner.refresh_email(id, email)
    }

    fn set_time_zone(
        &mut self,
        id: &UserId,
        time_zone: Option<&account::TimeZone>,
    ) -> Result<Option<User>, Self::Error> {
        self.inner.set_time_zone(id, time_zone)
    }

    fn set_admin(&mut self, id: &UserId, admin: bool) -> Result<Option<User>, Self::Error> {
        self.inner.set_admin(id, admin)
    }

    fn admins(&self) -> Result<Vec<UserId>, Self::Error> {
        self.inner.admins()
    }

    fn list_user(&mut self, id: &UserId) -> Result<(), Self::Error> {
        self.inner.list_user(id)
    }

    fn users(&self) -> Result<Vec<UserId>, Self::Error> {
        self.inner.users()
    }
}

fn identity() -> Identity {
    Identity::clerk(ALICE_SUBJECT).expect("A subject")
}

/// A harness whose store already holds Alice's user with `stored` as its address, and that user's
/// id, as it was left by an earlier login.
fn harness_holding(stored: &str) -> (Harness<CountingStore>, UserId) {
    let mut inner = MemoryAccountStore::new();
    let made = inner
        .make_user(&identity(), &EmailAddress::new(stored).expect("An address"))
        .expect("The store writes");
    let MadeUser::Made(user) = made else {
        panic!("A user was made");
    };
    (Harness::with_store(CountingStore::new(inner)), *user.id())
}

/// The address the store holds for `id`.
fn stored_address(harness: &Harness<CountingStore>, id: &UserId) -> String {
    harness
        .store
        .user(id)
        .expect("The store reads")
        .expect("The user is stored")
        .email()
        .expose()
        .to_owned()
}

/// Alice's token, whose `email` claim is `claim`, and whose `admin` claim is JSON `true` for an
/// admin.
fn alice_claiming(claim: &str, admin: bool) -> Token {
    let token = Token::for_user(ALICE_SUBJECT, Some(claim));
    if admin {
        token.with("admin", serde_json::json!(true))
    } else {
        token
    }
}

#[test]
fn a_mixed_case_claim_is_stored_lower_case_on_a_first_login() {
    for (claim, lower) in CASES {
        for admin in [false, true] {
            let mut harness = Harness::with_store(CountingStore::new(MemoryAccountStore::new()));

            let reply = harness.login(&alice_claiming(claim, admin));

            assert_eq!(reply.status(), 200, "{claim} was refused");
            assert_eq!(reply.json()["email"], lower, "{claim} was answered as is");
            assert_eq!(reply.json()["admin"], admin, "The flag, for {claim}");
            let id = reply.user_id();
            assert_eq!(
                stored_address(&harness, &id),
                lower,
                "{claim} was stored as is"
            );
            assert_eq!(harness.store.makes, 1);
            assert_eq!(harness.store.refreshes, 0, "A new user needs no refresh");
            assert_eq!(
                harness
                    .store
                    .admins()
                    .expect("The store reads")
                    .contains(&id),
                admin,
                "The admins' item, for {claim}"
            );
        }
    }
}

#[test]
fn a_lower_case_stored_address_with_a_lower_case_claim_is_not_written() {
    for admin in [false, true] {
        let (mut harness, id) = harness_holding(ALICE_EMAIL);

        let reply = harness.login(&alice_claiming(ALICE_EMAIL, admin));

        assert_eq!(reply.status(), 200);
        assert_eq!(reply.user_id(), id);
        assert_eq!(reply.json()["email"], ALICE_EMAIL);
        assert_eq!(reply.json()["admin"], admin);
        assert_eq!(harness.store.refreshes, 0, "The address was written");
        assert_eq!(harness.store.makes, 0, "A user was made");
        assert_eq!(stored_address(&harness, &id), ALICE_EMAIL);
        assert_eq!(harness.store.inner.user_ids().len(), 1);
    }
}

#[test]
fn a_mixed_case_claim_for_a_stored_lower_case_address_is_not_written() {
    for (claim, lower) in CASES {
        for admin in [false, true] {
            let (mut harness, id) = harness_holding(lower);

            let reply = harness.login(&alice_claiming(claim, admin));

            assert_eq!(reply.status(), 200, "{claim} was refused");
            assert_eq!(reply.user_id(), id);
            assert_eq!(reply.json()["email"], lower);
            assert_eq!(reply.json()["admin"], admin);
            assert_eq!(
                harness.store.refreshes, 0,
                "{claim} wrote an address that was already right"
            );
            assert_eq!(harness.store.makes, 0, "{claim} made a user");
            assert_eq!(harness.store.inner.user_ids(), [id], "{claim} made a user");
            assert_eq!(stored_address(&harness, &id), lower);
        }
    }
}

#[test]
fn a_stored_mixed_case_address_is_rewritten_lower_case_even_when_the_claims_case_matches() {
    for (stored, lower) in CASES {
        // The claim as it was stored, and the claim already lower case.
        for claim in [stored, lower] {
            for admin in [false, true] {
                let (mut harness, id) = harness_holding(stored);

                let reply = harness.login(&alice_claiming(claim, admin));

                assert_eq!(reply.status(), 200, "{claim} was refused");
                assert_eq!(reply.user_id(), id);
                assert_eq!(reply.json()["email"], lower);
                assert_eq!(reply.json()["admin"], admin);
                assert_eq!(
                    harness.store.refreshes, 1,
                    "{stored} was not rewritten for {claim}"
                );
                assert_eq!(stored_address(&harness, &id), lower);
                assert_eq!(harness.store.inner.user_ids().len(), 1);

                // The next login finds it right and writes nothing.
                harness.login(&alice_claiming(claim, admin));
                assert_eq!(harness.store.refreshes, 1, "A second login wrote it again");
            }
        }
    }
}

#[test]
fn the_admin_flag_follows_the_token_on_each_login_of_a_rewritten_address() {
    let (mut harness, id) = harness_holding("Alice@Example.com");

    harness.login(&alice_claiming("Alice@Example.com", true));
    assert!(
        harness
            .store
            .admins()
            .expect("The store reads")
            .contains(&id)
    );

    harness.login(&alice_claiming("Alice@Example.com", false));
    assert!(
        !harness
            .store
            .admins()
            .expect("The store reads")
            .contains(&id)
    );
    assert!(
        !harness
            .store
            .user(&id)
            .expect("Reads")
            .expect("Stored")
            .is_admin()
    );
}

/// A claim that is an address as written, and whose lower-case form is not one: `\u{130}` is two
/// bytes and lower-cases to three, so the lower-case form of an address at the 254-byte limit is
/// over it.
fn address_too_long_once_lower_cased() -> String {
    let mut local = String::from("a");
    while "@example.com".len() + local.len() + 2 <= 254 {
        local.push('\u{130}');
    }
    // Pad with a one-byte letter to land on exactly 254 bytes.
    while local.len() + "@example.com".len() < 254 {
        local.push('a');
    }
    format!("{local}@example.com")
}

#[test]
fn a_claim_whose_lower_case_form_is_not_an_address_is_the_claims_absence() {
    let claim = address_too_long_once_lower_cased();
    let token = Token::for_user(ALICE_SUBJECT, Some(&claim));
    assert!(
        caller_of(&token).email().is_some(),
        "The claim MUST be an address as written, or this test proves nothing"
    );
    assert!(
        EmailAddress::new(claim.to_lowercase()).is_err(),
        "Its lower-case form MUST NOT be one"
    );

    // No user: 401, and nothing is stored.
    let mut harness = Harness::new();
    harness.login(&token).assert_error(401, "unauthorized");
    assert_nothing_stored(&harness.store);

    // A user: 401 as well, and its address is not changed.
    let (mut harness, id) = harness_holding("Alice@Example.com");
    harness.login(&token).assert_error(401, "unauthorized");
    assert_eq!(harness.store.refreshes, 0);
    assert_eq!(stored_address(&harness, &id), "Alice@Example.com");

    // And the same 401 as a token with no `email` claim.
    let absent = harness.login(&Token::for_user(ALICE_SUBJECT, None));
    let lowered = harness.login(&token);
    assert_eq!(lowered.status(), absent.status(), "The statuses differ");
    assert_eq!(
        lowered.header("cache-control"),
        absent.header("cache-control"),
        "The cache-control headers differ"
    );
    assert_eq!(lowered.body(), absent.body(), "The bodies differ");
}

#[test]
fn a_user_another_login_made_first_has_its_address_rewritten_lower_case() {
    for claim in ["Alice@Example.com", ALICE_EMAIL] {
        let (mut harness, id) = harness_holding("Alice@Example.com");
        harness.store.blind = true;

        let reply = harness.login(&alice_claiming(claim, false));

        assert_eq!(reply.status(), 200, "{claim} was refused");
        assert_eq!(reply.user_id(), id);
        assert_eq!(reply.json()["email"], ALICE_EMAIL);
        assert_eq!(harness.store.makes, 1, "The login did not try to make one");
        assert_eq!(harness.store.refreshes, 1, "The address was not written");
        assert_eq!(stored_address(&harness, &id), ALICE_EMAIL);
        assert_eq!(harness.store.inner.user_ids(), [id]);
    }
}
