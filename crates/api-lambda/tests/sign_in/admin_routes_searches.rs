//! `GET /admin/searches` (E0.9-T02-S01; D108, D147, 2, D152): every distinct search the watches
//! hold, failing first and then by search id, each with its latest check, the day it started
//! failing, its last successful day and whether its line is paused, and **nothing of whose it is**.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A search is listed once**, under the least of its URLs in byte order (D108), however many
//!   watches of however many users hold it. **A search no watch holds is not listed** (D147, 2).
//! - **A search is failing when its latest check failed** (D152). It started failing on the day of
//!   the first failed check after its last read check, or of its first check if it was never read.
//! - **The order is failing first, then by search id** (D152).
//! - **No answer holds a watch's title or id, a user's id or address** (D147, 2), whoever asks.
//! - **The route reads and writes nothing but the table's and the history's reads**: no settings
//!   are stored, and nothing is queued.

use history::SearchId;
use sailing::{CruiseLine, FailureReason};
use serde_json::{Value, json};

use crate::admin_routes_support::{
    admin, assert_holds_none, cost, day_ago, record_failed, record_read, search_json, stamp,
};
use crate::common::{Harness, Reply, Token};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, id_of};

/// A Celebrity search of Alice's that has never been checked.
pub(crate) const CELEBRITY_NEVER: &str =
    "https://www.celebritycruises.com/cruises?search=nights:5|visiting:ALAS";
/// A Celebrity search of Bob's own.
pub(crate) const CELEBRITY_BOB: &str =
    "https://www.celebritycruises.com/cruises?search=nights:11|visiting:ALAS";
/// A Celebrity search that no watch holds, though the history holds its checks.
pub(crate) const CELEBRITY_NOBODYS: &str =
    "https://www.celebritycruises.com/cruises?search=nights:13|visiting:ALAS";
/// A Norwegian search of Bob's own.
pub(crate) const NORWEGIAN_BOB: &str = "https://www.ncl.com/vacations?destinations=CARIBBEAN&dates=Feb-2028&durations=15,9-14&sort=duration_desc";

/// Titles no answer may hold, one for each watch.
const TITLES: [&str; 5] = [
    "Alice-secret-title-one",
    "Alice-secret-title-two",
    "Alice-secret-title-three",
    "Bob-secret-title-one",
    "Bob-secret-title-two",
];

/// A text of a failed check's detail, which no answer may show.
const DETAIL: &str = "Detail-text-no-answer-may-show";

/// The same search as [`CELEBRITY`], spelled with the market its adapter reads by default, and
/// after it in byte order.
fn celebrity_variant() -> String {
    format!("{CELEBRITY}&country=USA&currency=USD")
}

/// One search as the answer lists it.
#[derive(Clone)]
struct Listed {
    id: SearchId,
    line: &'static str,
    url: String,
    failing: bool,
    failing_since: Option<String>,
    last_read_day: Option<String>,
    latest: Value,
}

impl Listed {
    /// The search as `GET /admin/searches` gives it, with its line `paused` or not.
    fn json(&self, paused: bool) -> Value {
        json!({
            "id": self.id.as_str(),
            "cruiseLine": self.line,
            "url": self.url,
            "paused": paused,
            "failing": self.failing && !paused,
            "failingSince": if paused { None } else { self.failing_since.clone() },
            "lastReadDay": self.last_read_day,
            "latestCheck": self.latest,
        })
    }
}

/// A latest check that read `count` sailings, `days` ago.
fn latest_read(days: u8, count: u32) -> Value {
    json!({
        "day": day_ago(days).to_string(),
        "readAt": stamp(days, 6 * 3600 + 5 * 60 + 7),
        "outcome": "read",
        "sailings": count,
    })
}

/// A latest check that failed for `reason`, `days` ago.
fn latest_failed(days: u8, reason: &str) -> Value {
    json!({
        "day": day_ago(days).to_string(),
        "readAt": stamp(days, 7 * 3600 + 15 * 60 + 30),
        "outcome": "failed",
        "reason": reason,
    })
}

/// The instance: two users, five watches, six searches held and a seventh in the history only.
struct Rig {
    harness: Harness,
    /// The searches the watches hold, as the answer lists them (in no order).
    listed: Vec<Listed>,
    /// Everything no answer may hold: titles, addresses, the users' ids and the watches' ids.
    private: Vec<String>,
}

