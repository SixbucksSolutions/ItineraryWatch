//! The watches' routes (E0.7-T03-S01): each route's success, a caller with no user, the 401s and
//! 405s, a malformed id, an id a caller chose, the title's rule and the searches' rules. What the
//! other watch tests share is here too.

use account::UserId;
use checker::line_search_id;
use history::SearchId;
use sailing::CruiseLine;
use serde_json::{Value, json};
use watch::{Audience, EmailAddress, OwnedWatchStore, Recipient, Search, Watch, WatchId};

use crate::common::{Harness, Reply, Token, random_id};

/// A Celebrity search its adapter reads.
pub(crate) const CELEBRITY: &str =
    "https://www.celebritycruises.com/cruises?search=nights:7|visiting:ALAS";
/// Another Celebrity search, of its own.
pub(crate) const CELEBRITY_OTHER: &str =
    "https://www.celebritycruises.com/cruises?search=nights:9|visiting:ALAS";
/// A Norwegian search its adapter reads.
pub(crate) const NORWEGIAN: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Jan-2028&durations=15,9-14&sort=duration_desc";
/// A Celebrity URL on Celebrity's site that its adapter refuses: a market it does not read.
pub(crate) const REFUSED: &str =
    "https://www.celebritycruises.com/cruises?search=nights:7&country=GBR";

/// A search's JSON, as a body holds it.
pub(crate) fn search(line: &str, url: &str) -> Value {
    json!({"cruiseLine": line, "url": url})
}

/// A body of `title` and `searches`.
pub(crate) fn body(title: &str, searches: &[Value]) -> String {
    json!({"title": title, "searches": searches}).to_string()
}

/// The id of `url`'s search on `line`, through its adapter.
pub(crate) fn id_of(line: CruiseLine, url: &str) -> SearchId {
    line_search_id(line, url).expect("The adapter reads the URL")
}

/// A v0.6 watch, as Terry put his: a slug id, one recipient and `url`'s Celebrity search.
pub(crate) fn v06_watch(url: &str) -> Watch {
    let recipient = Recipient::new(
        EmailAddress::new("family@example.com").expect("An address"),
        Some("Asia/Tokyo".to_owned()),
    )
    .expect("A recipient");
    Watch::new(
        WatchId::new("family-caribbean").expect("A slug"),
        "Family Caribbean",
        vec![Search::new(CruiseLine::Celebrity, url).expect("A search")],
        Audience::Recipients(vec![recipient]),
    )
    .expect("A v0.6 watch")
}

impl Harness {
    /// `POST /watches` with `body`.
    pub(crate) fn post_watch(&mut self, token: &Token, body: &str) -> Reply {
        self.call("POST", "/watches", Some(token), Some(body))
    }

    /// `PATCH /watches/{id}` with `body`.
    pub(crate) fn patch_watch(&mut self, id: &str, token: &Token, body: &str) -> Reply {
        self.call("PATCH", &format!("/watches/{id}"), Some(token), Some(body))
    }

    /// `DELETE /watches/{id}`.
    pub(crate) fn delete_watch(&mut self, id: &str, token: &Token) -> Reply {
        self.call("DELETE", &format!("/watches/{id}"), Some(token), None)
    }

    /// Makes a watch for `token`'s user, asserts the 201, and gives its id.
    pub(crate) fn make_watch(&mut self, token: &Token, title: &str, searches: &[Value]) -> String {
        let reply = self.post_watch(token, &body(title, searches));
        assert_eq!(reply.status(), 201, "POST /watches gave {}", reply.body());
        reply.json()["id"]
            .as_str()
            .expect("A watch has an id")
            .to_owned()
    }

    /// How many watch items the store holds, of any form.
    pub(crate) fn watch_count(&self) -> usize {
        watch::WatchStore::watches(&self.watches)
            .expect("The store reads")
            .len()
    }
}

/// The ids in a `GET /watches` answer, in order.
pub(crate) fn listed(reply: &Reply) -> Vec<String> {
    assert_eq!(reply.status(), 200, "{}", reply.body());
    reply.json()["watches"]
        .as_array()
        .expect("A list of watches")
        .iter()
        .map(|watch| watch["id"].as_str().expect("An id").to_owned())
        .collect()
}

