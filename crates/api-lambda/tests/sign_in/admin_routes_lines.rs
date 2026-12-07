//! `GET /admin/lines` (E0.9-T02-S01; D57, D89, D101, D147, 5, D152): each cruise line's use on the
//! function's current UTC day, whether it is paused, and the fixed caps on a read.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **Every supported line is listed, in the `sailing` crate's order**, with no check today too.
//! - **A line's `checks` are the distinct searches the watches hold, on that line, whose latest
//!   check is today's** (D152): a search whose latest check is another day's is not counted, nor
//!   is a search no watch holds. `requests` is the sum of those checks' requests.
//! - **`elapsedMs` is the sum of those checks' `elapsedMs` when every one carries it, `null` when
//!   any lacks it, and `0` with no check today** (D152).
//! - **`caps` are the adapters' own constants** (D57, D89), each tied to its constant.
//! - **The route reads no cruise line**, stores no settings and queues nothing.

use sailing::{CruiseLine, FailureReason};
use serde_json::{Value, json};

use crate::admin_routes_searches::{
    CELEBRITY_BOB, CELEBRITY_NEVER, CELEBRITY_NOBODYS, NORWEGIAN_BOB,
};
use crate::admin_routes_support::{
    TODAY_START, cost, day_ago, old_cost, record_failed, record_read, search_json,
};
use crate::common::{Harness, NOW, Token};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, id_of};

/// A Celebrity search of Bob's that no watch of Alice's holds, as the variant of `CELEBRITY`.
fn variant() -> String {
    format!("{CELEBRITY}&country=USA&currency=USD")
}

/// The caps of Celebrity's read, from its adapter's constants (D57).
fn celebrity_caps() -> Value {
    json!({"maxPages": celebrity::MAX_PAGES, "pageSize": celebrity::PAGE_SIZE})
}

/// The caps of Norwegian's read, from its adapter's constants (D89).
fn norwegian_caps() -> Value {
    json!({
        "maxRequests": norwegian::MAX_REQUESTS,
        "deadlineSeconds": norwegian::DEADLINE.as_secs(),
    })
}

/// A line's entry as the answer gives it.
fn entry(
    line: &str,
    paused: bool,
    checks: u64,
    requests: u64,
    elapsed: Value,
    caps: Value,
) -> Value {
    let mut entry = json!({
        "cruiseLine": line,
        "paused": paused,
        "checks": checks,
        "requests": requests,
    });
    entry["elapsedMs"] = elapsed;
    entry["caps"] = caps;
    entry
}

/// The answer for today, with `celebrity` and `norwegian` entries.
fn answer(celebrity: Value, norwegian: Value) -> Value {
    let mut answer = json!({"day": day_ago(0).to_string()});
    answer["lines"] = Value::Array(vec![celebrity, norwegian]);
    answer
}

/// An admin who owns no watch.
fn admin_token() -> Token {
    Token::for_user("user_test03", Some("carol@example.com")).with("admin", json!(true))
}

/// `GET /admin/lines` as an admin.
fn lines(harness: &mut Harness) -> Value {
    let reply = harness.get("/admin/lines", Some(&admin_token()));
    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    reply.json()
}

/// Makes a watch of `searches` for Alice, who is logged in once.
fn watch(harness: &mut Harness, title: &str, searches: &[(&str, &str)]) {
    let searches: Vec<Value> = searches
        .iter()
        .map(|(line, url)| search_json(line, url))
        .collect();
    harness.make_watch(&Token::alice(), title, &searches);
}

/// A harness whose Alice holds a watch of each of `searches`, one search a watch.
fn harness_holding(searches: &[(&str, &str)]) -> Harness {
    let mut harness = Harness::new();
    harness.login_as(&Token::alice());
    for (number, search) in searches.iter().enumerate() {
        watch(&mut harness, &format!("Watch {number}"), &[*search]);
    }
    harness
}

/// **The fixed `NOW` is on 2027-01-15**, the day the other tests of this file count as today.
#[test]
fn the_fixed_now_is_the_day_the_tests_call_today() {
    let into_day = i64::try_from(NOW).expect("A Unix time") - TODAY_START;

    assert!((0..86_400).contains(&into_day));
    assert_eq!(day_ago(0).to_string(), "2027-01-15");
}

