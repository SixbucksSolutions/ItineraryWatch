//! What the pages need from the API (E0.12-T02-S03; D209, D247): `lastCheckDay` and `checksStopped`
//! on `GET /watches` and `GET /sailings?watch={id}`, each listed sailing's `changeDays` and
//! `lastChangeDay`, and each search's `lastReadDay`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **The checks have stopped only when the newest check of any unpaused search the watches hold
//!   is before yesterday**, by the function's UTC day. A failed check counts, a paused line's
//!   search does not, and no check at all is not stopped, with a `null` day.
//! - **An answer tells a caller nothing of another user's watches but that date and that flag.**
//! - **A sailing's `changeDays` are the UTC days of its changes in today and the 6 days before it**
//!   (7 days), newest first, of every kind: new, changed and removed. **Its `lastChangeDay` is
//!   its newest change's, of any age**, from its listing, and a test holds that the listing and
//!   the `CHANGE#` items agree.
//! - **A search's `lastReadDay` is what `GET /admin/searches` gives for it.**
//! - **Each route's reads are the ones `crates/README.md` says**, counted here, and the checks'
//!   reads are made at once.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use history::{
    Change, Check, CheckRecord, Listing, MemoryError, MemoryStore, Outcome, SailingIds, SearchId,
    SearchState, Store, Uuid, Version, Write,
};
use sailing::{CruiseLine, Date, Day, FailureReason, Itinerary, Port, Sailing, SailingKey};
use serde_json::{Value, json};
use store::{MemorySettingsStore, Settings, SettingsStore, StoreError};
use watch::{
    AlertState, Claim, DayResult, MemoryWatchError, MemoryWatchStore, OwnedWatch, OwnedWatchStore,
    OwnerClaim, ResultWrite, UnreadableWatch, Watch, WatchId, WatchStore, WatchWrite,
};

use crate::admin_routes_support::{
    TODAY_START, admin, day_ago, old_cost, read_at, record, record_failed, record_read,
};
use crate::common::{Harness, Reply, Token, check_every_response, request};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, id_of, search};

/// A third user's token, who never signs in.
fn carol() -> Token {
    Token::for_user("user_test03", Some("carol@example.com"))
}

/// `token` made valid at `now`, as the verifier checks `exp`, `nbf` and `iat` at the request's
/// time.
fn valid_at(token: Token, now: u64) -> Token {
    token
        .with("exp", json!(now + 60))
        .with("nbf", json!(now - 5))
        .with("iat", json!(now))
}

/// Seconds from the Unix epoch to the start of 2027-01-15 UTC, the day of the tests' `NOW`.
fn today_start() -> u64 {
    u64::try_from(TODAY_START).expect("A time after 1970")
}

/// `GET path` as `token` at `now`.
fn get_at(harness: &mut Harness, path: &str, token: Token, now: u64) -> Reply {
    let request = request("GET", path, Some(&valid_at(token, now)), None);
    let response = harness.api.handle(
        &mut harness.store,
        &mut harness.watches,
        &harness.history,
        &mut harness.queue,
        &mut harness.settings,
        &request,
        now,
    );
    check_every_response(&request, &response);
    Reply(response)
}

/// Alice, signed in, with one watch of `urls`' searches, each on its line.
fn alice_with(harness: &mut Harness, urls: &[(&str, &str)]) -> String {
    harness.login_as(&Token::alice());
    let searches: Vec<Value> = urls.iter().map(|(line, url)| search(line, url)).collect();
    harness.make_watch(&Token::alice(), "Alice's watch", &searches)
}

/// The two facts of an answer.
fn facts(body: &Value) -> (Value, Value) {
    (body["lastCheckDay"].clone(), body["checksStopped"].clone())
}

/// The routes that answer the instance's facts, for the watch `watch`.
fn routes(watch: &str) -> [String; 2] {
    ["/watches".to_owned(), format!("/sailings?watch={watch}")]
}

// The facts.

#[test]
fn the_checks_have_stopped_only_when_the_newest_check_is_before_yesterday() {
    for (checked, stopped) in [(0, false), (1, false), (2, true), (14, true)] {
        let mut harness = Harness::new();
        let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
        let id = id_of(CruiseLine::Celebrity, CELEBRITY);
        record_read(
            &mut harness.history,
            &id,
            CruiseLine::Celebrity,
            checked,
            old_cost(1),
            1,
        );

        for path in routes(&watch) {
            let body = harness.get(&path, Some(&Token::alice())).json();
            assert_eq!(
                facts(&body),
                (json!(day_ago(checked).to_string()), json!(stopped)),
                "{path}, last checked {checked} days ago"
            );
        }
    }
}

#[test]
fn the_newest_check_over_every_search_decides_not_one_old_search() {
    let mut harness = Harness::new();
    let watch = alice_with(
        &mut harness,
        &[("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)],
    );
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        &mut harness.history,
        &celebrity,
        CruiseLine::Celebrity,
        9,
        old_cost(1),
        1,
    );
    record_read(
        &mut harness.history,
        &norwegian,
        CruiseLine::Norwegian,
        1,
        old_cost(1),
        1,
    );

    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(
            facts(&body),
            (json!(day_ago(1).to_string()), json!(false)),
            "{path}"
        );
    }
}

#[test]
fn a_failed_check_counts_so_a_failing_search_never_looks_stopped() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        &mut harness.history,
        &id,
        CruiseLine::Celebrity,
        9,
        old_cost(1),
        1,
    );
    for days in [3, 2, 1, 0] {
        record_failed(
            &mut harness.history,
            &id,
            days,
            old_cost(1),
            FailureReason::Refused,
        );
    }

    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(
            facts(&body),
            (json!(day_ago(0).to_string()), json!(false)),
            "{path}"
        );
    }
}

#[test]
fn a_paused_lines_search_is_left_out_so_a_paused_line_never_looks_stopped() {
    let mut harness = Harness::new();
    let watch = alice_with(
        &mut harness,
        &[("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)],
    );
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    // Celebrity was last checked 5 days ago, and Norwegian, now paused, today.
    record_read(
        &mut harness.history,
        &celebrity,
        CruiseLine::Celebrity,
        5,
        old_cost(1),
        1,
    );
    record_read(
        &mut harness.history,
        &norwegian,
        CruiseLine::Norwegian,
        0,
        old_cost(1),
        1,
    );

    // Norwegian's search counts while its line runs, so nothing looks stopped.
    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(facts(&body), (json!(day_ago(0).to_string()), json!(false)));
    }
    // Paused, it is left out: the checks that still run are the old ones, and they have stopped.
    harness.set_settings(Some(7), &[CruiseLine::Norwegian]);
    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(
            facts(&body),
            (json!(day_ago(5).to_string()), json!(true)),
            "{path}"
        );
    }
    // Every line paused: no check counts, so nothing is stopped and there is no day.
    harness.set_settings(Some(7), &[CruiseLine::Celebrity, CruiseLine::Norwegian]);
    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(facts(&body), (Value::Null, json!(false)), "{path}");
    }
}