impl Rig {
    /// Makes the watches and records the checks.
    ///
    /// Alice's watches hold Celebrity's `CELEBRITY` with Norwegian's `NORWEGIAN`, `CELEBRITY_OTHER`,
    /// and `CELEBRITY_NEVER`; Bob's hold `CELEBRITY` spelled as a variant with `NORWEGIAN_BOB`, and
    /// `CELEBRITY_BOB`. The checks, by days ago:
    ///
    /// - `CELEBRITY` failed on 2 and 1, never read: failing since 2.
    /// - `NORWEGIAN` read on 3, failed on 1 and 0: failing since 1, last read 3.
    /// - `CELEBRITY_OTHER` read on 2 and 1: not failing, last read 1.
    /// - `CELEBRITY_NEVER` has no check.
    /// - `CELEBRITY_BOB` read on 4, failed on 3, read on 2, failed on 1: failing since 1, last read 2.
    /// - `NORWEGIAN_BOB` read today.
    /// - The search of `CELEBRITY_NOBODYS`, which no watch holds, read on 1.
    fn new() -> Self {
        let mut harness = Harness::new();
        let mut private = make_watches(&mut harness);
        record_checks(&mut harness.history);
        private.extend(["alice@example.com", "bob@example.com", "example.com"].map(str::to_owned));
        Self {
            harness,
            listed: listed(),
            private,
        }
    }

    /// The answer's searches in the order the story gives: failing first, then by search id, a
    /// paused line's search not failing (D147, 5).
    fn expected_order(&self, paused: &[&str]) -> Vec<Listed> {
        let mut listed = self.listed.clone();
        let failing = |search: &Listed| search.failing && !paused.contains(&search.line);
        listed.sort_by(|a, b| (!failing(a), &a.id).cmp(&(!failing(b), &b.id)));
        listed
    }

    /// The searches as `GET /admin/searches` is to answer them, with `paused` lines paused, which are not failing.
    fn expected(&self, paused: &[&str]) -> Value {
        let searches: Vec<Value> = self
            .expected_order(paused)
            .iter()
            .map(|listed| listed.json(paused.contains(&listed.line)))
            .collect();
        json!({"searches": searches})
    }

    /// `GET /admin/searches` as an admin who owns no watch.
    fn get(&mut self) -> Reply {
        self.harness.get("/admin/searches", Some(&stranger_admin()))
    }
}

/// Logs Alice and Bob in, makes the five watches, and gives what no answer may hold of them: the
/// titles, the users' ids and the watches' ids.
fn make_watches(harness: &mut Harness) -> Vec<String> {
    let alice = harness.login_as(&Token::alice());
    let bob = harness.login_as(&Token::bob());
    let mut private: Vec<String> = TITLES.iter().map(|title| (*title).to_owned()).collect();
    private.extend([alice.to_string(), bob.to_string()]);
    let variant = celebrity_variant();
    let watches = [
        (
            Token::alice(),
            TITLES[0],
            vec![
                search_json("celebrity", CELEBRITY),
                search_json("norwegian", NORWEGIAN),
            ],
        ),
        (
            Token::alice(),
            TITLES[1],
            vec![search_json("celebrity", CELEBRITY_OTHER)],
        ),
        (
            Token::alice(),
            TITLES[2],
            vec![search_json("celebrity", CELEBRITY_NEVER)],
        ),
        (
            Token::bob(),
            TITLES[3],
            vec![
                search_json("celebrity", &variant),
                search_json("norwegian", NORWEGIAN_BOB),
            ],
        ),
        (
            Token::bob(),
            TITLES[4],
            vec![search_json("celebrity", CELEBRITY_BOB)],
        ),
    ];
    for (token, title, searches) in watches {
        let id = harness.make_watch(&token, title, &searches);
        private.push(id);
    }
    private
}

/// Records the checks the rig's searches have.
fn record_checks(history: &mut history::MemoryStore) {
    let celebrity = id_of(CruiseLine::Celebrity, CELEBRITY);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);
    let other = id_of(CruiseLine::Celebrity, CELEBRITY_OTHER);
    let bobs = id_of(CruiseLine::Celebrity, CELEBRITY_BOB);
    let norwegian_bob = id_of(CruiseLine::Norwegian, NORWEGIAN_BOB);
    let nobodys = id_of(CruiseLine::Celebrity, CELEBRITY_NOBODYS);
    let price = cost(1, 1000);
    record_failed(history, &celebrity, 2, price, FailureReason::Challenge);
    record_failed(history, &celebrity, 1, price, FailureReason::Refused);
    record_read(history, &norwegian, CruiseLine::Norwegian, 3, price, 1);
    record_failed(history, &norwegian, 1, price, FailureReason::Refused);
    record_failed(history, &norwegian, 0, price, FailureReason::Unreachable);
    record_read(history, &other, CruiseLine::Celebrity, 2, price, 2);
    record_read(history, &other, CruiseLine::Celebrity, 1, price, 3);
    record_read(history, &bobs, CruiseLine::Celebrity, 4, price, 1);
    record_failed(history, &bobs, 3, price, FailureReason::Unreachable);
    record_read(history, &bobs, CruiseLine::Celebrity, 2, price, 2);
    record_failed(history, &bobs, 1, price, FailureReason::HttpStatus);
    record_read(history, &norwegian_bob, CruiseLine::Norwegian, 0, price, 3);
    record_read(history, &nobodys, CruiseLine::Celebrity, 1, price, 1);
}