/// **D152: every supported line is listed in order, with no check today**, none paused, nothing
/// counted, `0` milliseconds and the caps.
#[test]
fn every_line_is_listed_in_order_even_with_no_check_today() {
    let mut harness = Harness::new();

    let body = lines(&mut harness);

    assert_eq!(
        body,
        answer(
            entry("celebrity", false, 0, 0, json!(0), celebrity_caps()),
            entry("norwegian", false, 0, 0, json!(0), norwegian_caps()),
        )
    );
}

/// **D152: only today's latest checks are counted**, each line's distinct searches once, a failed
/// check among them, with their requests and the sum of their times.
#[test]
fn only_todays_latest_checks_are_counted_per_line() {
    let mut harness = harness_holding(&[
        ("celebrity", CELEBRITY),
        ("celebrity", CELEBRITY_OTHER),
        ("celebrity", CELEBRITY_NEVER),
        ("celebrity", CELEBRITY_BOB),
        ("norwegian", NORWEGIAN),
        ("norwegian", NORWEGIAN_BOB),
    ]);
    // The same search as CELEBRITY under another URL: one search, counted once.
    watch(&mut harness, "Variant", &[("celebrity", &variant())]);
    let history = &mut harness.history;
    // Celebrity: two searches checked today, one failed; one whose latest check was yesterday's;
    // one with no check; and a search no watch holds, checked today.
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        history,
        &celebrity,
        CruiseLine::Celebrity,
        0,
        cost(3, 1000),
        2,
    );
    let other = id_of(CruiseLine::Celebrity, CELEBRITY_OTHER);
    record_failed(history, &other, 0, cost(2, 2000), FailureReason::Refused);
    let yesterdays = id_of(CruiseLine::Celebrity, CELEBRITY_NEVER);
    record_read(
        history,
        &yesterdays,
        CruiseLine::Celebrity,
        1,
        cost(9, 9999),
        1,
    );
    let nobodys = id_of(CruiseLine::Celebrity, CELEBRITY_NOBODYS);
    record_read(
        history,
        &nobodys,
        CruiseLine::Celebrity,
        0,
        cost(7, 7777),
        1,
    );
    // Norwegian: one search read yesterday and again today, one checked today.
    let norwegian_search = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        history,
        &norwegian_search,
        CruiseLine::Norwegian,
        1,
        cost(40, 40_000),
        1,
    );
    record_read(
        history,
        &norwegian_search,
        CruiseLine::Norwegian,
        0,
        cost(4, 400),
        1,
    );
    let bobs = id_of(CruiseLine::Norwegian, NORWEGIAN_BOB);
    record_read(history, &bobs, CruiseLine::Norwegian, 0, cost(5, 700), 1);

    let body = lines(&mut harness);

    assert_eq!(
        body,
        answer(
            entry("celebrity", false, 2, 5, json!(3000), celebrity_caps()),
            entry("norwegian", false, 2, 9, json!(1100), norwegian_caps()),
        )
    );
}

/// **D152: `elapsedMs` is `null` when any of today's checks lacks it**, as every check before
/// v0.9 does, and a line whose only check today lacks it is `null` too.
#[test]
fn elapsed_is_null_when_any_check_of_today_lacks_it() {
    let mut harness = harness_holding(&[
        ("celebrity", CELEBRITY),
        ("celebrity", CELEBRITY_OTHER),
        ("norwegian", NORWEGIAN),
    ]);
    let history = &mut harness.history;
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        history,
        &celebrity,
        CruiseLine::Celebrity,
        0,
        cost(3, 1000),
        1,
    );
    let other = id_of(CruiseLine::Celebrity, CELEBRITY_OTHER);
    record_read(history, &other, CruiseLine::Celebrity, 0, old_cost(2), 1);
    let norwegian_search = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        history,
        &norwegian_search,
        CruiseLine::Norwegian,
        0,
        old_cost(6),
        1,
    );

    let body = lines(&mut harness);

    assert_eq!(
        body,
        answer(
            entry("celebrity", false, 2, 5, Value::Null, celebrity_caps()),
            entry("norwegian", false, 1, 6, Value::Null, norwegian_caps()),
        )
    );
}