#[test]
fn post_makes_a_watch_at_an_id_the_api_makes() {
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());

    let reply = harness.post_watch(
        &Token::alice(),
        &body(
            "Jan 2028 (Caribbean)",
            &[
                search("celebrity", CELEBRITY),
                search("norwegian", NORWEGIAN),
            ],
        ),
    );

    assert_eq!(reply.status(), 201, "{}", reply.body());
    let json = reply.json();
    let id = json["id"].as_str().expect("An id");
    assert!(watch::parse_uuid_v4(id).is_some(), "{id} is a UUIDv4");
    assert_eq!(
        json,
        json!({
            "id": id,
            "title": "Jan 2028 (Caribbean)",
            "searches": [
                {"cruiseLine": "celebrity", "url": CELEBRITY},
                {"cruiseLine": "norwegian", "url": NORWEGIAN},
            ],
        })
    );
    assert_eq!(
        reply.header("location"),
        Some(format!("/watches/{id}").as_str())
    );
    let stored = harness
        .watches
        .owned_watch(alice.to_uuid(), &WatchId::new(id).expect("An id"))
        .expect("The store reads")
        .expect("The watch is stored as Alice's");
    assert_eq!(stored.watch().title(), "Jan 2028 (Caribbean)");
}

#[test]
fn two_posts_make_two_watches_with_two_ids() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());

    let first = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let second = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);

    assert_ne!(first, second);
    assert_eq!(harness.watch_count(), 2);
}

#[test]
fn get_lists_the_callers_watches_and_reads_one() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let one = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let two = harness.make_watch(&Token::alice(), "Two", &[search("norwegian", NORWEGIAN)]);

    let list = harness.get("/watches", Some(&Token::alice()));
    let read = harness.get(&format!("/watches/{two}"), Some(&Token::alice()));

    let mut expected = vec![one, two.clone()];
    expected.sort();
    assert_eq!(listed(&list), expected);
    assert_eq!(read.status(), 200);
    assert_eq!(
        read.json(),
        json!({"id": two, "title": "Two", "searches": [{"cruiseLine": "norwegian", "url": NORWEGIAN}]})
    );
    assert_eq!(read.header("location"), None);
}

#[test]
fn patch_changes_the_title_and_keeps_the_searches() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "Old", &[search("celebrity", CELEBRITY)]);

    let reply = harness.patch_watch(&id, &Token::alice(), r#"{"title": "New"}"#);

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json(),
        json!({"id": id, "title": "New", "searches": [{"cruiseLine": "celebrity", "url": CELEBRITY}]})
    );
    let read = harness.get(&format!("/watches/{id}"), Some(&Token::alice()));
    assert_eq!(read.json()["title"], "New");
}

#[test]
fn patch_replaces_the_searches_whole_and_keeps_the_title() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(
        &Token::alice(),
        "Kept",
        &[
            search("celebrity", CELEBRITY),
            search("norwegian", NORWEGIAN),
        ],
    );

    let reply = harness.patch_watch(
        &id,
        &Token::alice(),
        &json!({"searches": [search("celebrity", CELEBRITY_OTHER)]}).to_string(),
    );

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json(),
        json!({"id": id, "title": "Kept", "searches": [{"cruiseLine": "celebrity", "url": CELEBRITY_OTHER}]})
    );
}

#[test]
fn patch_changes_both_at_once() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "Old", &[search("celebrity", CELEBRITY)]);

    let reply = harness.patch_watch(
        &id,
        &Token::alice(),
        &body("New", &[search("norwegian", NORWEGIAN)]),
    );

    assert_eq!(reply.status(), 200);
    assert_eq!(
        reply.json(),
        json!({"id": id, "title": "New", "searches": [{"cruiseLine": "norwegian", "url": NORWEGIAN}]})
    );
}

#[test]
fn patch_with_neither_field_is_400_and_changes_nothing() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "Kept", &[search("celebrity", CELEBRITY)]);

    for bad in ["{}", "", "null", r#"{"title": "New", "owner": "x"}"#] {
        harness
            .patch_watch(&id, &Token::alice(), bad)
            .assert_error(400, "invalid_body");
    }

    let read = harness.get(&format!("/watches/{id}"), Some(&Token::alice()));
    assert_eq!(read.json()["title"], "Kept");
}

#[test]
fn delete_removes_the_watch_once() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "Gone", &[search("celebrity", CELEBRITY)]);

    let deleted = harness.delete_watch(&id, &Token::alice());

    assert_eq!(deleted.status(), 204);
    assert_eq!(deleted.body(), "");
    assert_eq!(harness.watch_count(), 0);
    harness
        .get(&format!("/watches/{id}"), Some(&Token::alice()))
        .assert_error(404, "not_found");
    harness
        .delete_watch(&id, &Token::alice())
        .assert_error(404, "not_found");
    assert_eq!(
        listed(&harness.get("/watches", Some(&Token::alice()))).len(),
        0
    );
}