/// The searches the watches hold, as the answer lists them.
fn listed() -> Vec<Listed> {
    let day = |days: u8| Some(day_ago(days).to_string());
    let entry = |id: SearchId,
                 line: &'static str,
                 url: &str,
                 failing_since: Option<String>,
                 last_read_day: Option<String>,
                 latest: Value| Listed {
        id,
        line,
        url: url.to_owned(),
        failing: failing_since.is_some(),
        failing_since,
        last_read_day,
        latest,
    };
    vec![
        entry(
            id_of(CruiseLine::Celebrity, CELEBRITY),
            "celebrity",
            CELEBRITY,
            day(2),
            None,
            latest_failed(1, "refused"),
        ),
        entry(
            id_of(CruiseLine::Norwegian, NORWEGIAN),
            "norwegian",
            NORWEGIAN,
            day(1),
            day(3),
            latest_failed(0, "unreachable"),
        ),
        entry(
            id_of(CruiseLine::Celebrity, CELEBRITY_OTHER),
            "celebrity",
            CELEBRITY_OTHER,
            None,
            day(1),
            latest_read(1, 3),
        ),
        entry(
            id_of(CruiseLine::Celebrity, CELEBRITY_NEVER),
            "celebrity",
            CELEBRITY_NEVER,
            None,
            None,
            Value::Null,
        ),
        entry(
            id_of(CruiseLine::Celebrity, CELEBRITY_BOB),
            "celebrity",
            CELEBRITY_BOB,
            day(1),
            day(2),
            latest_failed(1, "http_status"),
        ),
        entry(
            id_of(CruiseLine::Norwegian, NORWEGIAN_BOB),
            "norwegian",
            NORWEGIAN_BOB,
            None,
            day(0),
            latest_read(0, 3),
        ),
    ]
}

/// An admin whose user holds no watch.
fn stranger_admin() -> Token {
    Token::for_user("user_test03", Some("carol@example.com")).with("admin", json!(true))
}

/// **D152: the answer is every search the watches hold, failing first and then by search id**,
/// each with its fields, in one exact body.
#[test]
fn the_answer_lists_every_search_in_order_with_its_fields() {
    let mut rig = Rig::new();

    let reply = rig.get();

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    assert_eq!(reply.json(), rig.expected(&[]));
}

/// **The order is not the plain order of ids**: the rig's failing searches are not the first of
/// its ids, so that a list sorted by id alone does not pass the test above.
#[test]
fn the_rigs_order_differs_from_the_order_of_ids() {
    let rig = Rig::new();
    let mut by_id = rig.listed.clone();
    by_id.sort_by(|a, b| a.id.cmp(&b.id));
    let ids = |listed: &[Listed]| listed.iter().map(|l| l.id.clone()).collect::<Vec<_>>();

    assert_ne!(ids(&by_id), ids(&rig.expected_order(&[])));
    let failing = rig.expected_order(&[]).iter().filter(|l| l.failing).count();
    assert_eq!(failing, 3);
    assert!(rig.expected_order(&[])[..failing].iter().all(|l| l.failing));
}

/// **A search is listed once, under the least URL of those the watches hold** (D108): two users'
/// watches hold `CELEBRITY` under two URLs.
#[test]
fn a_search_two_watches_hold_under_two_urls_is_listed_once_with_the_least() {
    let mut rig = Rig::new();
    let variant = celebrity_variant();
    assert!(CELEBRITY < variant.as_str());
    assert_eq!(
        id_of(CruiseLine::Celebrity, &variant),
        id_of(CruiseLine::Celebrity, CELEBRITY),
        "The two spellings are one search"
    );

    let body = rig.get().json();

    let searches = body["searches"].as_array().expect("Searches");
    let celebrity: Vec<&Value> = searches
        .iter()
        .filter(|search| search["id"] == id_of(CruiseLine::Celebrity, CELEBRITY).as_str())
        .collect();
    assert_eq!(celebrity.len(), 1, "The search is listed once");
    assert_eq!(celebrity[0]["url"], CELEBRITY);
    assert_eq!(searches.len(), 6, "One entry for each distinct search");
}