/// **A check from before v0.9 that is not today's does not make the time unknown**: only today's
/// latest checks count, so an old check without `elapsedMs` yesterday leaves today's sum.
#[test]
fn a_check_without_elapsed_that_is_not_todays_does_not_blank_the_sum() {
    let mut harness = harness_holding(&[("celebrity", CELEBRITY), ("celebrity", CELEBRITY_OTHER)]);
    let history = &mut harness.history;
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        history,
        &celebrity,
        CruiseLine::Celebrity,
        0,
        cost(3, 1000),
        1,
    );
    let other = id_of(CruiseLine::Celebrity, CELEBRITY_OTHER);
    record_read(history, &other, CruiseLine::Celebrity, 1, old_cost(2), 1);

    let body = lines(&mut harness);

    assert_eq!(body["lines"][0]["checks"], 1);
    assert_eq!(body["lines"][0]["requests"], 3);
    assert_eq!(body["lines"][0]["elapsedMs"], 1000);
}

/// **D152: a day's checks are not today's when the day is another**: a line whose only checks are
/// older counts `0` checks, `0` requests and `0` milliseconds.
#[test]
fn a_line_with_only_older_checks_counts_nothing() {
    let mut harness = harness_holding(&[("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)]);
    let history = &mut harness.history;
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        history,
        &celebrity,
        CruiseLine::Celebrity,
        1,
        cost(3, 1000),
        1,
    );
    let norwegian_search = id_of(CruiseLine::Norwegian, NORWEGIAN);
    record_read(
        history,
        &norwegian_search,
        CruiseLine::Norwegian,
        2,
        old_cost(6),
        1,
    );

    let body = lines(&mut harness);

    assert_eq!(
        body,
        answer(
            entry("celebrity", false, 0, 0, json!(0), celebrity_caps()),
            entry("norwegian", false, 0, 0, json!(0), norwegian_caps()),
        )
    );
}

/// **D147, 5: `paused` is whether the line is in the settings' `pausedLines`**, and a paused
/// line's checks of today are still counted.
#[test]
fn paused_is_the_settings_pausedlines_by_line() {
    let mut harness = harness_holding(&[("celebrity", CELEBRITY), ("norwegian", NORWEGIAN)]);
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    record_read(
        &mut harness.history,
        &celebrity,
        CruiseLine::Celebrity,
        0,
        cost(3, 1000),
        1,
    );
    for (paused, celebrity_paused, norwegian_paused) in [
        (vec![], false, false),
        (vec![CruiseLine::Norwegian], false, true),
        (vec![CruiseLine::Celebrity], true, false),
        (
            vec![CruiseLine::Celebrity, CruiseLine::Norwegian],
            true,
            true,
        ),
    ] {
        harness.set_settings(Some(7), &paused);

        let body = lines(&mut harness);

        assert_eq!(
            body,
            answer(
                entry(
                    "celebrity",
                    celebrity_paused,
                    1,
                    3,
                    json!(1000),
                    celebrity_caps()
                ),
                entry(
                    "norwegian",
                    norwegian_paused,
                    0,
                    0,
                    json!(0),
                    norwegian_caps()
                ),
            ),
            "Paused {paused:?}"
        );
    }
}

/// **D57, D89: the caps are the adapters' constants**: Celebrity's pages and page size, and
/// Norwegian's requests and deadline in seconds.
#[test]
fn the_caps_are_the_adapters_constants() {
    let mut harness = Harness::new();

    let body = lines(&mut harness);

    assert_eq!(
        body["lines"][0]["caps"],
        json!({"maxPages": celebrity::MAX_PAGES, "pageSize": celebrity::PAGE_SIZE})
    );
    assert_eq!(
        body["lines"][1]["caps"],
        json!({
            "maxRequests": norwegian::MAX_REQUESTS,
            "deadlineSeconds": norwegian::DEADLINE.as_secs(),
        })
    );
}

/// **The route stores no settings and queues nothing**: it reads the table and the history only.
#[test]
fn the_route_writes_and_queues_nothing() {
    let mut harness = harness_holding(&[("celebrity", CELEBRITY)]);
    let queued = harness.queue.sent.len();

    lines(&mut harness);

    assert_eq!(harness.queue.sent.len(), queued, "A message was queued");
    assert_eq!(harness.settings.item(), None, "Settings were stored");
}
