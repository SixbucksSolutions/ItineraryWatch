//! The user and identity items (E0.7-T01-S02, D66, D104): a user made with its identity item as the
//! commit point, found by identity and by id, its address, time zone and admin flag written whole
//! on a condition, the admins' items (E0.9-T01-S03, D147) put and deleted with the flag, the
//! users' items (E0.12-T02-S05, D252) put with no condition and found with one `Query`, and no
//! item but the identity holding a provider's id, over the layout in `docs/history-table.md`.
//! Items are put behind the store's back where the layout is held to the document. The tests run
//! against `DynamoDB` Local, and skip without it.

use std::collections::HashMap;
use std::sync::Barrier;

use account::{AccountStore, Identity, MadeUser, TimeZone, User, UserId};
use aws_sdk_dynamodb::types::AttributeValue;
use watch::EmailAddress;

type Item = HashMap<String, AttributeValue>;

const CLERK_ONE: &str = "user_2exampleOneAbC123";
const CLERK_TWO: &str = "user_2exampleTwoXyZ789";

fn s(text: &str) -> AttributeValue {
    AttributeValue::S(text.to_owned())
}

fn identity(text: &str) -> Identity {
    Identity::clerk(text).expect("A Clerk-style id")
}

fn email(text: &str) -> EmailAddress {
    EmailAddress::new(text).expect("A real address")
}

fn zone(name: &str) -> TimeZone {
    TimeZone::new(name).expect("A real zone name")
}

fn made(result: MadeUser) -> User {
    match result {
        MadeUser::Made(user) => user,
        MadeUser::Existing(_) => panic!("A user was made"),
    }
}

fn user_pk(id: &UserId) -> String {
    format!("USER#{id}")
}

/// A user's item as the document lays it out.
fn user_item(id: &UserId, address: &str, zone: Option<&str>) -> Item {
    HashMap::from([
        ("pk".to_owned(), s(&user_pk(id))),
        ("sk".to_owned(), s("META")),
        ("id".to_owned(), s(&id.to_string())),
        ("email".to_owned(), s(address)),
        (
            "timeZone".to_owned(),
            zone.map_or(AttributeValue::Null(true), s),
        ),
    ])
}

/// An identity's item as the document lays it out.
fn identity_item(subject: &str, id: &UserId) -> Item {
    HashMap::from([
        ("pk".to_owned(), s(&format!("IDENTITY#clerk|{subject}"))),
        ("sk".to_owned(), s("META")),
        ("provider".to_owned(), s("clerk")),
        ("subject".to_owned(), s(subject)),
        ("userId".to_owned(), s(&id.to_string())),
    ])
}

/// The one item of the table under `pk`, `META`.
fn item_at(harness: &crate::common::Harness, table: &str, pk: &str) -> Item {
    let mut items: Vec<Item> = harness
        .scan(table)
        .into_iter()
        .filter(|item| item.get("pk") == Some(&s(pk)) && item.get("sk") == Some(&s("META")))
        .collect();
    assert_eq!(items.len(), 1, "One item at {pk}");
    items.remove(0)
}

#[test]
fn nothing_is_found_in_an_empty_table() {
    let harness = start!();
    let store = harness.store();
    assert_eq!(
        store
            .user_for_identity(&identity(CLERK_ONE))
            .expect("Reads"),
        None
    );
    assert_eq!(store.user(&UserId::random()).expect("Reads"), None);
}

