//! Two users' watches never cross: each lists only their own, and another's id answers the same
//! 404 as a free id on `GET`, `PATCH` and `DELETE`, changing nothing. A v0.6 watch in the store is
//! never listed, read, changed or removed, and an item that cannot be read is left out of a list.

use serde_json::json;
use watch::{WatchId, WatchStore};

use crate::common::{Harness, Token, random_id};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, body, listed, search, v06_watch};

/// Alice's and Bob's watches, one each, made through the API.
fn two_users() -> (Harness, String, String) {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness.login_as(&Token::bob());
    let alices = harness.make_watch(
        &Token::alice(),
        "Alice's",
        &[search("celebrity", CELEBRITY)],
    );
    let bobs = harness.make_watch(&Token::bob(), "Bob's", &[search("norwegian", NORWEGIAN)]);
    (harness, alices, bobs)
}

#[test]
fn each_user_lists_only_their_own() {
    let (mut harness, alices, bobs) = two_users();

    let alice_list = harness.get("/watches", Some(&Token::alice()));
    let bob_list = harness.get("/watches", Some(&Token::bob()));

    assert_eq!(listed(&alice_list), [alices]);
    assert_eq!(listed(&bob_list), [bobs]);
    assert!(!alice_list.body().contains("Bob's") && !alice_list.body().contains(NORWEGIAN));
    assert!(!bob_list.body().contains("Alice's") && !bob_list.body().contains(CELEBRITY));
}

#[test]
fn anothers_watch_is_the_same_404_as_a_free_id_on_each_route() {
    let (mut harness, alices, _bobs) = two_users();
    let free = random_id();
    let change = body("Taken", &[search("celebrity", CELEBRITY)]);

    let pairs = [
        (
            harness.get(&format!("/watches/{alices}"), Some(&Token::bob())),
            harness.get(&format!("/watches/{free}"), Some(&Token::bob())),
        ),
        (
            harness.patch_watch(&alices, &Token::bob(), &change),
            harness.patch_watch(&free, &Token::bob(), &change),
        ),
        (
            harness.delete_watch(&alices, &Token::bob()),
            harness.delete_watch(&free, &Token::bob()),
        ),
    ];

    for (anothers, free) in &pairs {
        anothers.assert_error(404, "not_found");
        assert_eq!(anothers.status(), free.status());
        assert_eq!(anothers.body(), free.body());
        assert_eq!(anothers.0.headers, free.0.headers);
    }
}

#[test]
fn anothers_patch_and_delete_change_nothing() {
    let (mut harness, alices, _bobs) = two_users();

    harness.patch_watch(&alices, &Token::bob(), r#"{"title": "Taken"}"#);
    harness.queue.sent.clear();
    harness.patch_watch(
        &alices,
        &Token::bob(),
        &json!({"searches": [search("norwegian", NORWEGIAN)]}).to_string(),
    );
    // A search no watch holds: a refused PATCH MUST NOT queue it.
    harness.patch_watch(
        &alices,
        &Token::bob(),
        &json!({"searches": [search("celebrity", CELEBRITY_OTHER)]}).to_string(),
    );
    harness.delete_watch(&alices, &Token::bob());
    assert_eq!(harness.queue.sent.len(), 0);

    let read = harness.get(&format!("/watches/{alices}"), Some(&Token::alice()));
    assert_eq!(read.status(), 200);
    assert_eq!(
        read.json(),
        json!({"id": alices, "title": "Alice's", "searches": [{"cruiseLine": "celebrity", "url": CELEBRITY}]})
    );
}

#[test]
fn each_users_own_changes_touch_only_their_own() {
    let (mut harness, alices, bobs) = two_users();

    harness.patch_watch(&alices, &Token::alice(), r#"{"title": "Alice's new"}"#);
    harness.delete_watch(&bobs, &Token::bob());

    assert_eq!(
        harness
            .get(&format!("/watches/{alices}"), Some(&Token::alice()))
            .json()["title"],
        "Alice's new"
    );
    assert_eq!(
        listed(&harness.get("/watches", Some(&Token::bob()))).len(),
        0
    );
    assert_eq!(
        listed(&harness.get("/watches", Some(&Token::alice()))),
        [alices]
    );
}

#[test]
fn a_v06_watch_is_never_listed_read_changed_or_removed() {
    let (mut harness, _alices, _bobs) = two_users();
    let old = v06_watch(CELEBRITY);
    harness.watches.put_watch(old.clone());
    let slug = old.id().as_str().to_owned();

    for token in [Token::alice(), Token::bob()] {
        let list = harness.get("/watches", Some(&token));
        assert!(!listed(&list).contains(&slug));
        assert!(!list.body().contains("Family Caribbean"));
        harness
            .get(&format!("/watches/{slug}"), Some(&token))
            .assert_error(404, "not_found");
        harness
            .patch_watch(&slug, &token, r#"{"title": "Taken"}"#)
            .assert_error(404, "not_found");
        harness
            .delete_watch(&slug, &token)
            .assert_error(404, "not_found");
    }

    let stored = harness
        .watches
        .watches()
        .expect("The store reads")
        .into_iter()
        .filter_map(Result::ok)
        .find(|watch| watch.id() == &WatchId::new(slug.clone()).expect("A slug"))
        .expect("The v0.6 watch is still stored");
    assert_eq!(stored, old);
}

#[test]
fn an_unreadable_item_is_left_out_of_the_list() {
    let (mut harness, alices, _bobs) = two_users();
    harness
        .watches
        .put_unreadable_watch(random_id(), "It has no title");

    let list = harness.get("/watches", Some(&Token::alice()));

    assert_eq!(listed(&list), [alices]);
}
