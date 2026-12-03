//! A search no watch held before a write is queued for its check at once, with exactly D112's
//! message, and only then: a search another watch holds, a v0.6 one's included, is not queued
//! again. A send the queue refuses leaves the watch written and the answer a success, and what the
//! log line is made of holds the search's id and the error's code, never a URL.

use dispatcher_lambda::Message;
use sailing::CruiseLine;
use serde_json::json;

use crate::common::{Harness, Token, request};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, body, id_of, search, v06_watch};

/// The UTC day of the tests' fixed `NOW`, 1,800,000,000 seconds after the epoch.
const DAY: &str = "2027-01-15";

/// D112's message for `url`'s search on `line`, written out by hand.
fn expected(line: CruiseLine, url: &str) -> Message {
    let id = id_of(line, url);
    let group = match line {
        CruiseLine::Celebrity => "celebrity",
        CruiseLine::Norwegian => "norwegian",
    };
    Message {
        id: id.as_str().to_owned(),
        body: format!("{{\"searchId\":\"{id}\"}}"),
        group: group.to_owned(),
        deduplication: format!("{DAY}-{id}"),
    }
}

fn alice() -> Harness {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness
}

#[test]
fn a_new_search_is_queued_once_with_d112s_message() {
    let mut harness = alice();

    harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);

    assert_eq!(
        harness.queue.sent,
        [expected(CruiseLine::Celebrity, CELEBRITY)]
    );
}

#[test]
fn each_new_search_of_a_watch_is_queued() {
    let mut harness = alice();

    harness.make_watch(
        &Token::alice(),
        "Both",
        &[
            search("norwegian", NORWEGIAN),
            search("celebrity", CELEBRITY),
        ],
    );

    assert_eq!(
        harness.queue.sent,
        [
            expected(CruiseLine::Norwegian, NORWEGIAN),
            expected(CruiseLine::Celebrity, CELEBRITY),
        ]
    );
}