#[test]
fn a_user_is_made_as_two_items_under_the_documented_keys_and_found_both_ways() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let one = identity(CLERK_ONE);
    let user = made(
        store
            .make_user(&one, &email("one@example.com"))
            .expect("Made"),
    );
    assert_eq!(user.email().expose(), "one@example.com");
    assert_eq!(user.time_zone(), None);
    let mut expected = vec![
        (user_pk(user.id()), "META".to_owned()),
        (format!("IDENTITY#clerk|{CLERK_ONE}"), "META".to_owned()),
    ];
    expected.sort();
    assert_eq!(harness.keys(&table), expected);

    assert_eq!(
        item_at(&harness, &table, &user_pk(user.id())),
        user_item(user.id(), "one@example.com", None)
    );
    assert_eq!(
        item_at(&harness, &table, &format!("IDENTITY#clerk|{CLERK_ONE}")),
        identity_item(CLERK_ONE, user.id())
    );
    assert_eq!(
        store.user_for_identity(&one).expect("Reads"),
        Some(user.clone())
    );
    assert_eq!(store.user(user.id()).expect("Reads"), Some(user));
}

#[test]
fn an_identity_with_a_user_is_given_the_existing_id_and_nothing_is_written() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let one = identity(CLERK_ONE);
    let user = made(
        store
            .make_user(&one, &email("one@example.com"))
            .expect("Made"),
    );
    let before = harness.scan(&table);
    assert_eq!(
        store
            .make_user(&one, &email("other@example.com"))
            .expect("Read"),
        MadeUser::Existing(*user.id())
    );
    let mut after = harness.scan(&table);
    let mut before = before;
    let by_key = |item: &Item| format!("{:?}", item.get("pk"));
    before.sort_by_key(by_key);
    after.sort_by_key(by_key);
    assert_eq!(before, after);
    // Another identity is another user.
    let two = made(
        store
            .make_user(&identity(CLERK_TWO), &email("two@example.com"))
            .expect("Made"),
    );
    assert_ne!(two.id(), user.id());
    assert_eq!(harness.keys(&table).len(), 4);
}

#[test]
fn a_user_item_with_no_identity_is_never_found_by_an_identity_and_the_next_call_makes_its_own() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    // What a call cut off between its two writes leaves: the user item alone.
    let orphan = UserId::random();
    harness.put_item(&table, user_item(&orphan, "one@example.com", None));
    let one = identity(CLERK_ONE);
    assert_eq!(store.user_for_identity(&one).expect("Reads"), None);
    let user = made(
        store
            .make_user(&one, &email("one@example.com"))
            .expect("Made"),
    );
    assert_ne!(user.id(), &orphan);
    assert_eq!(
        store.user_for_identity(&one).expect("Reads"),
        Some(user.clone())
    );
    assert_eq!(
        harness.keys(&table).len(),
        3,
        "The orphan is left, unreached"
    );
}

#[test]
fn an_identity_whose_user_is_not_stored_is_an_error_that_holds_no_provider_id() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    harness.put_item(&table, identity_item(CLERK_ONE, &UserId::random()));
    let error = store
        .user_for_identity(&identity(CLERK_ONE))
        .expect_err("The user is missing");
    let text = format!("{error} {error:?}");
    assert!(text.contains("is not stored"), "{text}");
    assert!(!text.contains("2example"), "{text}");
}

#[test]
fn many_calls_for_one_identity_make_one_user_and_leave_two_items() {
    let harness = start!();
    let (_, table) = harness.store_and_table();
    let calls = 8;
    let barrier = Barrier::new(calls);
    let results: Vec<MadeUser> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..calls)
            .map(|call| {
                let mut store = harness.store_over(&table);
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    store
                        .make_user(
                            &identity(CLERK_ONE),
                            &email(&format!("call{call}@example.com")),
                        )
                        .expect("Made or found")
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("The call finished"))
            .collect()
    });
    let winners: Vec<&User> = results
        .iter()
        .filter_map(|result| match result {
            MadeUser::Made(user) => Some(user),
            MadeUser::Existing(_) => None,
        })
        .collect();
    assert_eq!(winners.len(), 1, "Exactly one call made the user");
    for result in &results {
        if let MadeUser::Existing(id) = result {
            assert_eq!(
                id,
                winners[0].id(),
                "Each other call was given the winner's"
            );
        }
    }
    // The calls that lost removed their own user items, so the table holds the winner's user and
    // the identity, and nothing else.
    let mut expected = vec![
        (user_pk(winners[0].id()), "META".to_owned()),
        (format!("IDENTITY#clerk|{CLERK_ONE}"), "META".to_owned()),
    ];
    expected.sort();
    assert_eq!(harness.keys(&table), expected);
}