#[test]
fn no_check_at_all_is_not_stopped_and_has_no_day() {
    // A new instance: no watch.
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    let body = harness.get("/watches", Some(&Token::alice())).json();
    assert_eq!(body["watches"], json!([]));
    assert_eq!(facts(&body), (Value::Null, json!(false)));

    // Watches whose searches have not been checked yet.
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    for path in routes(&watch) {
        let body = harness.get(&path, Some(&Token::alice())).json();
        assert_eq!(facts(&body), (Value::Null, json!(false)), "{path}");
    }
}

#[test]
fn a_caller_with_no_user_yet_is_given_the_facts_too() {
    let mut harness = Harness::new();
    alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        &mut harness.history,
        &id,
        CruiseLine::Celebrity,
        4,
        old_cost(1),
        1,
    );

    let reply = harness.get("/watches", Some(&carol()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let body = reply.json();
    assert_eq!(body["watches"], json!([]));
    assert_eq!(facts(&body), (json!(day_ago(4).to_string()), json!(true)));
}

#[test]
fn the_day_is_utc_and_rolls_over_at_midnight() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    // The last check is of 2027-01-14.
    record_read(
        &mut harness.history,
        &id,
        CruiseLine::Celebrity,
        1,
        old_cost(1),
        1,
    );
    let stopped = |harness: &mut Harness, path: &str, now: u64| {
        let body = get_at(harness, path, Token::alice(), now).json();
        assert_eq!(body["lastCheckDay"], json!("2027-01-14"));
        body["checksStopped"].clone()
    };
    for path in routes(&watch) {
        // 2027-01-15 00:00:00 and 23:59:59: yesterday is the 14th, and the 14th is not before it.
        assert_eq!(
            stopped(&mut harness, &path, today_start()),
            json!(false),
            "{path}"
        );
        assert_eq!(
            stopped(&mut harness, &path, today_start() + 86_399),
            json!(false),
            "{path}"
        );
        // 2027-01-16 00:00:00: yesterday is the 15th, whose run did not happen.
        assert_eq!(
            stopped(&mut harness, &path, today_start() + 86_400),
            json!(true),
            "{path}"
        );
    }
}

#[test]
fn an_answer_tells_a_user_nothing_of_anothers_watches_but_the_date_and_the_flag() {
    let mut harness = Harness::new();
    let alices = alice_with(
        &mut harness,
        &[("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)],
    );
    harness.login_as(&Token::bob());
    let bobs = harness.make_watch(
        &Token::bob(),
        "Bob-only-title",
        &[search("celebrity", CELEBRITY_OTHER)],
    );
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        &mut harness.history,
        &celebrity,
        CruiseLine::Celebrity,
        1,
        old_cost(1),
        3,
    );
    record_read(
        &mut harness.history,
        &norwegian,
        CruiseLine::Norwegian,
        1,
        old_cost(1),
        2,
    );
    // Everything of Alice's that a body of Bob's or Carol's MUST NOT hold. Bob's own search is a
    // Celebrity one, so `celebrity` is held to Carol's answer alone.
    let private = vec![
        alices.clone(),
        "Alice's watch".to_owned(),
        CELEBRITY.to_owned(),
        NORWEGIAN.to_owned(),
        celebrity.as_str().to_owned(),
        norwegian.as_str().to_owned(),
        "Ship 1".to_owned(),
        "Ship 2".to_owned(),
        "norwegian".to_owned(),
    ];

    let list = harness.get("/watches", Some(&Token::bob()));
    let list_body = list.json();
    assert_eq!(
        keys_of(&list_body),
        ["checksStopped", "lastCheckDay", "watches"]
    );
    assert_eq!(list_body["watches"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        facts(&list_body),
        (json!(day_ago(1).to_string()), json!(false))
    );
    for text in &private {
        assert!(
            !list.body().contains(text.as_str()),
            "Bob's list holds {text}"
        );
    }

    let sailings = harness.get(&format!("/sailings?watch={bobs}"), Some(&Token::bob()));
    let sailings_body = sailings.json();
    assert_eq!(
        keys_of(&sailings_body),
        ["checksStopped", "lastCheckDay", "searches"]
    );
    assert_eq!(
        facts(&sailings_body),
        (json!(day_ago(1).to_string()), json!(false))
    );
    for text in &private {
        assert!(
            !sailings.body().contains(text.as_str()),
            "Bob's sailings hold {text}"
        );
    }

    // A caller with no user, no watch and no search is given the date and the flag alone.
    let carols = harness.get("/watches", Some(&carol()));
    let carols_body = carols.json();
    assert_eq!(
        keys_of(&carols_body),
        ["checksStopped", "lastCheckDay", "watches"]
    );
    assert_eq!(carols_body["watches"], json!([]));
    assert_eq!(
        facts(&carols_body),
        (json!(day_ago(1).to_string()), json!(false))
    );
    for text in private.iter().map(String::as_str).chain(["celebrity"]) {
        assert!(!carols.body().contains(text), "Carol's list holds {text}");
    }
    assert!(!carols.body().contains("Bob-only-title"));
    assert!(!carols.body().contains(&bobs));
}

/// **While an admin acts as a user (E0.12-T02-S05, D252), `GET /watches` and `GET
/// /sailings?watch={id}` answer exactly what that user gets themselves**: their watches, and the
/// instance's `lastCheckDay` and `checksStopped`, which come from every user's searches, here the
/// admin's own newer check, not the acted user's older one.
#[test]
fn while_acting_the_facts_are_the_instances_and_the_answer_is_the_acted_users_own() {
    let mut harness = Harness::new();
    harness.login_as(&admin());
    harness.make_watch(
        &admin(),
        "The admin's own",
        &[search("norwegian", NORWEGIAN)],
    );
    let bob = harness.login_as(&Token::bob());
    let bobs = harness.make_watch(&Token::bob(), "Bob's", &[search("celebrity", CELEBRITY)]);
    record_read(
        &mut harness.history,
        &id_of(CruiseLine::Norwegian, NORWEGIAN),
        CruiseLine::Norwegian,
        1,
        old_cost(1),
        2,
    );
    record_read(
        &mut harness.history,
        &id_of(CruiseLine::Celebrity, CELEBRITY),
        CruiseLine::Celebrity,
        5,
        old_cost(1),
        1,
    );

    for path in routes(&bobs) {
        let own = harness.get(&path, Some(&Token::bob()));
        let mut acting = request("GET", &path, Some(&admin()), None);
        acting.act_as = Some(bob.to_string());
        let acted = harness.send(&acting);
        assert_eq!(acted.status(), 200, "{path}: {}", acted.body());
        assert_eq!(acted.0, own.0, "{path}: the acted user's own answer");
        assert_eq!(
            facts(&acted.json()),
            (json!(day_ago(1).to_string()), json!(false)),
            "{path}: the instance's facts"
        );
        assert!(!acted.body().contains("The admin's own"), "{path}");
        assert!(!acted.body().contains(NORWEGIAN), "{path}");
    }
}

/// The names of an object's keys, sorted.
fn keys_of(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value
        .as_object()
        .expect("An object")
        .keys()
        .cloned()
        .collect();
    keys.sort_unstable();
    keys
}

/// A settings item no store may read: its `reminderDays` is text.
fn unreadable_settings() -> MemorySettingsStore {
    use aws_sdk_dynamodb::types::AttributeValue;
    use std::collections::HashMap;
    let text = |value: &str| AttributeValue::S(value.to_owned());
    MemorySettingsStore::with_item(HashMap::from([
        ("pk".to_owned(), text("SETTINGS")),
        ("sk".to_owned(), text("META")),
        ("reminderDays".to_owned(), text("often")),
        ("pausedLines".to_owned(), AttributeValue::L(Vec::new())),
    ]))
}

#[test]
fn unreadable_settings_are_a_500_and_a_watch_that_is_not_the_callers_is_still_a_404() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    harness.settings = unreadable_settings();

    for path in routes(&watch) {
        harness
            .get(&path, Some(&Token::alice()))
            .assert_error(500, "internal_error");
    }
    // A caller with no user, too.
    harness
        .get("/watches", Some(&carol()))
        .assert_error(500, "internal_error");
    // The 404 comes before the settings are read, so it tells nothing of them.
    harness
        .get(
            &format!("/sailings?watch={}", crate::common::random_id()),
            Some(&Token::alice()),
        )
        .assert_error(404, "not_found");
    harness
        .get(&format!("/sailings?watch={watch}"), Some(&Token::bob()))
        .assert_error(404, "not_found");
}

// What a sailing's days of change are.

/// Celebrity's ship number `number`, departing on 2028-01-`number + 1`, with one port called
/// `port`, so that a change of port is a changed sailing.
fn ship(number: u8, port: &str) -> Sailing {
    let departure = Date::new(2028, 1, 1 + number).expect("A real date");
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: format!("Ship {number}"),
        departure,
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Test Voyage".to_owned(),
        },
        days: vec![Day::port(
            departure,
            Port {
                name: port.to_owned(),
                arrival: None,
                departure: None,
            },
        )],
    }
}