#[test]
fn a_search_another_watch_holds_is_not_queued() {
    let mut harness = alice();
    harness.login_as(&Token::bob());
    harness.make_watch(&Token::bob(), "Bob's", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    harness.make_watch(
        &Token::alice(),
        "Alice's",
        &[
            search("celebrity", CELEBRITY),
            search("norwegian", NORWEGIAN),
        ],
    );

    assert_eq!(
        harness.queue.sent,
        [expected(CruiseLine::Norwegian, NORWEGIAN)]
    );
}

#[test]
fn a_search_a_v06_watch_holds_is_not_queued() {
    let mut harness = alice();
    harness.watches.put_watch(v06_watch(CELEBRITY));

    harness.make_watch(&Token::alice(), "Mine", &[search("celebrity", CELEBRITY)]);

    assert_eq!(harness.queue.sent.len(), 0);
}

#[test]
fn a_patch_that_adds_a_new_search_queues_it_and_no_other() {
    let mut harness = alice();
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    let reply = harness.patch_watch(
        &id,
        &Token::alice(),
        &json!({"searches": [search("celebrity", CELEBRITY), search("norwegian", NORWEGIAN)]})
            .to_string(),
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(
        harness.queue.sent,
        [expected(CruiseLine::Norwegian, NORWEGIAN)]
    );
}

#[test]
fn a_patch_that_swaps_a_lines_search_queues_the_new_one() {
    let mut harness = alice();
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    harness.patch_watch(
        &id,
        &Token::alice(),
        &json!({"searches": [search("celebrity", CELEBRITY_OTHER)]}).to_string(),
    );

    assert_eq!(
        harness.queue.sent,
        [expected(CruiseLine::Celebrity, CELEBRITY_OTHER)]
    );
}

#[test]
fn a_patch_of_the_title_or_of_held_searches_queues_nothing() {
    let mut harness = alice();
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    harness.patch_watch(&id, &Token::alice(), r#"{"title": "Renamed"}"#);
    harness.patch_watch(
        &id,
        &Token::alice(),
        &body("Again", &[search("celebrity", CELEBRITY)]),
    );

    assert_eq!(harness.queue.sent.len(), 0);
}

#[test]
fn a_search_no_watch_holds_after_a_delete_is_queued_again_when_added() {
    let mut harness = alice();
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.delete_watch(&id, &Token::alice());
    harness.queue.sent.clear();

    harness.make_watch(&Token::alice(), "Two", &[search("celebrity", CELEBRITY)]);

    assert_eq!(
        harness.queue.sent,
        [expected(CruiseLine::Celebrity, CELEBRITY)]
    );
}

#[test]
fn reads_deletes_and_refusals_queue_nothing() {
    let mut harness = alice();
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    harness.get("/watches", Some(&Token::alice()));
    harness.get(&format!("/watches/{id}"), Some(&Token::alice()));
    harness.post_watch(
        &Token::alice(),
        &body("", &[search("norwegian", NORWEGIAN)]),
    );
    harness.delete_watch(&id, &Token::alice());

    assert_eq!(harness.queue.sent.len(), 0);
}

#[test]
fn a_refused_send_leaves_the_watch_written_and_is_reported_by_id_and_code() {
    let mut harness = alice();
    harness.queue.failing = Some("AccessDenied".to_owned());

    let handled = harness.respond(&request(
        "POST",
        "/watches",
        Some(&Token::alice()),
        Some(&body("One", &[search("celebrity", CELEBRITY)])),
    ));

    assert_eq!(handled.response.status, 201);
    assert_eq!(harness.watch_count(), 1);
    assert_eq!(handled.queued, 0);
    assert_eq!(handled.unqueued.len(), 1);
    assert_eq!(
        handled.unqueued[0].search_id,
        id_of(CruiseLine::Celebrity, CELEBRITY)
    );
    assert_eq!(handled.unqueued[0].code, "AccessDenied");
}

#[test]
fn what_the_log_line_is_made_of_holds_no_url_address_token_or_sub() {
    let mut harness = alice();
    let token = Token::alice();
    let made = harness.respond(&request(
        "POST",
        "/watches",
        Some(&token),
        Some(&body(
            "Jan 2028",
            &[
                search("celebrity", CELEBRITY),
                search("norwegian", NORWEGIAN),
            ],
        )),
    ));
    let id = serde_json::from_str::<serde_json::Value>(&made.response.body).expect("JSON")["id"]
        .as_str()
        .expect("An id")
        .to_owned();
    harness.queue.failing = Some("ServiceUnavailable".to_owned());
    let changed = harness.respond(&request(
        "PATCH",
        &format!("/watches/{id}"),
        Some(&token),
        Some(&json!({"searches": [search("celebrity", CELEBRITY_OTHER)]}).to_string()),
    ));

    assert_eq!((made.route, made.queued), ("/watches", 2));
    assert_eq!((changed.route, changed.queued), ("/watches/{id}", 0));
    assert_eq!(changed.response.status, 200);
    for handled in [&made, &changed] {
        assert_eq!(handled.refusal, None);
        let fields = format!(
            "{} {:?} {} {:?}",
            handled.route, handled.refusal, handled.queued, handled.unqueued
        );
        for secret in [
            CELEBRITY,
            CELEBRITY_OTHER,
            NORWEGIAN,
            "https://",
            "@example.com",
            "user_test",
            "Bearer",
            id.as_str(),
        ] {
            assert!(
                !fields.contains(secret),
                "The log's fields hold {secret}: {fields}"
            );
        }
    }
}

/// The same search as [`CELEBRITY`], spelled with the market its adapter reads by default.
fn celebrity_variant() -> String {
    format!("{CELEBRITY}&country=USA&currency=USD")
}

#[test]
fn another_spelling_of_a_held_search_is_not_queued() {
    let mut harness = alice();
    let variant = celebrity_variant();
    assert_ne!(variant, CELEBRITY);
    assert_eq!(
        id_of(CruiseLine::Celebrity, &variant),
        id_of(CruiseLine::Celebrity, CELEBRITY),
        "The two spellings are one search"
    );
    harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    harness.queue.sent.clear();

    harness.make_watch(&Token::alice(), "Two", &[search("celebrity", &variant)]);

    assert_eq!(harness.queue.sent.len(), 0);
}