#[test]
fn the_address_is_refreshed_whole_and_an_unchanged_address_writes_nothing() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let user = made(
        store
            .make_user(&identity(CLERK_ONE), &email("one@example.com"))
            .expect("Made"),
    );
    assert_eq!(
        store
            .refresh_email(user.id(), &email("one@example.com"))
            .expect("Unchanged"),
        Some(user.clone())
    );
    let moved = store
        .refresh_email(user.id(), &email("moved@example.com"))
        .expect("Written")
        .expect("A user");
    assert_eq!(moved.email().expose(), "moved@example.com");
    assert_eq!(store.user(user.id()).expect("Reads"), Some(moved));
    assert_eq!(
        item_at(&harness, &table, &user_pk(user.id())),
        user_item(user.id(), "moved@example.com", None)
    );
    assert_eq!(harness.keys(&table).len(), 2);
}

#[test]
fn a_time_zone_is_set_replaced_and_cleared_and_the_address_is_kept() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let user = made(
        store
            .make_user(&identity(CLERK_ONE), &email("one@example.com"))
            .expect("Made"),
    );
    let at = |harness: &crate::common::Harness| item_at(harness, &table, &user_pk(user.id()));

    let lisbon = zone("Europe/Lisbon");
    let set = store
        .set_time_zone(user.id(), Some(&lisbon))
        .expect("Set")
        .expect("A user");
    assert_eq!(set.time_zone(), Some(&lisbon));
    assert_eq!(
        at(&harness),
        user_item(user.id(), "one@example.com", Some("Europe/Lisbon"))
    );

    let tokyo = zone("Asia/Tokyo");
    store
        .set_time_zone(user.id(), Some(&tokyo))
        .expect("Replaced");
    assert_eq!(
        at(&harness),
        user_item(user.id(), "one@example.com", Some("Asia/Tokyo"))
    );
    // The same zone again is no write and no error.
    assert_eq!(
        store
            .set_time_zone(user.id(), Some(&tokyo))
            .expect("Unchanged")
            .expect("A user")
            .time_zone(),
        Some(&tokyo)
    );

    let cleared = store
        .set_time_zone(user.id(), None)
        .expect("Cleared")
        .expect("A user");
    assert_eq!(cleared, user);
    assert_eq!(at(&harness), user_item(user.id(), "one@example.com", None));
    assert_eq!(store.user(user.id()).expect("Reads"), Some(user));
}

#[test]
fn a_write_to_a_user_that_is_not_stored_makes_nothing() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let nobody = UserId::random();
    assert_eq!(
        store
            .refresh_email(&nobody, &email("one@example.com"))
            .expect("No user"),
        None
    );
    assert_eq!(
        store
            .set_time_zone(&nobody, Some(&zone("Asia/Tokyo")))
            .expect("No user"),
        None
    );
    assert_eq!(harness.keys(&table), Vec::new());
}

#[test]
fn an_address_write_and_a_time_zone_write_made_at_once_both_land() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    for round in 0..10 {
        let user = made(
            store
                .make_user(
                    &identity(&format!("user_2exampleRound{round}")),
                    &email("one@example.com"),
                )
                .expect("Made"),
        );
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            let mut first = harness.store_over(&table);
            let mut second = harness.store_over(&table);
            let (barrier, id) = (&barrier, user.id());
            scope.spawn(move || {
                barrier.wait();
                first
                    .refresh_email(id, &email("moved@example.com"))
                    .expect("Written");
            });
            scope.spawn(move || {
                barrier.wait();
                second
                    .set_time_zone(id, Some(&zone("Europe/Lisbon")))
                    .expect("Written");
            });
        });
        let stored = store.user(user.id()).expect("Reads").expect("A user");
        assert_eq!(
            stored.email().expose(),
            "moved@example.com",
            "Round {round}"
        );
        assert_eq!(
            stored.time_zone(),
            Some(&zone("Europe/Lisbon")),
            "Round {round}"
        );
    }
}