/// Records one read of `search` made `days` days ago.
fn read(harness: &mut Harness, search: &SearchId, days: u8, sailings: Vec<Sailing>) {
    record(
        &mut harness.history,
        search,
        days,
        6 * 3600,
        old_cost(1),
        Outcome::Read(sailings),
    );
}

/// A watch of Celebrity's search whose history, by days before 2027-01-15, is:
///
/// - 14 days ago (01-01): the baseline, ships 1 to 4 (4 never changes).
/// - 7 days ago (01-08): ships 1 and 3 change. **That is the day before the window.**
/// - 6 days ago (01-09): ship 1 changes again and ship 2 is no longer listed. **The window's first
///   day.**
/// - 3 days ago (01-12): ship 5 is new.
/// - 0 days ago (01-15): ship 1 changes a third time.
fn history_of_changes(harness: &mut Harness) -> (String, SearchId) {
    let watch = alice_with(harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(
        harness,
        &id,
        14,
        vec![
            ship(1, "Nassau"),
            ship(2, "Nassau"),
            ship(3, "Nassau"),
            ship(4, "Nassau"),
        ],
    );
    read(
        harness,
        &id,
        7,
        vec![
            ship(1, "Aruba"),
            ship(2, "Nassau"),
            ship(3, "Aruba"),
            ship(4, "Nassau"),
        ],
    );
    read(
        harness,
        &id,
        6,
        vec![ship(1, "Bonaire"), ship(3, "Aruba"), ship(4, "Nassau")],
    );
    read(
        harness,
        &id,
        3,
        vec![
            ship(1, "Bonaire"),
            ship(3, "Aruba"),
            ship(4, "Nassau"),
            ship(5, "Nassau"),
        ],
    );
    read(
        harness,
        &id,
        0,
        vec![
            ship(1, "Curacao"),
            ship(3, "Aruba"),
            ship(4, "Nassau"),
            ship(5, "Nassau"),
        ],
    );
    (watch, id)
}

/// A sailing's entry in the answer, by its ship's name.
fn entry<'a>(body: &'a Value, ship: &str) -> &'a Value {
    body["searches"][0]["sailings"]
        .as_array()
        .expect("Sailings")
        .iter()
        .find(|entry| entry["ship"] == ship)
        .unwrap_or_else(|| panic!("{ship} is listed"))
}

/// The days of `entry`'s `changeDays`, as text.
fn change_days(entry: &Value) -> Vec<String> {
    entry["changeDays"]
        .as_array()
        .expect("A list of days")
        .iter()
        .map(|day| day.as_str().expect("A day").to_owned())
        .collect()
}

fn days(of: &[u8]) -> Vec<String> {
    of.iter().map(|&days| day_ago(days).to_string()).collect()
}