/// **D147, 2: a search no watch holds is not listed**, though the history holds its checks.
#[test]
fn a_search_no_watch_holds_is_not_listed() {
    let mut rig = Rig::new();
    let nobodys = id_of(CruiseLine::Celebrity, CELEBRITY_NOBODYS);

    let reply = rig.get();

    assert!(!reply.body().contains(nobodys.as_str()));
    assert!(!reply.body().contains(CELEBRITY_NOBODYS));
}

/// **D152: a search with no check is listed, not failing, with no latest check, no last read day
/// and no failing day.**
#[test]
fn a_search_with_no_check_is_listed_with_nulls() {
    let mut rig = Rig::new();
    let never = id_of(CruiseLine::Celebrity, CELEBRITY_NEVER);

    let body = rig.get().json();

    let entry = body["searches"]
        .as_array()
        .expect("Searches")
        .iter()
        .find(|search| search["id"] == never.as_str())
        .expect("The search is listed");
    assert_eq!(entry["failing"], false);
    assert_eq!(entry["failingSince"], Value::Null);
    assert_eq!(entry["lastReadDay"], Value::Null);
    assert_eq!(entry["latestCheck"], Value::Null);
}

/// **A latest check is as `GET /sailings?watch=` gives one**, with its reason when it failed and
/// never its detail.
#[test]
fn a_latest_check_has_the_sailings_routes_shape_and_no_detail() {
    let mut rig = Rig::new();

    let reply = rig.get();

    assert!(!reply.body().contains(DETAIL));
    for search in reply.json()["searches"].as_array().expect("Searches") {
        let check = &search["latestCheck"];
        if check.is_null() {
            continue;
        }
        let mut keys: Vec<&str> = check
            .as_object()
            .expect("A check is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        match check["outcome"].as_str().expect("An outcome") {
            "read" => assert_eq!(keys, ["day", "outcome", "readAt", "sailings"]),
            "failed" => assert_eq!(keys, ["day", "outcome", "readAt", "reason"]),
            other => panic!("An outcome of {other}"),
        }
        assert!(
            check["readAt"]
                .as_str()
                .is_some_and(|text| text.ends_with('Z')),
            "readAt is RFC 3339 in UTC, as the sailings route writes it"
        );
    }
    let keys = |search: &Value| {
        let mut keys: Vec<String> = search
            .as_object()
            .expect("An object")
            .keys()
            .cloned()
            .collect();
        keys.sort_unstable();
        keys
    };
    for search in reply.json()["searches"].as_array().expect("Searches") {
        assert_eq!(
            keys(search),
            [
                "cruiseLine",
                "failing",
                "failingSince",
                "id",
                "lastReadDay",
                "latestCheck",
                "paused",
                "url"
            ]
        );
    }
}

/// **D152: `paused` is whether the search's line is in the settings' `pausedLines`**; a paused
/// line's search is not failing (D147, 5), as the next test pins.
#[test]
fn paused_is_the_settings_pausedlines_by_line() {
    let mut rig = Rig::new();
    for (paused, names) in [
        (vec![], vec![]),
        (vec![CruiseLine::Norwegian], vec!["norwegian"]),
        (vec![CruiseLine::Celebrity], vec!["celebrity"]),
        (
            vec![CruiseLine::Celebrity, CruiseLine::Norwegian],
            vec!["celebrity", "norwegian"],
        ),
    ] {
        rig.harness.set_settings(Some(7), &paused);

        let reply = rig.get();

        assert_eq!(reply.json(), rig.expected(&names), "Paused {names:?}");
    }
}

/// One history for the failing day's test: what it is, its checks as (days ago, read), oldest
/// first, then the days ago of the failing day and of the last read.
type Case = (&'static str, &'static [(u8, bool)], Option<u8>, Option<u8>);