#[test]
fn only_the_identity_item_holds_the_providers_id_and_the_users_item_is_the_only_one_with_an_address()
 {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    for (subject, address) in [
        (CLERK_ONE, "one@example.com"),
        (CLERK_TWO, "two@example.com"),
    ] {
        let user = made(
            store
                .make_user(&identity(subject), &email(address))
                .expect("Made"),
        );
        store
            .set_time_zone(user.id(), Some(&zone("Asia/Tokyo")))
            .expect("Set");
    }
    let items = harness.scan(&table);
    assert_eq!(items.len(), 4);
    for item in &items {
        let text = format!("{item:?}");
        let is_identity = item
            .get("pk")
            .is_some_and(|pk| pk.as_s().is_ok_and(|pk| pk.starts_with("IDENTITY#")));
        assert_eq!(text.contains("2example"), is_identity, "{text}");
        if is_identity {
            assert!(!text.contains('@'), "An identity holds no address: {text}");
        }
    }
}

#[test]
fn items_that_break_a_rule_are_refused_and_their_errors_hold_no_address_and_no_provider_id() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let id = UserId::random();

    // A user item whose fields give back other keys, and one with a field the type does not list.
    let mut item = user_item(&id, "someone@example.com", None);
    item.insert("id".to_owned(), s(&UserId::random().to_string()));
    harness.put_item(&table, item);
    let error = store.user(&id).expect_err("Refused");
    assert!(error.to_string().contains("give the keys"), "{error}");
    assert!(!error.to_string().contains("example.com"), "{error}");

    let other = UserId::random();
    let mut item = user_item(&other, "someone@example.com", None);
    item.insert("clerkId".to_owned(), s(CLERK_ONE));
    harness.put_item(&table, item);
    let error = store.user(&other).expect_err("Refused");
    let text = format!("{error} {error:?}");
    assert!(
        !text.contains("example.com") && !text.contains("2example"),
        "{text}"
    );

    // An identity item whose subject is another's, one with a field the type does not list, and
    // one that points at an id that is not a version 4 UUID.
    for (subject, field, value) in [
        (CLERK_ONE, "subject", s(CLERK_TWO)),
        (CLERK_TWO, "extra", s("x")),
        (
            "user_2exampleThree",
            "userId",
            s("00000000-0000-0000-0000-000000000000"),
        ),
    ] {
        let mut item = identity_item(subject, &UserId::random());
        item.insert(field.to_owned(), value);
        harness.put_item(&table, item);
        let error = store
            .user_for_identity(&identity(subject))
            .expect_err("Refused");
        let text = format!("{error} {error:?}");
        assert!(!text.contains("2example"), "{text}");
    }
}

/// The admins' item for `id`, as the document lays it out.
fn admins_item(id: &UserId) -> Item {
    HashMap::from([
        ("pk".to_owned(), s("ADMINS")),
        ("sk".to_owned(), s(&format!("USER#{id}"))),
        ("userId".to_owned(), s(&id.to_string())),
    ])
}