#[test]
fn a_sailings_change_days_are_its_last_7_utc_days_newest_first_of_every_kind() {
    let mut harness = Harness::new();
    let (watch, _) = history_of_changes(&mut harness);

    let reply = harness.get(&format!("/sailings?watch={watch}"), Some(&Token::alice()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let body = reply.json();
    // Ship 1 changed three times in the window or the day before it: today and 6 days ago count,
    // 7 days ago does not.
    assert_eq!(change_days(entry(&body, "Ship 1")), days(&[0, 6]));
    assert_eq!(
        entry(&body, "Ship 1")["lastChangeDay"],
        json!(day_ago(0).to_string())
    );
    // Ship 2 was removed on the window's first day, and is still listed in the answer, unlisted.
    assert_eq!(entry(&body, "Ship 2")["listed"], json!(false));
    assert_eq!(change_days(entry(&body, "Ship 2")), days(&[6]));
    assert_eq!(
        entry(&body, "Ship 2")["lastChangeDay"],
        json!(day_ago(6).to_string())
    );
    // Ship 3 changed only the day before the window: no day in it, and its last day of any age.
    assert_eq!(change_days(entry(&body, "Ship 3")), Vec::<String>::new());
    assert_eq!(
        entry(&body, "Ship 3")["lastChangeDay"],
        json!(day_ago(7).to_string())
    );
    // Ship 4 never changed since its baseline.
    assert_eq!(change_days(entry(&body, "Ship 4")), Vec::<String>::new());
    assert_eq!(entry(&body, "Ship 4")["lastChangeDay"], Value::Null);
    // Ship 5 is new on the 12th.
    assert_eq!(change_days(entry(&body, "Ship 5")), days(&[3]));
    assert_eq!(
        entry(&body, "Ship 5")["lastChangeDay"],
        json!(day_ago(3).to_string())
    );
}

/// The window is 7 UTC days counting today (D247): a change on today minus 6 is kept in
/// `changeDays` and one on today minus 7 is dropped, at the first and the last second of the day.
#[test]
fn a_change_on_today_minus_6_is_in_the_window_and_one_on_today_minus_7_is_out_of_it() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    // Ship 1 changes on today minus 7 only, ship 2 on today minus 6 only, ship 3 on both.
    read(
        &mut harness,
        &id,
        10,
        vec![ship(1, "Nassau"), ship(2, "Nassau"), ship(3, "Nassau")],
    );
    read(
        &mut harness,
        &id,
        7,
        vec![ship(1, "Aruba"), ship(2, "Nassau"), ship(3, "Aruba")],
    );
    read(
        &mut harness,
        &id,
        6,
        vec![ship(1, "Aruba"), ship(2, "Aruba"), ship(3, "Bonaire")],
    );
    let path = format!("/sailings?watch={watch}");
    for now in [today_start(), today_start() + 86_399] {
        let body = get_at(&mut harness, &path, Token::alice(), now).json();
        assert_eq!(
            change_days(entry(&body, "Ship 1")),
            Vec::<String>::new(),
            "{now}"
        );
        assert_eq!(change_days(entry(&body, "Ship 2")), days(&[6]), "{now}");
        assert_eq!(change_days(entry(&body, "Ship 3")), days(&[6]), "{now}");
    }
    // A day on, the change of today minus 6 is today minus 7, and is out of it too.
    let body = get_at(&mut harness, &path, Token::alice(), today_start() + 86_400).json();
    assert_eq!(change_days(entry(&body, "Ship 2")), Vec::<String>::new());
    assert_eq!(change_days(entry(&body, "Ship 3")), Vec::<String>::new());
}

#[test]
fn the_window_moves_with_the_utc_day() {
    let mut harness = Harness::new();
    let (watch, _) = history_of_changes(&mut harness);
    let path = format!("/sailings?watch={watch}");

    // 23:59:59 on the 15th: the same window as all day.
    let body = get_at(&mut harness, &path, Token::alice(), today_start() + 86_399).json();
    assert_eq!(change_days(entry(&body, "Ship 1")), days(&[0, 6]));
    // 00:00:00 on the 16th: the 9th has left it, and the 10th is its first day.
    let body = get_at(&mut harness, &path, Token::alice(), today_start() + 86_400).json();
    assert_eq!(change_days(entry(&body, "Ship 1")), days(&[0]));
    assert_eq!(change_days(entry(&body, "Ship 2")), Vec::<String>::new());
    assert_eq!(
        entry(&body, "Ship 2")["lastChangeDay"],
        json!(day_ago(6).to_string())
    );
    assert_eq!(change_days(entry(&body, "Ship 5")), days(&[3]));
    // Eight days on, the 12th has left it too.
    let body = get_at(
        &mut harness,
        &path,
        Token::alice(),
        today_start() + 9 * 86_400,
    )
    .json();
    assert_eq!(change_days(entry(&body, "Ship 5")), Vec::<String>::new());
    assert_eq!(
        entry(&body, "Ship 5")["lastChangeDay"],
        json!(day_ago(3).to_string())
    );
}

#[test]
fn the_listings_last_change_and_the_change_items_agree_on_every_sailings_days() {
    let mut harness = Harness::new();
    let (watch, id) = history_of_changes(&mut harness);

    let body = harness
        .get(&format!("/sailings?watch={watch}"), Some(&Token::alice()))
        .json();

    let changes = harness.history.changes(&id).expect("The changes read");
    assert!(changes.len() >= 5, "{} changes", changes.len());
    for number in 1..=5 {
        let sailing = ship(number, "Nassau");
        let key = sailing.key();
        let listing = harness
            .history
            .listing(&id, &key)
            .expect("The listing reads")
            .expect("A listing");
        let from_listing = listing
            .last_change
            .as_ref()
            .map(|change| change.day.to_string());
        let mut of_sailing: Vec<Date> = changes
            .iter()
            .filter(|change| change.key == key)
            .map(|change| change.day)
            .collect();
        of_sailing.sort_unstable_by(|a, b| b.cmp(a));
        let from_changes = of_sailing.first().map(ToString::to_string);
        let entry = entry(&body, &sailing.ship);
        assert_eq!(
            from_listing, from_changes,
            "{}: the two sources",
            sailing.ship
        );
        assert_eq!(
            entry["lastChangeDay"],
            json!(from_changes),
            "{}: the answer",
            sailing.ship
        );
        // The days in the window are exactly the change items from the window's first day on.
        let window: Vec<String> = of_sailing
            .iter()
            .filter(|day| **day >= day_ago(6))
            .map(ToString::to_string)
            .collect();
        assert_eq!(change_days(entry), window, "{}", sailing.ship);
    }
}

#[test]
fn a_searchs_changes_are_read_bounded_by_the_window_never_all_of_them() {
    let mut harness = Harness::new();
    let (watch, _) = history_of_changes(&mut harness);
    let counted = CountedHistory::of(std::mem::take(&mut harness.history));

    let request = request(
        "GET",
        &format!("/sailings?watch={watch}"),
        Some(&Token::alice()),
        None,
    );
    let response = harness.api.handle(
        &mut harness.store,
        &mut harness.watches,
        &counted,
        &mut harness.queue,
        &mut harness.settings,
        &request,
        crate::common::NOW,
    );

    assert_eq!(response.status, 200, "{}", response.body);
    // The one read of the changes is the bounded one, never the search's whole history of them.
    assert_eq!(counted.changes_since.load(Ordering::SeqCst), 1);
    assert_eq!(counted.changes.load(Ordering::SeqCst), 0);
}

/// **A changed sailing's one read of its versions is the bounded range from the oldest version its
/// changes in the window name** (E0.12-T04-S01, D269), and no request is added: each listed
/// sailing still has one read of its versions. In `history_of_changes`, ship 1 changed on the
/// window's first day (versions 2 to 3) and today (3 to 4), so it reads versions 2 to 4; ship 5,
/// new, reads its version 1; ships 2 (removed), 3 (changed before the window) and 4 read their
/// latest alone. That is 7 items where 5 were read before.
#[test]
fn a_changed_sailings_version_read_is_the_range_from_its_oldest_needed_version() {
    let mut harness = Harness::new();
    let (watch, _) = history_of_changes(&mut harness);
    let counted = CountedHistory::of(std::mem::take(&mut harness.history));

    let request = request(
        "GET",
        &format!("/sailings?watch={watch}"),
        Some(&Token::alice()),
        None,
    );
    let response = harness.api.handle(
        &mut harness.store,
        &mut harness.watches,
        &counted,
        &mut harness.queue,
        &mut harness.settings,
        &request,
        crate::common::NOW,
    );

    assert_eq!(response.status, 200, "{}", response.body);
    let body: Value = serde_json::from_str(&response.body).expect("JSON");
    let listed = body["searches"][0]["sailings"]
        .as_array()
        .expect("Sailings")
        .len();
    assert_eq!(listed, 5);
    // One read of its versions a listed sailing: no request is added.
    assert_eq!(
        count(&counted.latest_versions) + count(&counted.versions_from),
        listed
    );
    assert_eq!(count(&counted.versions_from), 2, "Ships 1 and 5");
    assert_eq!(count(&counted.latest_versions), 3, "Ships 2, 3 and 4");
    assert_eq!(
        count(&counted.versions_from_items),
        3 + 1,
        "Ship 1's versions 2 to 4, and ship 5's version 1"
    );
    // Never every version of a sailing, and never one version at a time.
    assert_eq!(count(&counted.versions), 0);
    assert_eq!(count(&counted.version), 0);
    // The latest version is still the newest of them.
    assert_eq!(entry(&body, "Ship 1")["latestVersion"], json!(4));
    assert_eq!(entry(&body, "Ship 5")["latestVersion"], json!(1));
    assert_eq!(entry(&body, "Ship 3")["latestVersion"], json!(2));
}

// A change a cut-off check left pending (D251).

/// `now` at 06:00 UTC, `days` days before 2027-01-15.
fn morning(days: u64) -> u64 {
    today_start() - days * 86_400 + 6 * 3600
}

/// Records, in `harness`, the check of `id` for `days` days ago that read `sailings`, **cut off
/// right after its listings' write**: the sailings' new versions and their listings are stored,
/// and neither their `CHANGE#` items nor the check item, which come last. The cut-off point is
/// found, not assumed, so that a change in the order of a check's writes is caught here.
fn cut_off_after_the_listings(
    harness: &mut Harness,
    id: &SearchId,
    days: u8,
    sailings: &[Sailing],
) {
    for writes in 0..32 {
        let mut trial = harness.history.clone();
        trial.cut_off_after(writes);
        let check = Check {
            day: day_ago(days),
            read_at: read_at(days, 6 * 3600),
            requests: 1,
            elapsed_ms: Some(1),
            outcome: Outcome::Read(sailings.to_vec()),
        };
        let cut = history::record_check(&mut trial, id, &check).is_err();
        trial.reconnect();
        let listed_on_the_day = sailings.iter().all(|sailing| {
            trial
                .listing(id, &sailing.key())
                .expect("A listing reads")
                .and_then(|listing| listing.last_change)
                .is_some_and(|change| change.day == day_ago(days))
        });
        let changes = trial.changes(id).expect("The changes read");
        let unfinished = trial.check(id, day_ago(days)).expect("Reads").is_none()
            && changes.iter().all(|change| change.day != day_ago(days));
        if cut && listed_on_the_day && unfinished {
            harness.history = trial;
            return;
        }
    }
    panic!("No cut-off leaves a listing with a change and no change item");
}

#[test]
fn a_change_a_cut_off_check_left_pending_is_no_last_change_day_inside_the_window() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    // Ship 2 changes for the first time on 01-10 (5 days ago), and that check is cut off after the
    // listing: ship 2's listing says it changed on 01-10, and no change item says so.
    read(&mut harness, &id, 14, vec![ship(2, "Nassau")]);
    cut_off_after_the_listings(&mut harness, &id, 5, &[ship(2, "Aruba")]);
    let key = ship(2, "Aruba").key();
    let listing = harness
        .history
        .listing(&id, &key)
        .expect("Reads")
        .expect("Listed");
    assert_eq!(
        listing.last_change.map(|change| change.day),
        Some(day_ago(5))
    );
    assert_eq!(harness.history.changes(&id).expect("Reads"), Vec::new());

    // Inside the window, on 01-11: the listing's day is pending, and the two fields agree.
    let path = format!("/sailings?watch={watch}");
    let body = get_at(&mut harness, &path, Token::alice(), morning(4)).json();
    assert_eq!(change_days(entry(&body, "Ship 2")), Vec::<String>::new());
    assert_eq!(entry(&body, "Ship 2")["lastChangeDay"], Value::Null);
}