#[test]
fn a_caller_with_no_user_has_no_watches_and_cannot_make_one() {
    let mut harness = Harness::new();

    let list = harness.get("/watches", Some(&Token::alice()));
    let made = harness.post_watch(
        &Token::alice(),
        &body("One", &[search("celebrity", CELEBRITY)]),
    );

    assert_eq!(listed(&list).len(), 0);
    made.assert_error(409, "no_user");
    assert_eq!(harness.watch_count(), 0);
    assert_eq!(harness.queue.sent.len(), 0);
    let id = random_id();
    harness
        .get(&format!("/watches/{id}"), Some(&Token::alice()))
        .assert_error(404, "not_found");
    harness
        .patch_watch(&id, &Token::alice(), r#"{"title": "New"}"#)
        .assert_error(404, "not_found");
    harness
        .delete_watch(&id, &Token::alice())
        .assert_error(404, "not_found");
}

#[test]
fn every_watch_route_needs_a_token_before_its_404() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let bad = Token::alice().with("iss", json!("https://clerk.example.org"));
    let one = format!("/watches/{id}");
    let malformed = "/watches/not-a-uuid";

    for (method, path, body) in [
        ("GET", "/watches", None),
        ("POST", "/watches", Some(r#"{"title": "A"}"#)),
        ("GET", one.as_str(), None),
        ("PATCH", one.as_str(), Some(r#"{"title": "A"}"#)),
        ("DELETE", one.as_str(), None),
        ("GET", malformed, None),
        ("DELETE", malformed, None),
    ] {
        harness
            .call(method, path, None, body)
            .assert_error(401, "unauthorized");
        harness
            .call(method, path, Some(&bad), body)
            .assert_error(401, "unauthorized");
    }
    assert_eq!(harness.watch_count(), 1);
}

#[test]
fn a_method_the_path_does_not_answer_is_405_with_allow_before_authentication() {
    let mut harness = Harness::new();
    let one = format!("/watches/{}", random_id());

    for (method, path, allow) in [
        ("PUT", "/watches", "GET, POST"),
        ("DELETE", "/watches", "GET, POST"),
        ("PATCH", "/watches", "GET, POST"),
        ("PUT", one.as_str(), "GET, PATCH, DELETE"),
        ("POST", one.as_str(), "GET, PATCH, DELETE"),
    ] {
        let reply = harness.call(method, path, None, None);
        reply.assert_error(405, "method_not_allowed");
        assert_eq!(reply.header("allow"), Some(allow), "{method} {path}");
    }
}

#[test]
fn a_malformed_id_is_404_on_each_route() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let real = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let upper = real.to_uppercase();
    let braces = format!("{{{real}}}");
    let simple = real.replace('-', "");
    // A version 1 UUID, in lowercase with hyphens.
    let version_one = "c232ab00-9414-11ec-b3c8-9f6bdeced846";

    for id in [
        "abc",
        "family-caribbean",
        &upper,
        &braces,
        &simple,
        version_one,
    ] {
        let path = format!("/watches/{id}");
        harness
            .get(&path, Some(&Token::alice()))
            .assert_error(404, "not_found");
        harness
            .patch_watch(id, &Token::alice(), r#"{"title": "New"}"#)
            .assert_error(404, "not_found");
        harness
            .delete_watch(id, &Token::alice())
            .assert_error(404, "not_found");
    }
    assert_eq!(harness.watch_count(), 1);
}

#[test]
fn a_caller_cannot_make_a_watch_at_an_id_it_chose() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let chosen = random_id();

    let with_id = harness.post_watch(
        &Token::alice(),
        &json!({"id": chosen, "title": "Mine", "searches": [search("celebrity", CELEBRITY)]})
            .to_string(),
    );
    let patched = harness.patch_watch(
        &chosen,
        &Token::alice(),
        &body("Mine", &[search("celebrity", CELEBRITY)]),
    );
    let put = harness.call(
        "PUT",
        &format!("/watches/{chosen}"),
        Some(&Token::alice()),
        Some(&body("Mine", &[search("celebrity", CELEBRITY)])),
    );

    with_id.assert_error(400, "invalid_body");
    patched.assert_error(404, "not_found");
    put.assert_error(405, "method_not_allowed");
    assert_eq!(harness.watch_count(), 0);
    assert_eq!(harness.queue.sent.len(), 0);
    harness
        .get(&format!("/watches/{chosen}"), Some(&Token::alice()))
        .assert_error(404, "not_found");
}

#[test]
fn a_title_is_1_to_100_characters_with_no_control_character() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let searches = [search("celebrity", CELEBRITY)];

    for title in ["A".to_owned(), "a".repeat(100), "é".repeat(100)] {
        let reply = harness.post_watch(&Token::alice(), &body(&title, &searches));
        assert_eq!(reply.status(), 201, "{} characters", title.chars().count());
        assert_eq!(reply.json()["title"], title.as_str());
    }
    let made = harness.watch_count();
    for title in [
        String::new(),
        "a".repeat(101),
        "   ".to_owned(),
        "Jan\n2028".to_owned(),
        "Jan\t2028".to_owned(),
        "Jan\u{7f}2028".to_owned(),
        "Jan\u{0}2028".to_owned(),
    ] {
        let reply = harness.post_watch(&Token::alice(), &body(&title, &searches));
        reply.assert_error(400, "invalid_title");
        assert!(!reply.body().contains("2028"), "The 400 echoes the title");
    }
    assert_eq!(harness.watch_count(), made, "No refused title was stored");

    let id = harness.make_watch(&Token::alice(), "Kept", &searches);
    harness
        .patch_watch(
            &id,
            &Token::alice(),
            &json!({"title": "a".repeat(101)}).to_string(),
        )
        .assert_error(400, "invalid_title");
    harness
        .patch_watch(&id, &Token::alice(), r#"{"title": ""}"#)
        .assert_error(400, "invalid_title");
    let read = harness.get(&format!("/watches/{id}"), Some(&Token::alice()));
    assert_eq!(read.json()["title"], "Kept");
}

#[test]
fn the_searches_rules_are_each_a_400_that_holds_no_url() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let off_site = "https://www.example.com/cruises?search=nights:7";

    for (searches, code) in [
        (vec![], "no_searches"),
        (
            vec![
                search("celebrity", CELEBRITY),
                search("celebrity", CELEBRITY_OTHER),
            ],
            "two_searches_for_one_line",
        ),
        (
            vec![
                search("norwegian", NORWEGIAN),
                search("norwegian", NORWEGIAN),
            ],
            "two_searches_for_one_line",
        ),
        (
            vec![search("carnival", CELEBRITY)],
            "unsupported_cruise_line",
        ),
        (
            vec![search("Celebrity", CELEBRITY)],
            "unsupported_cruise_line",
        ),
        (vec![search("celebrity", off_site)], "invalid_search"),
        (vec![search("celebrity", NORWEGIAN)], "invalid_search"),
        (vec![search("norwegian", CELEBRITY)], "invalid_search"),
        (vec![search("celebrity", REFUSED)], "invalid_search"),
        (vec![search("celebrity", "not a URL")], "invalid_search"),
        (
            vec![search("celebrity", &format!(" {CELEBRITY}"))],
            "invalid_search",
        ),
        (
            vec![search(
                "celebrity",
                &format!("{CELEBRITY}&utm_x={}", "x".repeat(2048)),
            )],
            "invalid_search",
        ),
        (
            vec![search("celebrity", &format!("{CELEBRITY} "))],
            "invalid_search",
        ),
        (
            vec![search("celebrity", &format!("{CELEBRITY}\u{a0}"))],
            "invalid_search",
        ),
        (
            vec![search(
                "celebrity",
                &CELEBRITY.replace("https://", "http://"),
            )],
            "invalid_search",
        ),
    ] {
        let reply = harness.post_watch(&Token::alice(), &body("Refused", &searches));
        reply.assert_error(400, code);
        for url in [CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, REFUSED, off_site] {
            assert!(!reply.body().contains(url), "{code} echoes a URL");
        }
        assert!(!reply.body().contains("Refused"), "{code} echoes the title");
    }
    assert_eq!(harness.watch_count(), 0);
    assert_eq!(harness.queue.sent.len(), 0);
}

#[test]
fn one_search_for_each_line_is_allowed_and_no_count_is_limited() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());

    for number in 1..=30 {
        let url = format!(
            "https://www.celebritycruises.com/cruises?search=nights:{number}|visiting:ALAS"
        );
        harness.make_watch(
            &Token::alice(),
            &format!("Watch {number}"),
            &[search("celebrity", &url), search("norwegian", NORWEGIAN)],
        );
    }

    assert_eq!(
        listed(&harness.get("/watches", Some(&Token::alice()))).len(),
        30
    );
}

#[test]
fn a_store_that_fails_is_500_with_no_detail_and_queues_nothing() {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let id = harness.make_watch(&Token::alice(), "One", &[search("celebrity", CELEBRITY)]);
    let queued = harness.queue.sent.len();
    harness.watches.cut_off_after(0);

    let made = harness.post_watch(
        &Token::alice(),
        &body("Two", &[search("norwegian", NORWEGIAN)]),
    );
    let patched = harness.patch_watch(
        &id,
        &Token::alice(),
        &json!({"searches": [search("norwegian", NORWEGIAN)]}).to_string(),
    );
    let deleted = harness.delete_watch(&id, &Token::alice());

    for reply in [made, patched, deleted] {
        reply.assert_error(500, "internal_error");
        assert!(!reply.body().contains("cut off"));
    }
    assert_eq!(
        harness.queue.sent.len(),
        queued,
        "A failed write queues nothing"
    );
    assert_eq!(harness.watch_count(), 1);
}

#[test]
fn a_user_id_is_not_a_watch_id() {
    let mut harness = Harness::new();
    let alice: UserId = harness.login_as(&Token::alice());

    harness
        .get(&format!("/watches/{alice}"), Some(&Token::alice()))
        .assert_error(404, "not_found");
}