#[test]
fn a_user_made_an_admin_and_then_not_is_flagged_and_found_then_neither() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let user = made(
        store
            .make_user(&identity(CLERK_ONE), &email("one@example.com"))
            .expect("Made"),
    );
    assert_eq!(store.admins().expect("Reads"), Vec::new());

    let admin = store
        .set_admin(user.id(), true)
        .expect("Set")
        .expect("A user");
    assert!(admin.is_admin());
    let mut flagged = user_item(user.id(), "one@example.com", None);
    flagged.insert("admin".to_owned(), AttributeValue::Bool(true));
    assert_eq!(item_at(&harness, &table, &user_pk(user.id())), flagged);
    let admins: Vec<Item> = harness
        .scan(&table)
        .into_iter()
        .filter(|item| item.get("pk") == Some(&s("ADMINS")))
        .collect();
    assert_eq!(admins, vec![admins_item(user.id())]);
    assert_eq!(store.admins().expect("Reads"), vec![*user.id()]);
    assert_eq!(store.user(user.id()).expect("Reads"), Some(admin.clone()));
    // Again, unchanged: the same two items.
    assert_eq!(store.set_admin(user.id(), true).expect("Set"), Some(admin));
    assert_eq!(harness.keys(&table).len(), 3);

    let cleared = store
        .set_admin(user.id(), false)
        .expect("Cleared")
        .expect("A user");
    assert_eq!(cleared, user);
    // Not an admin: no `admin` attribute, exactly as before v0.9, and no admins' item.
    assert_eq!(
        item_at(&harness, &table, &user_pk(user.id())),
        user_item(user.id(), "one@example.com", None)
    );
    assert_eq!(store.admins().expect("Reads"), Vec::new());
    assert_eq!(harness.keys(&table).len(), 2);
    // Clearing again deletes an item that is not stored, which is no error.
    assert_eq!(
        store.set_admin(user.id(), false).expect("Cleared"),
        Some(user)
    );
}

#[test]
fn every_admin_is_found_with_one_query_and_a_user_that_is_not_stored_is_marked_nothing() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let mut expected = Vec::new();
    for (subject, address, admin) in [
        (CLERK_ONE, "one@example.com", true),
        (CLERK_TWO, "two@example.com", false),
        ("user_2exampleThree", "three@example.com", true),
    ] {
        let user = made(
            store
                .make_user(&identity(subject), &email(address))
                .expect("Made"),
        );
        store.set_admin(user.id(), admin).expect("Set");
        if admin {
            expected.push(*user.id());
        }
    }
    let mut found = store.admins().expect("Reads");
    found.sort_unstable();
    expected.sort_unstable();
    assert_eq!(found, expected);
    let before = harness.keys(&table);
    assert_eq!(
        store.set_admin(&UserId::random(), true).expect("No user"),
        None
    );
    assert_eq!(harness.keys(&table), before);
}

#[test]
fn an_admins_item_left_by_a_cut_off_or_by_hand_is_put_right_by_the_next_call() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    let user = made(
        store
            .make_user(&identity(CLERK_ONE), &email("one@example.com"))
            .expect("Made"),
    );
    // A call cut off after the flag: the flag set and no admins' item.
    let mut flagged = user_item(user.id(), "one@example.com", None);
    flagged.insert("admin".to_owned(), AttributeValue::Bool(true));
    harness.put_item(&table, flagged);
    assert_eq!(store.admins().expect("Reads"), Vec::new());
    store.set_admin(user.id(), true).expect("Set");
    assert_eq!(store.admins().expect("Reads"), vec![*user.id()]);
    // An admins' item for a user who is not one, with `admin` false put by hand.
    let mut cleared = user_item(user.id(), "one@example.com", None);
    cleared.insert("admin".to_owned(), AttributeValue::Bool(false));
    harness.put_item(&table, cleared);
    assert!(
        !store
            .user(user.id())
            .expect("Reads")
            .expect("A user")
            .is_admin()
    );
    store.set_admin(user.id(), false).expect("Cleared");
    assert_eq!(store.admins().expect("Reads"), Vec::new());
}