/// The reviewer's case (D251): a change committed on 01-08, a check on 01-10 cut off after the
/// listing's write, and a read on 01-12 with no net change, which retracts the pending change.
fn committed_then_cut_off_then_retracted(harness: &mut Harness) -> String {
    let watch = alice_with(harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(harness, &id, 14, vec![ship(1, "Nassau")]);
    read(harness, &id, 7, vec![ship(1, "Aruba")]);
    cut_off_after_the_listings(harness, &id, 5, &[ship(1, "Bonaire")]);
    read(harness, &id, 3, vec![ship(1, "Aruba")]);
    watch
}

#[test]
fn a_committed_change_stays_the_last_change_day_while_it_is_in_the_window() {
    let mut harness = Harness::new();
    let watch = committed_then_cut_off_then_retracted(&mut harness);
    let path = format!("/sailings?watch={watch}");

    // 01-08 is in the window of every day to 01-14, where it is the one change item.
    for days in [4, 3, 2, 1] {
        let body = get_at(&mut harness, &path, Token::alice(), morning(days)).json();
        let ship = entry(&body, "Ship 1");
        assert_eq!(
            change_days(ship),
            vec![day_ago(7).to_string()],
            "{days} days ago"
        );
        assert_eq!(
            ship["lastChangeDay"],
            json!(day_ago(7).to_string()),
            "{days} days ago"
        );
    }
}

/// **The known gap, outside the window** (D251; `crates/history/src/compare.rs` lines 333 to
/// 337): the retraction dropped the listing's committed change, so on 01-15, past the window of
/// 01-08, the change reads none. This test holds what is documented, and MUST be changed with
/// `compare`, which a later card fixes.
#[test]
fn a_committed_change_past_the_window_reads_none_after_a_retraction_as_documented() {
    let mut harness = Harness::new();
    let watch = committed_then_cut_off_then_retracted(&mut harness);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    let listing = harness
        .history
        .listing(&id, &ship(1, "Aruba").key())
        .expect("Reads")
        .expect("Listed");
    assert_eq!(listing.last_change, None);

    let body = harness
        .get(&format!("/sailings?watch={watch}"), Some(&Token::alice()))
        .json();

    assert_eq!(change_days(entry(&body, "Ship 1")), Vec::<String>::new());
    assert_eq!(entry(&body, "Ship 1")["lastChangeDay"], Value::Null);
}

#[test]
fn a_listings_change_older_than_the_window_is_the_last_change_day_when_none_is_in_it() {
    let mut harness = Harness::new();
    let watch = alice_with(&mut harness, &[("celebrity", CELEBRITY)]);
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(&mut harness, &id, 14, vec![ship(1, "Nassau")]);
    read(&mut harness, &id, 12, vec![ship(1, "Aruba")]);

    let body = harness
        .get(&format!("/sailings?watch={watch}"), Some(&Token::alice()))
        .json();

    assert_eq!(change_days(entry(&body, "Ship 1")), Vec::<String>::new());
    assert_eq!(
        entry(&body, "Ship 1")["lastChangeDay"],
        json!(day_ago(12).to_string())
    );
}

// A search's last read day.

/// Records the checks of the search `url` on `line`, each a day count before today and whether it
/// read or failed, oldest first.
fn checks_of(history: &mut MemoryStore, line: CruiseLine, url: &str, checks: &[(u8, bool)]) {
    let id = id_of(line, url);
    for &(days, read) in checks {
        if read {
            record_read(history, &id, line, days, old_cost(1), 1);
        } else {
            record_failed(history, &id, days, old_cost(1), FailureReason::Refused);
        }
    }
}

#[test]
fn a_searchs_last_read_day_is_what_the_admin_routes_give() {
    let never_checked = "https://www.celebritycruises.com/cruises?search=nights:5|visiting:ALAS";
    let never_read = "https://www.celebritycruises.com/cruises?search=nights:11|visiting:ALAS";
    for paused in [false, true] {
        let mut harness = Harness::new();
        harness.login_as(&Token::alice());
        let watches: Vec<String> = [
            (
                "Both",
                vec![("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)],
            ),
            ("Other", vec![("celebrity", CELEBRITY_OTHER)]),
            ("Never", vec![("celebrity", never_checked)]),
            ("Failing", vec![("celebrity", never_read)]),
        ]
        .into_iter()
        .map(|(title, searches)| {
            let searches: Vec<Value> = searches
                .into_iter()
                .map(|(line, url)| search(line, url))
                .collect();
            harness.make_watch(&Token::alice(), title, &searches)
        })
        .collect();
        let history = &mut harness.history;
        let (celebrity, norwegian) = (CruiseLine::Celebrity, CruiseLine::Norwegian);
        // Read twice: its latest check is its latest read one.
        checks_of(history, celebrity, CELEBRITY, &[(3, true), (1, true)]);
        // Read, then failed twice: its latest read check is behind its latest check.
        checks_of(
            history,
            norwegian,
            NORWEGIAN,
            &[(4, true), (2, false), (1, false)],
        );
        // Read, then failed today.
        checks_of(
            history,
            celebrity,
            CELEBRITY_OTHER,
            &[(5, true), (0, false)],
        );
        // Only ever refused.
        checks_of(history, celebrity, never_read, &[(2, false), (1, false)]);
        if paused {
            harness.set_settings(Some(7), &[norwegian]);
        }

        let admin_searches = harness.get("/admin/searches", Some(&admin())).json();
        let of_admin = |url: &str| -> Value {
            admin_searches["searches"]
                .as_array()
                .expect("Searches")
                .iter()
                .find(|search| search["url"] == url)
                .unwrap_or_else(|| panic!("{url} is listed"))["lastReadDay"]
                .clone()
        };
        let mut seen = 0;
        for watch in &watches {
            let body = harness
                .get(&format!("/sailings?watch={watch}"), Some(&Token::alice()))
                .json();
            for search in body["searches"].as_array().expect("Searches") {
                let url = search["url"].as_str().expect("A URL");
                assert_eq!(
                    search["lastReadDay"],
                    of_admin(url),
                    "{url}, paused {paused}"
                );
                seen += 1;
            }
        }
        assert_eq!(seen, 5);
        // And the days themselves, so that the two cannot agree by both being wrong.
        let day = |days: u8| json!(day_ago(days).to_string());
        assert_eq!(of_admin(CELEBRITY), day(1));
        assert_eq!(of_admin(NORWEGIAN), day(4));
        assert_eq!(of_admin(CELEBRITY_OTHER), day(5));
        assert_eq!(of_admin(never_checked), Value::Null);
        assert_eq!(of_admin(never_read), Value::Null);
    }
}

// The reads, counted, and made at once.

/// A history that counts the reads a route makes, and naps in each latest check, so that reads
/// made one after another take their sum and reads made at once do not.
struct CountedHistory {
    inner: MemoryStore,
    latest_check: AtomicUsize,
    checks: AtomicUsize,
    listings: AtomicUsize,
    changes: AtomicUsize,
    changes_since: AtomicUsize,
    /// The sailings whose latest version was read (`Store::latest_versions`): one `Query` each.
    latest_versions: AtomicUsize,
    /// The calls of `Store::versions_from`: one bounded `Query` each.
    versions_from: AtomicUsize,
    /// The versions those calls gave: the items their `Query`s touched.
    versions_from_items: AtomicUsize,
    /// The calls of `Store::versions` and of `Store::version`, which the route never makes.
    versions: AtomicUsize,
    version: AtomicUsize,
    running: AtomicUsize,
    most: AtomicUsize,
    nap: Duration,
}

impl CountedHistory {
    fn of(inner: MemoryStore) -> Self {
        Self::napping(inner, Duration::ZERO)
    }

    fn napping(inner: MemoryStore, nap: Duration) -> Self {
        Self {
            inner,
            latest_check: AtomicUsize::new(0),
            checks: AtomicUsize::new(0),
            listings: AtomicUsize::new(0),
            changes: AtomicUsize::new(0),
            changes_since: AtomicUsize::new(0),
            latest_versions: AtomicUsize::new(0),
            versions_from: AtomicUsize::new(0),
            versions_from_items: AtomicUsize::new(0),
            versions: AtomicUsize::new(0),
            version: AtomicUsize::new(0),
            running: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            nap,
        }
    }
}

fn count(counter: &AtomicUsize) -> usize {
    counter.load(Ordering::SeqCst)
}

impl Store for CountedHistory {
    type Error = MemoryError;

    fn search_state(&self, search: &SearchId) -> Result<SearchState, MemoryError> {
        self.inner.search_state(search)
    }

    fn listing(&self, search: &SearchId, key: &SailingKey) -> Result<Option<Listing>, MemoryError> {
        self.inner.listing(search, key)
    }

    fn listings(
        &self,
        search: &SearchId,
    ) -> Result<std::collections::BTreeMap<SailingKey, Listing>, MemoryError> {
        self.listings.fetch_add(1, Ordering::SeqCst);
        self.inner.listings(search)
    }

    fn latest_check(&self, search: &SearchId) -> Result<Option<CheckRecord>, MemoryError> {
        self.latest_check.fetch_add(1, Ordering::SeqCst);
        let running = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(running, Ordering::SeqCst);
        thread::sleep(self.nap);
        self.running.fetch_sub(1, Ordering::SeqCst);
        self.inner.latest_check(search)
    }

    fn latest_versions(
        &self,
        keys: &[SailingKey],
    ) -> Result<std::collections::BTreeMap<SailingKey, Version>, MemoryError> {
        self.latest_versions.fetch_add(keys.len(), Ordering::SeqCst);
        self.inner.latest_versions(keys)
    }

    fn version(&self, key: &SailingKey, number: u32) -> Result<Option<Version>, MemoryError> {
        self.version.fetch_add(1, Ordering::SeqCst);
        self.inner.version(key, number)
    }

    fn check(&self, search: &SearchId, day: Date) -> Result<Option<CheckRecord>, MemoryError> {
        self.inner.check(search, day)
    }

    fn put(&mut self, search: &SearchId, write: &Write) -> Result<(), MemoryError> {
        self.inner.put(search, write)
    }

    fn put_check_if_absent(
        &mut self,
        search: &SearchId,
        check: &CheckRecord,
    ) -> Result<bool, MemoryError> {
        self.inner.put_check_if_absent(search, check)
    }

    fn checks(&self, search: &SearchId) -> Result<Vec<CheckRecord>, MemoryError> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        self.inner.checks(search)
    }

    fn changes(&self, search: &SearchId) -> Result<Vec<Change>, MemoryError> {
        self.changes.fetch_add(1, Ordering::SeqCst);
        self.inner.changes(search)
    }

    fn changes_since(&self, search: &SearchId, first: Date) -> Result<Vec<Change>, MemoryError> {
        self.changes_since.fetch_add(1, Ordering::SeqCst);
        self.inner.changes_since(search, first)
    }

    fn versions(&self, key: &SailingKey) -> Result<Vec<Version>, MemoryError> {
        self.versions.fetch_add(1, Ordering::SeqCst);
        self.inner.versions(key)
    }

    fn versions_from(&self, key: &SailingKey, first: u32) -> Result<Vec<Version>, MemoryError> {
        self.versions_from.fetch_add(1, Ordering::SeqCst);
        let versions = self.inner.versions_from(key, first)?;
        self.versions_from_items
            .fetch_add(versions.len(), Ordering::SeqCst);
        Ok(versions)
    }
}

impl SailingIds for CountedHistory {
    fn sailing_id(&self, key: &SailingKey) -> Result<Option<Uuid>, MemoryError> {
        self.inner.sailing_id(key)
    }

    fn sailing_lookup(&self, id: Uuid) -> Result<Option<SailingKey>, MemoryError> {
        self.inner.sailing_lookup(id)
    }
}

/// Watches that count the reads of the whole `WATCHES` partition and of one owned watch.
#[derive(Default)]
struct CountedWatches {
    inner: MemoryWatchStore,
    all: AtomicUsize,
    owned: AtomicUsize,
}

impl WatchStore for CountedWatches {
    type Error = MemoryWatchError;

    fn watches(&self) -> Result<Vec<Result<Watch, UnreadableWatch>>, MemoryWatchError> {
        self.all.fetch_add(1, Ordering::SeqCst);
        self.inner.watches()
    }

    fn claim_day(
        &mut self,
        watch: &WatchId,
        day: Date,
        claimed_at: history::UtcSeconds,
    ) -> Result<Claim, MemoryWatchError> {
        self.inner.claim_day(watch, day, claimed_at)
    }

    fn record_result(
        &mut self,
        watch: &WatchId,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, MemoryWatchError> {
        self.inner.record_result(watch, day, result)
    }

    fn claim_owner_day(
        &mut self,
        day: Date,
        claimed_at: history::UtcSeconds,
    ) -> Result<OwnerClaim, MemoryWatchError> {
        self.inner.claim_owner_day(day, claimed_at)
    }

    fn record_owner_result(
        &mut self,
        day: Date,
        result: &DayResult,
    ) -> Result<ResultWrite, MemoryWatchError> {
        self.inner.record_owner_result(day, result)
    }

    fn alert_state(&self, search: &SearchId) -> Result<Option<AlertState>, MemoryWatchError> {
        self.inner.alert_state(search)
    }

    fn put_alert_state(
        &mut self,
        search: &SearchId,
        state: &AlertState,
    ) -> Result<(), MemoryWatchError> {
        self.inner.put_alert_state(search, state)
    }
}

impl OwnedWatchStore for CountedWatches {
    fn owned_watch(
        &self,
        owner: Uuid,
        id: &WatchId,
    ) -> Result<Option<OwnedWatch>, MemoryWatchError> {
        self.owned.fetch_add(1, Ordering::SeqCst);
        self.inner.owned_watch(owner, id)
    }

    fn put_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, MemoryWatchError> {
        self.inner.put_owned_watch(watch)
    }

    fn replace_owned_watch(&mut self, watch: &OwnedWatch) -> Result<WatchWrite, MemoryWatchError> {
        self.inner.replace_owned_watch(watch)
    }

    fn delete_owned_watch(
        &mut self,
        owner: Uuid,
        id: &WatchId,
    ) -> Result<WatchWrite, MemoryWatchError> {
        self.inner.delete_owned_watch(owner, id)
    }
}

/// Settings that count each read.
struct CountedSettings {
    inner: MemorySettingsStore,
    reads: AtomicUsize,
}

impl SettingsStore for CountedSettings {
    type Error = StoreError;

    fn settings(&self) -> Result<Settings, StoreError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.settings()
    }

    fn put_settings(&mut self, settings: &Settings) -> Result<(), StoreError> {
        self.inner.put_settings(settings)
    }
}

/// The instance the read counts are made over: Alice's watch of Celebrity's and Norwegian's
/// searches, her other watches of seven more searches (so that nine are held by her), and Bob's
/// watch of a tenth. Celebrity's search was read today, Norwegian's was read 3 days ago and
/// failed yesterday.
struct Counted {
    harness: Harness,
    history: CountedHistory,
    watches: CountedWatches,
    settings: CountedSettings,
    both: String,
}

fn counted(nap: Duration, paused: &[CruiseLine]) -> Counted {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    harness.login_as(&Token::bob());
    let both = harness.make_watch(
        &Token::alice(),
        "Both",
        &[
            search("celebrity", CELEBRITY),
            search("norwegian", NORWEGIAN),
        ],
    );
    for nights in 20..27 {
        let url = format!(
            "https://www.celebritycruises.com/cruises?search=nights:{nights}|visiting:ALAS"
        );
        harness.make_watch(&Token::alice(), "More", &[search("celebrity", &url)]);
    }
    harness.make_watch(
        &Token::bob(),
        "Bob's",
        &[search("celebrity", CELEBRITY_OTHER)],
    );
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        &mut harness.history,
        &celebrity,
        CruiseLine::Celebrity,
        0,
        old_cost(1),
        2,
    );
    record_read(
        &mut harness.history,
        &norwegian,
        CruiseLine::Norwegian,
        3,
        old_cost(1),
        1,
    );
    record_failed(
        &mut harness.history,
        &norwegian,
        1,
        old_cost(1),
        FailureReason::Refused,
    );
    harness.set_settings(Some(7), paused);
    let history = CountedHistory::napping(std::mem::take(&mut harness.history), nap);
    let watches = CountedWatches {
        inner: std::mem::replace(&mut harness.watches, MemoryWatchStore::new()),
        ..CountedWatches::default()
    };
    let settings = CountedSettings {
        inner: std::mem::replace(&mut harness.settings, MemorySettingsStore::new()),
        reads: AtomicUsize::new(0),
    };
    Counted {
        harness,
        history,
        watches,
        settings,
        both,
    }
}

impl Counted {
    /// `GET path` as Alice.
    fn get(&mut self, path: &str) -> Reply {
        self.get_as(path, &Token::alice())
    }

    /// `GET path` as `token`.
    fn get_as(&mut self, path: &str, token: &Token) -> Reply {
        let request = request("GET", path, Some(token), None);
        let response = self.harness.api.handle(
            &mut self.harness.store,
            &mut self.watches,
            &self.history,
            &mut self.harness.queue,
            &mut self.settings,
            &request,
            crate::common::NOW,
        );
        check_every_response(&request, &response);
        Reply(response)
    }
}

/// The count of distinct searches the instance holds: Alice's nine and Bob's one.
const SEARCHES: usize = 10;

#[test]
fn a_404_of_the_sailings_reads_none_of_the_instance_and_no_ones_watches() {
    let mut instance = counted(Duration::ZERO, &[]);
    let alices = instance.both.clone();
    // A free id, a malformed one, and Alice's watch asked by Bob: each the one 404 (D113).
    for (path, token) in [
        (
            format!("/sailings?watch={}", crate::common::random_id()),
            Token::alice(),
        ),
        ("/sailings?watch=not-an-id".to_owned(), Token::alice()),
        (format!("/sailings?watch={alices}"), Token::bob()),
    ] {
        instance
            .get_as(&path, &token)
            .assert_error(404, "not_found");
    }
    // The 404 comes before the `WATCHES` query, the settings and every history read.
    assert_eq!(count(&instance.watches.all), 0, "No query of the watches");
    assert_eq!(
        count(&instance.settings.reads),
        0,
        "No read of the settings"
    );
    for read in [
        &instance.history.latest_check,
        &instance.history.checks,
        &instance.history.listings,
        &instance.history.changes,
        &instance.history.changes_since,
        &instance.history.latest_versions,
        &instance.history.versions_from,
        &instance.history.versions,
        &instance.history.version,
    ] {
        assert_eq!(count(read), 0, "No read of the history");
    }
}

#[test]
fn the_watches_reads_are_the_user_the_one_query_the_settings_and_each_searchs_latest_check() {
    let mut instance = counted(Duration::ZERO, &[]);

    let reply = instance.get("/watches");

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(count(&instance.watches.all), 1, "One query of the watches");
    assert_eq!(count(&instance.watches.owned), 0);
    assert_eq!(
        count(&instance.settings.reads),
        1,
        "One read of the settings"
    );
    assert_eq!(
        count(&instance.history.latest_check),
        SEARCHES,
        "A latest check each"
    );
    for other in [
        &instance.history.checks,
        &instance.history.listings,
        &instance.history.changes,
        &instance.history.changes_since,
        &instance.history.latest_versions,
        &instance.history.versions_from,
    ] {
        assert_eq!(count(other), 0);
    }

    // A paused line's search is not read.
    let mut instance = counted(Duration::ZERO, &[CruiseLine::Norwegian]);
    instance.get("/watches").json();
    assert_eq!(count(&instance.history.latest_check), SEARCHES - 1);
    assert_eq!(count(&instance.watches.all), 1);
}

#[test]
fn the_sailings_reads_add_the_watch_and_each_of_its_searchs_own_reads() {
    let mut instance = counted(Duration::ZERO, &[]);
    let path = format!("/sailings?watch={}", instance.both);

    let reply = instance.get(&path);

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(count(&instance.watches.owned), 1, "The watch");
    assert_eq!(count(&instance.watches.all), 1, "One query of the watches");
    assert_eq!(count(&instance.settings.reads), 1);
    // The two searches' latest checks are those the instance's facts read: no second read.
    assert_eq!(count(&instance.history.latest_check), SEARCHES);
    // Norwegian's latest check failed, so its checks are read whole to find its last read one.
    assert_eq!(count(&instance.history.checks), 1);
    assert_eq!(count(&instance.history.listings), 2, "A listing each");
    assert_eq!(
        count(&instance.history.changes_since),
        2,
        "A bounded read of changes each"
    );
    assert_eq!(count(&instance.history.changes), 0);
    // One read of its versions a listed sailing, Celebrity's two and Norwegian's one, and since
    // none changed in the window, each its latest version alone (E0.12-T04-S01, D269).
    assert_eq!(
        count(&instance.history.latest_versions),
        3,
        "A latest version each"
    );
    assert_eq!(count(&instance.history.versions_from), 0);
    assert_eq!(count(&instance.history.versions), 0);
    assert_eq!(count(&instance.history.version), 0);
    let body = reply.json();
    let norwegian = body["searches"]
        .as_array()
        .expect("Searches")
        .iter()
        .find(|search| search["cruiseLine"] == "norwegian")
        .expect("Norwegian's search");
    assert_eq!(norwegian["lastReadDay"], json!(day_ago(3).to_string()));

    // A paused line's search was not read for the facts, so its own latest check is read.
    let mut instance = counted(Duration::ZERO, &[CruiseLine::Norwegian]);
    let path = format!("/sailings?watch={}", instance.both);
    instance.get(&path);
    assert_eq!(count(&instance.history.latest_check), SEARCHES - 1 + 1);
    assert_eq!(count(&instance.history.checks), 1);
}

#[test]
fn a_latest_check_that_was_read_costs_no_read_of_all_the_checks() {
    let mut instance = counted(Duration::ZERO, &[]);
    // Make Norwegian's latest check a read one.
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    let path = format!("/sailings?watch={}", instance.both);
    // Cut Norwegian's failed check out, by replacing its search's history with a read of today.
    let mut fresh = MemoryStore::new();
    record_read(
        &mut fresh,
        &norwegian,
        CruiseLine::Norwegian,
        0,
        old_cost(1),
        1,
    );
    instance.history = CountedHistory::of(fresh);

    let reply = instance.get(&path);

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(count(&instance.history.checks), 0);
}

#[test]
fn the_latest_checks_are_read_at_once_and_never_more_than_8_at_a_time() {
    let nap = Duration::from_millis(40);
    let mut instance = counted(nap, &[]);
    let started = std::time::Instant::now();

    let reply = instance.get("/watches");

    let took = started.elapsed();
    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(count(&instance.history.latest_check), SEARCHES);
    let most = count(&instance.history.most);
    assert!(most > 1, "The reads ran one after another");
    assert!(most <= 8, "{most} reads ran at once");
    // Ten reads of 40 milliseconds one after another take at least 400.
    assert!(took < Duration::from_millis(400), "The reads took {took:?}");
}