/// **D152: the failing day is from the checks**: the first failed check after the last read, the
/// first check's day when never read, and none when the latest check read.
#[test]
fn the_failing_day_is_from_the_checks() {
    let cases: [Case; 7] = [
        // What happened, as (days ago, read), oldest first; then the failing day and last read.
        (
            "failed after a read",
            &[(3, true), (2, false), (1, false)],
            Some(2),
            Some(3),
        ),
        (
            "failed with no read ever",
            &[(4, false), (2, false)],
            Some(4),
            None,
        ),
        (
            "a read as the latest",
            &[(3, false), (2, true)],
            None,
            Some(2),
        ),
        ("a failure of one day", &[(0, false)], Some(0), None),
        (
            "failed, read and failed again",
            &[(5, true), (4, false), (3, true), (2, false), (1, false)],
            Some(2),
            Some(3),
        ),
        (
            "only reads",
            &[(2, true), (1, true), (0, true)],
            None,
            Some(0),
        ),
        (
            "a read on the day before a failure",
            &[(1, true), (0, false)],
            Some(0),
            Some(1),
        ),
    ];
    for (what, checks, since, last_read) in cases {
        let mut harness = Harness::new();
        harness.login_as(&Token::alice());
        harness.make_watch(
            &Token::alice(),
            "A watch",
            &[search_json("celebrity", CELEBRITY)],
        );
        let id = id_of(CruiseLine::Celebrity, CELEBRITY);
        for (days, read) in checks {
            if *read {
                record_read(
                    &mut harness.history,
                    &id,
                    CruiseLine::Celebrity,
                    *days,
                    cost(1, 5),
                    2,
                );
            } else {
                record_failed(
                    &mut harness.history,
                    &id,
                    *days,
                    cost(1, 5),
                    FailureReason::Refused,
                );
            }
        }

        let reply = harness.get("/admin/searches", Some(&admin()));

        let search = &reply.json()["searches"][0];
        let text = |days: Option<u8>| days.map_or(Value::Null, |d| json!(day_ago(d).to_string()));
        assert_eq!(search["failing"], since.is_some(), "{what}");
        assert_eq!(search["failingSince"], text(since), "{what}");
        assert_eq!(search["lastReadDay"], text(last_read), "{what}");
    }
}

/// **D147, 2: no answer holds a watch's title or id, a user's id or an address**, whoever asks:
/// an admin who owns nothing, and an admin who owns watches.
#[test]
fn no_answer_holds_a_title_an_owner_a_watch_id_or_an_address() {
    let mut rig = Rig::new();
    let asking = [
        ("a stranger", stranger_admin()),
        ("Alice", Token::alice().with("admin", json!(true))),
    ];
    for (who, token) in asking {
        let reply = rig.harness.get("/admin/searches", Some(&token));

        assert_eq!(reply.status(), 200, "{who}: {}", reply.body());
        assert_holds_none(reply.body(), &rig.private);
        assert!(!reply.body().contains("user_test"), "{who}");
        assert!(!reply.body().contains('@'), "{who}");
        assert!(!reply.body().to_lowercase().contains("watch"), "{who}");
        assert!(!reply.body().to_lowercase().contains("owner"), "{who}");
    }
}

/// **With no watch the list is empty**, and still a `200`.
#[test]
fn with_no_watch_the_list_is_empty() {
    let mut harness = Harness::new();

    let reply = harness.admin_get("/admin/searches");

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(reply.json(), json!({"searches": []}));
}

/// **The route stores no settings and queues nothing**: it reads the table and the history only.
#[test]
fn the_route_writes_and_queues_nothing() {
    let mut rig = Rig::new();
    let queued = rig.harness.queue.sent.len();

    rig.get();
    rig.get();

    assert_eq!(rig.harness.queue.sent.len(), queued, "A message was queued");
    assert_eq!(rig.harness.settings.item(), None, "Settings were stored");
}

/// **D147, 5: a paused line's search is paused, not failing**: it has `failing` false and no
/// `failingSince` though its latest check failed, it sorts after every failing search of the other
/// line, and its latest check and last read day are still given.
#[test]
fn a_paused_lines_failed_search_is_not_failing_and_sorts_after_the_failing_ones() {
    let mut rig = Rig::new();
    rig.harness.set_settings(Some(7), &[CruiseLine::Norwegian]);
    let norwegian = id_of(CruiseLine::Norwegian, NORWEGIAN);

    let body = rig.get().json();

    let searches = body["searches"].as_array().expect("Searches");
    let position = searches
        .iter()
        .position(|search| search["id"] == norwegian.as_str())
        .expect("The paused search is listed");
    let entry = &searches[position];
    assert_eq!(entry["paused"], true);
    assert_eq!(entry["failing"], false);
    assert_eq!(entry["failingSince"], Value::Null);
    assert_eq!(entry["latestCheck"], latest_failed(0, "unreachable"));
    assert_eq!(entry["lastReadDay"], day_ago(3).to_string());
    let failing: Vec<usize> = searches
        .iter()
        .enumerate()
        .filter(|(_, search)| search["failing"] == true)
        .map(|(at, _)| at)
        .collect();
    assert_eq!(failing, [0, 1], "The other line's two failing searches");
    assert!(
        position > 1,
        "The paused search sorts after the failing ones"
    );
    assert_eq!(body, rig.expected(&["norwegian"]));
}