#[test]
fn an_admins_flag_survives_the_other_writes_and_a_write_made_at_once_keeps_it() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    for round in 0..10 {
        let user = made(
            store
                .make_user(
                    &identity(&format!("user_2exampleAdmin{round}")),
                    &email("one@example.com"),
                )
                .expect("Made"),
        );
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            let mut first = harness.store_over(&table);
            let mut second = harness.store_over(&table);
            let (barrier, id) = (&barrier, user.id());
            scope.spawn(move || {
                barrier.wait();
                first.set_admin(id, true).expect("Written");
            });
            scope.spawn(move || {
                barrier.wait();
                second
                    .set_time_zone(id, Some(&zone("Europe/Lisbon")))
                    .expect("Written");
            });
        });
        let stored = store.user(user.id()).expect("Reads").expect("A user");
        assert!(stored.is_admin(), "Round {round}");
        assert_eq!(
            stored.time_zone(),
            Some(&zone("Europe/Lisbon")),
            "Round {round}"
        );
        let moved = store
            .refresh_email(user.id(), &email("moved@example.com"))
            .expect("Written")
            .expect("A user");
        assert!(moved.is_admin(), "Round {round}");
    }
}

#[test]
fn an_admins_item_that_breaks_a_rule_is_refused_and_its_error_holds_no_address() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let id = UserId::random();
    let mut item = admins_item(&id);
    item.insert("email".to_owned(), s("someone@example.com"));
    harness.put_item(&table, item);
    let error = store.admins().expect_err("Refused");
    let text = format!("{error} {error:?}");
    assert!(!text.contains("example.com"), "{text}");
}

/// The users' item for `id`, as the document lays it out (E0.12-T02-S05, D252).
fn users_item(id: &UserId) -> Item {
    HashMap::from([
        ("pk".to_owned(), s("USERS")),
        ("sk".to_owned(), s(&format!("USER#{id}"))),
        ("userId".to_owned(), s(&id.to_string())),
    ])
}

#[test]
fn a_users_item_is_put_once_under_the_documented_keys_and_every_one_is_found_with_one_query() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    assert_eq!(store.users().expect("Reads"), Vec::new());
    let mut expected = Vec::new();
    for (subject, address) in [
        (CLERK_ONE, "one@example.com"),
        (CLERK_TWO, "two@example.com"),
    ] {
        let user = made(
            store
                .make_user(&identity(subject), &email(address))
                .expect("Made"),
        );
        store.list_user(user.id()).expect("Put");
        // Again: idempotent, the same one item.
        store.list_user(user.id()).expect("Put again");
        expected.push(*user.id());
    }
    let listed: Vec<Item> = harness
        .scan(&table)
        .into_iter()
        .filter(|item| item.get("pk") == Some(&s("USERS")))
        .collect();
    assert_eq!(listed.len(), 2);
    for id in &expected {
        assert!(listed.contains(&users_item(id)), "{id}");
    }
    // Two users and two identities, and one users' item each: no address outside a user item.
    assert_eq!(harness.keys(&table).len(), 6);
    let mut found = store.users().expect("Reads");
    found.sort_unstable();
    expected.sort_unstable();
    assert_eq!(found, expected);
    // The admins' items are apart: none is put.
    assert_eq!(store.admins().expect("Reads"), Vec::new());
}

#[test]
fn a_users_item_that_breaks_a_rule_is_refused_and_its_error_holds_no_address() {
    let harness = start!();
    let (store, table) = harness.store_and_table();
    let mut item = users_item(&UserId::random());
    item.insert("email".to_owned(), s("someone@example.com"));
    harness.put_item(&table, item);
    let error = store.users().expect_err("Refused");
    let text = format!("{error} {error:?}");
    assert!(!text.contains("example.com"), "{text}");
}

#[test]
fn the_rehearsals_step_one_empties_the_users_and_identities_too() {
    let harness = start!();
    let (mut store, table) = harness.store_and_table();
    store
        .make_user(&identity(CLERK_ONE), &email("one@example.com"))
        .expect("Made");
    assert_eq!(harness.keys(&table).len(), 2);
    assert_eq!(store.delete_every_item().expect("Emptied"), 2);
    assert_eq!(harness.keys(&table), Vec::new());
}
