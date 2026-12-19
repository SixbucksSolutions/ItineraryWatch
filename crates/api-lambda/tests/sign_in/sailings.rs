//! The sailing routes (E0.8-T01-S02, E0.8-T06-S01; D75, D76, D104, D108, D113, D120, D125,
//! D143): `GET /sailings/{id}?user={id}` and `GET /sailings?watch={id}`, over memory stores seeded
//! through `history::record_check`.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **A sailing's page is read by its id** (D143), the `UUIDv4` the history gave it when a check
//!   first listed it, and its answer names that id. Every sailing of `GET /sailings?watch=` names
//!   its id too, or `null` when it has none.
//! - **Two users never cross**, on both routes and both ways: a sailing is readable only through a
//!   search one of the caller's own watches holds, and a watch is listable only by its owner.
//! - **A removed listing is still readable**, with `listed: false` and its spans.
//! - **Every record that is not the caller's gives one 404**, identical to any other the API gives
//!   for a missing record (D113): its status, its headers and its body. A malformed id, a free
//!   id, an id whose lookup the id item does not name, and the old
//!   `/sailings/{line}/{ship}/{date}` path each get it, with no redirect.
//! - **The sailing's answer is `private` with a `max-age` to the next 12:00:00 UTC**, and every
//!   other answer stays `private, no-store`.
//! - **No body holds an address**, and no body holds a user's id.
//! - **A sailing's path takes `?user=<the caller's own id>`** (D125): [`Rig`] adds it for Alice's
//!   and Bob's sailing requests that hold no query of their own, and `Rig::get_exact` sends a
//!   target as it is, for the tests of the query itself.
//! - **The path the summary's link names opens the page** (D143): `summary::WebOrigin::sailing_url`
//!   names the sailing's id, whatever its ship's name holds.
//! - **One search under two URLs shows the least of the caller's own** (D108), and each user only
//!   their own URL.

use std::collections::BTreeMap;

use account::UserId;
use api_lambda::{ApiRequest, ApiResponse};
use history::{
    Check, Listing, MemoryStore, Outcome, SailingIdStore, SailingIds, SearchId, Span, Store,
    UtcSeconds, Uuid, Write, ensure_sailing_id, record_check,
};
use sailing::{
    CruiseLine, Date, Day, Failure, FailureReason, Itinerary, Port, Sailing, SailingKey,
};
use serde_json::{Value, json};
use watch::WatchStore;

use crate::common::{ALICE_SUBJECT, BOB_SUBJECT, Harness, NOW, Reply, Token, other_key, random_id};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, NORWEGIAN, id_of, search, v06_watch};

/// Bob's own search: a Celebrity search that no watch of Alice's holds.
const CELEBRITY_BOB: &str =
    "https://www.celebritycruises.com/cruises?search=nights:11|visiting:ALAS";
/// A Celebrity search of Alice's that has never been checked.
const CELEBRITY_NEVER: &str =
    "https://www.celebritycruises.com/cruises?search=nights:5|visiting:ALAS";
/// A Celebrity search of Alice's whose only listing has no version stored.
const CELEBRITY_GHOST: &str =
    "https://www.celebritycruises.com/cruises?search=nights:13|visiting:ALAS";

/// Seconds into the day at which Celebrity's search of Alice's was read.
const CELEBRITY_READ: i64 = 6 * 3600 + 5 * 60 + 7;
/// Seconds into the day at which Norwegian's search was read.
const NORWEGIAN_READ: i64 = 7 * 3600 + 15 * 60 + 30;
/// Seconds into the day at which Alice's other Celebrity search was read.
const OTHER_READ: i64 = 5 * 3600;
/// Seconds into the day at which Bob's search was read.
const BOB_READ: i64 = 9 * 3600 + 1;

/// Seconds from the Unix epoch to the start of 2027-01-15 UTC, the day of `NOW`.
const NOW_DAY_START: u64 = 1_799_971_200;

/// The days checks are made on: day 1 is 2027-01-10, day 4 is 2027-01-13.
fn day(number: u8) -> Date {
    Date::new(2027, 1, 9 + number).expect("A real date")
}

/// A date in 2028 or 2027, as a sailing departs.
fn date(year: u16, month: u8, day: u8) -> Date {
    Date::new(year, month, day).expect("A real date")
}

/// The days from the Unix epoch to `date`, by the civil calendar's days-from-civil algorithm.
fn days_from_epoch(date: Date) -> i64 {
    let month = i64::from(date.month());
    let year = i64::from(date.year()) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(date.day()) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The Unix time `seconds` into `date`.
fn epoch(date: Date, seconds: i64) -> i64 {
    days_from_epoch(date) * 86_400 + seconds
}

/// The RFC 3339 UTC text, with `Z`, of `seconds` into `date`.
fn stamp(date: Date, seconds: i64) -> String {
    format!(
        "{date}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// A sailing of `line` and `ship` on `departure`, with one port.
fn sailing(line: CruiseLine, ship: &str, departure: Date, port: &str) -> Sailing {
    Sailing {
        cruise_line: line,
        ship: ship.to_owned(),
        departure,
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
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

/// A Celebrity sailing.
fn celebrity(ship: &str, departure: Date, port: &str) -> Sailing {
    sailing(CruiseLine::Celebrity, ship, departure, port)
}

/// Celebrity Beyond, 2028-01-03: listed all four days, never changed.
fn beyond() -> Sailing {
    celebrity("Celebrity Beyond", date(2028, 1, 3), "Nassau")
}

/// Celebrity Eclipse, 2028-01-10: listed on days 1 and 2, removed on day 3.
fn removed() -> Sailing {
    celebrity("Celebrity Eclipse", date(2028, 1, 10), "Nassau")
}

/// Celebrity Eclipse, 2028-01-17, with `port`: Aruba on day 1, Curacao from day 2.
fn eclipse(port: &str) -> Sailing {
    celebrity("Celebrity Eclipse", date(2028, 1, 17), port)
}

/// Celebrity Eclipse, 2028-01-24: listed on day 1, gone on day 2, listed again on days 3 and 4.
fn relisted() -> Sailing {
    celebrity("Celebrity Eclipse", date(2028, 1, 24), "Nassau")
}

/// A ship whose name holds a space and a `#`, on the same day as the Eclipse's second sailing.
fn hash_ship() -> Sailing {
    celebrity("Ship #1", date(2028, 1, 17), "Nassau")
}

/// A ship whose name holds a space and a `%`.
fn percent_ship() -> Sailing {
    celebrity("Odyssey 100%", date(2028, 2, 14), "Nassau")
}

/// A ship whose name is a literal `%23`, which is not a `#`.
fn literal_ship() -> Sailing {
    celebrity("Ship %23", date(2028, 3, 3), "Nassau")
}

/// A sailing that Alice's and Bob's searches both list.
fn shared() -> Sailing {
    celebrity("Celebrity Edge", date(2028, 2, 1), "Nassau")
}

/// A sailing that only Bob's search lists.
fn bobs_sailing() -> Sailing {
    celebrity("Celebrity Apex", date(2028, 3, 5), "Nassau")
}

/// A sailing of Norwegian's search.
fn norwegian() -> Sailing {
    sailing(
        CruiseLine::Norwegian,
        "Norwegian Prima",
        date(2028, 1, 20),
        "Nassau",
    )
}

/// A sailing with a listing and no version.
fn ghost() -> Sailing {
    celebrity("Celebrity Ghost", date(2028, 3, 1), "Nassau")
}

/// What Celebrity's search of Alice's read on day `number`.
fn celebrity_read(number: u8) -> Vec<Sailing> {
    match number {
        1 => vec![
            beyond(),
            removed(),
            eclipse("Aruba"),
            relisted(),
            hash_ship(),
            percent_ship(),
            literal_ship(),
            shared(),
        ],
        2 => vec![
            beyond(),
            removed(),
            eclipse("Curacao"),
            hash_ship(),
            percent_ship(),
            literal_ship(),
            shared(),
        ],
        _ => vec![
            beyond(),
            eclipse("Curacao"),
            relisted(),
            hash_ship(),
            percent_ship(),
            literal_ship(),
            shared(),
        ],
    }
}

/// Records one check of `search`, read `seconds` into `day`.
fn record(history: &mut MemoryStore, search: &SearchId, day: Date, seconds: i64, outcome: Outcome) {
    let check = Check {
        day,
        read_at: UtcSeconds(epoch(day, seconds)),
        requests: 1,
        elapsed_ms: None,
        outcome,
    };
    record_check(history, search, &check).expect("The check is recorded");
}

/// A listing of `key`, listed now, for a search that no check made.
fn orphan_listing(key: SailingKey) -> Listing {
    Listing {
        key,
        version_seen: 1,
        spans: vec![Span {
            first: day(1),
            last: day(1),
        }],
        listed: true,
        last_change: None,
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

/// The two users, their watches and the history behind them.
struct Rig {
    harness: Harness,
    history: MemoryStore,
    alice: UserId,
    bob: UserId,
    /// Alice's watch of Celebrity's and Norwegian's searches.
    both: String,
    /// Alice's watch of her other Celebrity search.
    other: String,
    /// Alice's watch of a search that was never checked.
    never: String,
    /// Alice's watch of a search whose only listing has no version.
    ghosts: String,
    /// Bob's watch of his own search.
    bobs: String,
}

/// The searches' ids.
struct Ids {
    celebrity: SearchId,
    norwegian: SearchId,
    other: SearchId,
    bob: SearchId,
    ghost: SearchId,
}

fn ids() -> Ids {
    Ids {
        celebrity: id_of(CruiseLine::Celebrity, CELEBRITY),
        norwegian: id_of(CruiseLine::Norwegian, NORWEGIAN),
        other: id_of(CruiseLine::Celebrity, CELEBRITY_OTHER),
        bob: id_of(CruiseLine::Celebrity, CELEBRITY_BOB),
        ghost: id_of(CruiseLine::Celebrity, CELEBRITY_GHOST),
    }
}

impl Rig {
    /// Two users, five watches made through `POST /watches`, and four days of checks.
    ///
    /// Celebrity's search of Alice's (days 1 to 4) lists the sailings above; Norwegian's reads on
    /// days 1 and 2 and fails on day 3; Alice's other search reads on days 3 and 4 and lists the
    /// Eclipse's second sailing; Bob's reads on days 2 to 4 and lists the shared sailing and his
    /// own. Each day's searches are recorded in an order that leaves Celebrity's of Alice's last.
    fn new() -> Self {
        let mut harness = Harness::new();
        let alice = harness.login_as(&Token::alice());
        let bob = harness.login_as(&Token::bob());
        let both = harness.make_watch(
            &Token::alice(),
            "Both lines",
            &[
                search("celebrity", CELEBRITY),
                search("norwegian", NORWEGIAN),
            ],
        );
        let other = harness.make_watch(
            &Token::alice(),
            "Other",
            &[search("celebrity", CELEBRITY_OTHER)],
        );
        let never = harness.make_watch(
            &Token::alice(),
            "Never",
            &[search("celebrity", CELEBRITY_NEVER)],
        );
        let ghosts = harness.make_watch(
            &Token::alice(),
            "Ghosts",
            &[search("celebrity", CELEBRITY_GHOST)],
        );
        let bobs = harness.make_watch(
            &Token::bob(),
            "Bob's",
            &[search("celebrity", CELEBRITY_BOB)],
        );

        let ids = ids();
        let mut history = MemoryStore::new();
        for number in 1..=4 {
            let on = day(number);
            if number <= 2 {
                record(
                    &mut history,
                    &ids.norwegian,
                    on,
                    NORWEGIAN_READ,
                    Outcome::Read(vec![norwegian()]),
                );
            } else if number == 3 {
                record(
                    &mut history,
                    &ids.norwegian,
                    on,
                    NORWEGIAN_READ,
                    Outcome::Failed(Failure {
                        reason: FailureReason::Unreachable,
                        detail: "Detail-text-the-API-must-not-show".to_owned(),
                    }),
                );
            }
            if number >= 3 {
                record(
                    &mut history,
                    &ids.other,
                    on,
                    OTHER_READ,
                    Outcome::Read(vec![eclipse("Curacao")]),
                );
            }
            if number >= 2 {
                record(
                    &mut history,
                    &ids.bob,
                    on,
                    BOB_READ,
                    Outcome::Read(vec![shared(), bobs_sailing()]),
                );
            }
            record(
                &mut history,
                &ids.celebrity,
                on,
                CELEBRITY_READ,
                Outcome::Read(celebrity_read(number.min(3))),
            );
        }
        // A listing whose sailing has no version: only a check cut off halfway leaves one.
        history
            .put(&ids.ghost, &Write::Listing(orphan_listing(ghost().key())))
            .expect("The listing is stored");

        Self {
            harness,
            history,
            alice,
            bob,
            both,
            other,
            never,
            ghosts,
            bobs,
        }
    }

    /// `target` with `?user=<the token's user's id>` (D125) when it is a sailing's path with no
    /// query of its own and the token is Alice's or Bob's; any other target as it is.
    fn with_user(&self, target: &str, token: Option<&Token>) -> String {
        let user = match token.and_then(Token::subject) {
            Some(ALICE_SUBJECT) => Some(self.alice),
            Some(BOB_SUBJECT) => Some(self.bob),
            _ => None,
        };
        match user {
            Some(user) if target.starts_with("/sailings/") && !target.contains('?') => {
                format!("{target}?user={user}")
            }
            _ => target.to_owned(),
        }
    }

    /// Handles `method` and `target` at `now` as [`Rig::send_exact`] does, a sailing's path given
    /// its caller's `?user=` first ([`Rig::with_user`]).
    fn call_at(&mut self, method: &str, target: &str, token: Option<&Token>, now: u64) -> Reply {
        let target = self.with_user(target, token);
        self.send_exact(method, &target, token, now)
    }

    /// `GET target` at the fixed time, exactly as given: no `?user=` is added.
    fn get_exact(&mut self, target: &str, token: Option<&Token>) -> Reply {
        self.send_exact("GET", target, token, NOW)
    }

    /// Handles `method` and `target` (a path, and a query when it holds a `?`) at `now`, and
    /// checks the answer as every answer of these routes is checked.
    fn send_exact(&mut self, method: &str, target: &str, token: Option<&Token>, now: u64) -> Reply {
        self.send_acting(method, target, token, None, now)
    }

    /// [`Rig::send_exact`], with `X-Act-As: act_as` when it is given (E0.12-T02-S05, D252).
    fn send_acting(
        &mut self,
        method: &str,
        target: &str,
        token: Option<&Token>,
        act_as: Option<UserId>,
        now: u64,
    ) -> Reply {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let request = ApiRequest {
            method: method.to_owned(),
            path: path.to_owned(),
            query: query.to_owned(),
            authorization: token.map(Token::bearer),
            act_as: act_as.map(|id| id.to_string()),
            body: None,
        };
        let response = self.harness.api.handle(
            &mut self.harness.store,
            &mut self.harness.watches,
            &self.history,
            &mut self.harness.queue,
            &mut self.harness.settings,
            &request,
            now,
        );
        self.check(target, &response);
        Reply(response)
    }

    /// `GET target` at the fixed time.
    fn get(&mut self, target: &str, token: Option<&Token>) -> Reply {
        self.call_at("GET", target, token, NOW)
    }

    /// `GET target` as Alice.
    fn alice_gets(&mut self, target: &str) -> Reply {
        self.get(target, Some(&Token::alice()))
    }

    /// `GET target` as Bob.
    fn bob_gets(&mut self, target: &str) -> Reply {
        self.get(target, Some(&Token::bob()))
    }

    /// What holds for every answer of these routes: JSON, a cache header that is `private`, no
    /// address, no user id, no token or subject, and an error's shape.
    fn check(&self, target: &str, response: &ApiResponse) {
        let context = format!("GET {target} gave {}", response.status);
        let content_type = response
            .header("content-type")
            .unwrap_or_else(|| panic!("A Content-Type is sent, {context}"));
        assert!(content_type.starts_with("application/json"), "{context}");
        let json: Value = serde_json::from_str(&response.body)
            .unwrap_or_else(|error| panic!("The body is JSON ({error}), {context}"));
        let cache = response
            .header("cache-control")
            .unwrap_or_else(|| panic!("Cache-Control is sent, {context}"));
        if response.status == 200 && target.starts_with("/sailings/") {
            assert!(cache.starts_with("private, max-age="), "{cache}, {context}");
        } else {
            assert_eq!(cache, "private, no-store", "{context}");
        }
        if response.status >= 400 {
            assert_eq!(keys_of(&json), ["error", "message"], "{context}");
        }
        let body = &response.body;
        assert!(!body.contains('@'), "The body holds an address, {context}");
        for id in [&self.alice, &self.bob] {
            assert!(
                !body.contains(&id.to_string()),
                "The body holds a user's id, {context}"
            );
        }
        assert!(
            !body.contains("user_test") && !body.contains("Detail-text-the-API-must-not-show"),
            "The body holds a subject or a failure's detail, {context}"
        );
    }
}

/// A sailing's path by an id no sailing has: the one 404's baseline.
fn free_path() -> String {
    format!("/sailings/{}", random_id())
}

impl Rig {
    /// The id the history gave `sailing` when a check first listed it.
    fn sailing_id_of(&self, sailing: &Sailing) -> Uuid {
        self.history
            .sailing_id(&sailing.key())
            .expect("Readable")
            .unwrap_or_else(|| panic!("{} has an id", sailing.ship))
    }

    /// The path of `sailing`'s page, by its id.
    fn path(&self, sailing: &Sailing) -> String {
        format!("/sailings/{}", self.sailing_id_of(sailing).hyphenated())
    }

    /// The path of Celebrity Eclipse's sailing of 2028-01-17.
    fn eclipse_path(&self) -> String {
        self.path(&eclipse("Curacao"))
    }

    /// A sailing's entry in `GET /sailings?watch=`, with its id and the days as day numbers.
    /// `changes` are its changes, newest first, each its day's number, its kind and its words, all
    /// of them inside the 7 days before [`NOW`]; its last change is the first of them.
    fn entry(
        &self,
        sailing: &Sailing,
        listed: bool,
        first: u8,
        last: u8,
        latest: u32,
        changes: &[(u8, &str, Vec<String>)],
    ) -> Value {
        json!({
            "id": self.sailing_id_of(sailing).hyphenated().to_string(),
            "line": serde_json::to_value(sailing.cruise_line).expect("A line"),
            "ship": sailing.ship,
            "date": sailing.departure.to_string(),
            "listed": listed,
            "firstListed": day(first).to_string(),
            "lastListed": day(last).to_string(),
            "latestVersion": latest,
            "changeDays": changes
                .iter()
                .map(|(number, _, _)| day(*number).to_string())
                .collect::<Vec<_>>(),
            "changes": changes
                .iter()
                .map(|(number, kind, words)| {
                    json!({"day": day(*number).to_string(), "kind": kind, "words": words})
                })
                .collect::<Vec<_>>(),
            "lastChangeDay": changes.first().map(|(number, _, _)| day(*number).to_string()),
        })
    }
}

/// The query route of a watch.
fn watch_path(id: &str) -> String {
    format!("/sailings?watch={id}")
}

/// Asserts that `reply` is the same 404 as `baseline`: status, headers and body.
fn assert_same_404(reply: &Reply, baseline: &Reply, what: &str) {
    assert_eq!(reply.status(), 404, "{what}: {}", reply.body());
    assert_eq!(reply.error_code(), "not_found", "{what}");
    assert_eq!(reply.status(), baseline.status(), "{what}");
    assert_eq!(reply.0.headers, baseline.0.headers, "{what}");
    assert_eq!(reply.body(), baseline.body(), "{what}");
}

/// Sorts a JSON list of listings by their `url`.
fn by_url(value: &Value) -> Vec<Value> {
    let mut listings = value.as_array().expect("A list").clone();
    listings.sort_by_key(|listing| listing["url"].as_str().expect("A URL").to_owned());
    listings
}

/// A listing as the sailing route gives it, with spans of day numbers.
fn listing(url: &str, listed: bool, spans: &[(u8, u8)]) -> Value {
    let spans: Vec<Value> = spans
        .iter()
        .map(|(first, last)| json!({"first": day(*first).to_string(), "last": day(*last).to_string()}))
        .collect();
    json!({"cruiseLine": "celebrity", "url": url, "listed": listed, "spans": spans})
}

/// A token for `token`'s user that is valid at `now`.
fn token_at(token: Token, now: u64) -> Token {
    token
        .with("iat", json!(now))
        .with("nbf", json!(now - 5))
        .with("exp", json!(now + 60))
}

#[test]
fn the_clock_helpers_agree_with_the_fixed_now() {
    assert_eq!(epoch(date(2027, 1, 15), 0), 1_799_971_200);
    assert_eq!(
        u64::try_from(epoch(date(2027, 1, 15), 8 * 3600)).expect("Positive"),
        NOW
    );
    assert_eq!(NOW_DAY_START + 8 * 3600, NOW);
    assert_eq!(stamp(day(1), CELEBRITY_READ), "2027-01-10T06:05:07Z");
}

// What the sailing route answers.

#[test]
fn a_changed_sailing_has_two_versions_and_its_two_listings() {
    let mut rig = Rig::new();

    let reply = rig.alice_gets(&rig.eclipse_path());

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let body = reply.json();
    assert_eq!(
        keys_of(&body),
        ["date", "id", "line", "listings", "ship", "versions"]
    );
    assert_eq!(
        body["id"],
        rig.sailing_id_of(&eclipse("Curacao"))
            .hyphenated()
            .to_string()
    );
    assert_eq!(body["line"], "celebrity");
    assert_eq!(body["ship"], "Celebrity Eclipse");
    assert_eq!(body["date"], "2028-01-17");
    let versions = body["versions"].as_array().expect("A list of versions");
    assert_eq!(versions.len(), 2, "Oldest first");
    for version in versions {
        assert_eq!(
            keys_of(version),
            ["changes", "firstRead", "lastRead", "number", "sailing"]
        );
    }
    assert_eq!(
        versions[0],
        json!({
            "number": 1,
            "sailing": serde_json::to_value(eclipse("Aruba")).expect("JSON"),
            "firstRead": stamp(day(1), CELEBRITY_READ),
            "lastRead": stamp(day(1), CELEBRITY_READ),
            "changes": [],
        })
    );
    assert_eq!(versions[1]["number"], 2);
    assert_eq!(
        versions[1]["sailing"],
        serde_json::to_value(eclipse("Curacao")).expect("JSON")
    );
    assert_eq!(versions[1]["firstRead"], stamp(day(2), CELEBRITY_READ));
    assert_eq!(versions[1]["lastRead"], stamp(day(4), CELEBRITY_READ));
    let changes = versions[1]["changes"]
        .as_array()
        .expect("A list of strings");
    assert!(!changes.is_empty(), "The second version says what changed");
    let words: Vec<&str> = changes
        .iter()
        .map(|change| change.as_str().expect("A string"))
        .collect();
    assert!(words.iter().all(|change| !change.is_empty()), "{words:?}");
    assert!(
        words
            .iter()
            .any(|change| change.contains("Curacao") || change.contains("Aruba")),
        "The change names the port that changed: {words:?}"
    );
    assert_eq!(
        by_url(&body["listings"]),
        by_url(&json!([
            listing(CELEBRITY, true, &[(1, 4)]),
            listing(CELEBRITY_OTHER, true, &[(3, 4)]),
        ])),
        "Each of Alice's searches that lists it, with its spans"
    );
    for listing in body["listings"].as_array().expect("A list") {
        assert_eq!(keys_of(listing), ["cruiseLine", "listed", "spans", "url"]);
        for span in listing["spans"].as_array().expect("Spans") {
            assert_eq!(keys_of(span), ["first", "last"]);
        }
    }
}

#[test]
fn a_sailing_that_never_changed_has_one_version_read_to_the_last_day() {
    let mut rig = Rig::new();

    let reply = rig.alice_gets(&rig.path(&beyond()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json(),
        json!({
            "id": rig.sailing_id_of(&beyond()).hyphenated().to_string(),
            "line": "celebrity",
            "ship": "Celebrity Beyond",
            "date": "2028-01-03",
            "versions": [{
                "number": 1,
                "sailing": serde_json::to_value(beyond()).expect("JSON"),
                "firstRead": stamp(day(1), CELEBRITY_READ),
                "lastRead": stamp(day(4), CELEBRITY_READ),
                "changes": [],
            }],
            "listings": [listing(CELEBRITY, true, &[(1, 4)])],
        })
    );
}

#[test]
fn a_removed_listing_is_still_readable_with_its_spans() {
    let mut rig = Rig::new();

    let reply = rig.alice_gets(&rig.path(&removed()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let body = reply.json();
    assert_eq!(body["date"], "2028-01-10");
    assert_eq!(body["versions"].as_array().expect("Versions").len(), 1);
    assert_eq!(
        body["listings"],
        json!([listing(CELEBRITY, false, &[(1, 2)])]),
        "No longer listed, and when it was"
    );
}

#[test]
fn a_sailing_listed_again_keeps_both_spans() {
    let mut rig = Rig::new();

    let reply = rig.alice_gets(&rig.path(&relisted()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json()["listings"],
        json!([listing(CELEBRITY, true, &[(1, 1), (3, 4)])])
    );
}

#[test]
fn a_norwegian_sailing_is_read_by_its_line() {
    let mut rig = Rig::new();

    let reply = rig.alice_gets(&rig.path(&norwegian()));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let body = reply.json();
    assert_eq!(body["line"], "norwegian");
    assert_eq!(
        body["listings"],
        json!([{
            "cruiseLine": "norwegian",
            "url": NORWEGIAN,
            "listed": true,
            "spans": [{"first": day(1).to_string(), "last": day(2).to_string()}],
        }]),
        "The failed check on day 3 does not move the span"
    );
}

#[test]
fn a_sailing_is_read_by_its_id_whatever_its_ships_name_holds() {
    let mut rig = Rig::new();

    // A space, a `#`, a `%` and a literal `%23` are each the name's own characters, and none is
    // in the path.
    for sailing in [
        eclipse("Curacao"),
        hash_ship(),
        percent_ship(),
        literal_ship(),
    ] {
        let id = rig.sailing_id_of(&sailing).hyphenated().to_string();
        let path = rig.path(&sailing);
        assert_eq!(path, format!("/sailings/{id}"));

        let reply = rig.alice_gets(&path);

        assert_eq!(reply.status(), 200, "{}: {}", sailing.ship, reply.body());
        assert_eq!(reply.json()["id"], id.as_str(), "{}", sailing.ship);
        assert_eq!(reply.json()["ship"], sailing.ship.as_str());
        assert_eq!(reply.json()["date"], sailing.departure.to_string());
    }
}

#[test]
fn each_sailing_has_its_own_id_and_a_changed_one_keeps_it() {
    let rig = Rig::new();
    let sailings = [
        beyond(),
        removed(),
        eclipse("Curacao"),
        relisted(),
        hash_ship(),
        percent_ship(),
        literal_ship(),
        shared(),
        bobs_sailing(),
        norwegian(),
    ];

    let ids: std::collections::BTreeSet<Uuid> = sailings
        .iter()
        .map(|sailing| rig.sailing_id_of(sailing))
        .collect();

    assert_eq!(ids.len(), sailings.len(), "One id per sailing");
    // The Eclipse's second sailing changed on day 2, and its key and id did not.
    assert_eq!(
        rig.sailing_id_of(&eclipse("Aruba")),
        rig.sailing_id_of(&eclipse("Curacao"))
    );
}

#[test]
fn the_old_path_by_line_ship_and_date_is_the_one_404_with_no_redirect() {
    let mut rig = Rig::new();
    let alice = rig.alice;
    let free = rig.alice_gets(&free_path());
    free.assert_error(404, "not_found");
    assert_eq!(rig.alice_gets(&rig.eclipse_path()).status(), 200);

    for target in [
        format!("/sailings/celebrity/Celebrity Eclipse/2028-01-17?user={alice}"),
        format!("/sailings/celebrity/Celebrity%20Eclipse/2028-01-17?user={alice}"),
        format!("/sailings/celebrity/Celebrity Beyond/2028-01-03?user={alice}"),
        format!("/sailings/norwegian/Norwegian Prima/2028-01-20?user={alice}"),
        "/sailings/celebrity/Celebrity Eclipse/2028-01-17".to_owned(),
    ] {
        let reply = rig.get_exact(&target, Some(&Token::alice()));

        assert_same_404(&reply, &free, &target);
        assert!(reply.header("location").is_none(), "{target}");
    }
}

#[test]
fn a_malformed_free_or_leftover_id_is_the_one_404() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    free.assert_error(404, "not_found");
    let id = rig
        .sailing_id_of(&eclipse("Curacao"))
        .hyphenated()
        .to_string();
    assert_eq!(rig.alice_gets(&format!("/sailings/{id}")).status(), 200);

    // A lookup whose id item names another id: a writer that lost the race left it (D143).
    let leftover = Uuid::new_v4();
    let landed = rig
        .history
        .put_sailing_lookup(leftover, &eclipse("Curacao").key())
        .expect("The lookup is stored");
    assert!(landed, "The leftover lookup is new");

    for (target, what) in [
        (free_path(), "A free id"),
        (format!("/sailings/{leftover}"), "A leftover lookup's id"),
        (
            format!("/sailings/{}", id.to_uppercase()),
            "The id in uppercase",
        ),
        (
            format!("/sailings/{}", id.replace('-', "")),
            "The id with no hyphens",
        ),
        (format!("/sailings/{{{id}}}"), "The id in braces"),
        (format!("/sailings/{id}x"), "The id and a character more"),
        (format!("/sailings/{}", &id[1..]), "The id less a character"),
        (
            format!("/sailings/{}", Uuid::nil().hyphenated()),
            "The nil UUID",
        ),
        (
            "/sailings/3f2a9c1e-5b7d-1e08-9a41-6c0d2b8e7f13".to_owned(),
            "A UUID of version 1",
        ),
        (
            "/sailings/3f2a9c1e-5b7d-4e08-ca41-6c0d2b8e7f13".to_owned(),
            "A UUID of another variant",
        ),
        ("/sailings/not-a-uuid".to_owned(), "Not a UUID"),
        (format!("/sailings/{id}%20"), "The id still percent-encoded"),
    ] {
        let reply = rig.alice_gets(&target);

        assert_same_404(&reply, &free, what);
    }
}

#[test]
fn the_sailings_cache_header_ends_at_the_next_noon_utc() {
    let mut rig = Rig::new();
    let midnight = NOW_DAY_START;

    // Seconds into 2027-01-15 UTC, and the seconds to the next 12:00:00 UTC strictly after.
    for (offset, expected) in [
        (0, 43_200),
        (8 * 3600, 14_400),
        (11 * 3600 + 59 * 60, 60),
        (11 * 3600 + 59 * 60 + 59, 1),
        (12 * 3600, 86_400),
        (12 * 3600 + 1, 86_399),
        (23 * 3600 + 59 * 60 + 59, 43_201),
        (24 * 3600, 43_200),
        (36 * 3600, 86_400),
        (36 * 3600 - 1, 1),
    ] {
        let now = midnight + offset;
        let token = token_at(Token::alice(), now);

        let reply = rig.call_at("GET", &rig.eclipse_path(), Some(&token), now);

        assert_eq!(reply.status(), 200, "At {offset}s: {}", reply.body());
        assert_eq!(
            reply.header("cache-control"),
            Some(format!("private, max-age={expected}").as_str()),
            "At {offset}s into the day"
        );
    }
}

#[test]
fn only_the_sailings_answer_is_cached() {
    let mut rig = Rig::new();
    let watch = rig.both.clone();
    let responses = [
        rig.alice_gets(&watch_path(&watch)),
        rig.alice_gets(&free_path()),
        rig.bob_gets(&rig.eclipse_path()),
        rig.get(&rig.eclipse_path(), None),
        rig.alice_gets("/watches"),
    ];

    for reply in &responses {
        assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    }
}

// What the watch route answers.

#[test]
fn a_watch_lists_its_searches_in_id_order_with_their_latest_checks_and_sailings() {
    let mut rig = Rig::new();
    let watch = rig.both.clone();

    let reply = rig.alice_gets(&watch_path(&watch));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    let celebrity_search = json!({
        "cruiseLine": "celebrity",
        "url": CELEBRITY,
        "lastReadDay": day(4).to_string(),
        "latestCheck": {
            "day": day(4).to_string(),
            "readAt": stamp(day(4), CELEBRITY_READ),
            "outcome": "read",
            "sailings": celebrity_read(3).len(),
        },
        "sailings": [
            rig.entry(&beyond(), true, 1, 4, 1, &[]),
            rig.entry(&removed(), false, 1, 2, 1, &[(3, "removed", Vec::new())]),
            rig.entry(
                &eclipse("Curacao"),
                true,
                1,
                4,
                2,
                &[(
                    2,
                    "changed",
                    summary::differences(&eclipse("Aruba"), &eclipse("Curacao")),
                )],
            ),
            rig.entry(&hash_ship(), true, 1, 4, 1, &[]),
            rig.entry(
                &relisted(),
                true,
                1,
                4,
                1,
                &[
                    (3, "new", vec![relisted().itinerary.title]),
                    (2, "removed", Vec::new()),
                ],
            ),
            rig.entry(&shared(), true, 1, 4, 1, &[]),
            rig.entry(&percent_ship(), true, 1, 4, 1, &[]),
            rig.entry(&literal_ship(), true, 1, 4, 1, &[]),
        ],
    });
    let norwegian_search = json!({
        "cruiseLine": "norwegian",
        "url": NORWEGIAN,
        "lastReadDay": day(2).to_string(),
        "latestCheck": {
            "day": day(3).to_string(),
            "readAt": stamp(day(3), NORWEGIAN_READ),
            "outcome": "failed",
            "reason": "unreachable",
        },
        "sailings": [rig.entry(&norwegian(), true, 1, 2, 1, &[])],
    });
    let ids = ids();
    let mut ordered = vec![
        (ids.celebrity.as_str().to_owned(), celebrity_search),
        (ids.norwegian.as_str().to_owned(), norwegian_search),
    ];
    ordered.sort_by(|a, b| a.0.cmp(&b.0));
    let searches: Vec<Value> = ordered.into_iter().map(|(_, search)| search).collect();
    assert_eq!(
        reply.json(),
        json!({
            "searches": searches,
            "lastCheckDay": day(4).to_string(),
            "checksStopped": true,
        })
    );
}

#[test]
fn a_watch_field_is_named_exactly() {
    let mut rig = Rig::new();
    let watch = rig.both.clone();

    let body = rig.alice_gets(&watch_path(&watch)).json();

    assert_eq!(
        keys_of(&body),
        ["checksStopped", "lastCheckDay", "searches"]
    );
    for search in body["searches"].as_array().expect("Searches") {
        assert_eq!(
            keys_of(search),
            [
                "cruiseLine",
                "lastReadDay",
                "latestCheck",
                "sailings",
                "url"
            ]
        );
        let check = &search["latestCheck"];
        match check["outcome"].as_str().expect("An outcome") {
            "read" => assert_eq!(keys_of(check), ["day", "outcome", "readAt", "sailings"]),
            "failed" => assert_eq!(keys_of(check), ["day", "outcome", "readAt", "reason"]),
            other => panic!("An outcome of {other}"),
        }
        for sailing in search["sailings"].as_array().expect("Sailings") {
            assert_eq!(
                keys_of(sailing),
                [
                    "changeDays",
                    "changes",
                    "date",
                    "firstListed",
                    "id",
                    "lastChangeDay",
                    "lastListed",
                    "latestVersion",
                    "line",
                    "listed",
                    "ship"
                ]
            );
        }
    }
}

#[test]
fn a_search_never_checked_has_a_null_latest_check_and_no_sailings() {
    let mut rig = Rig::new();
    let watch = rig.never.clone();

    let reply = rig.alice_gets(&watch_path(&watch));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json(),
        json!({"searches": [{
            "cruiseLine": "celebrity",
            "url": CELEBRITY_NEVER,
            "lastReadDay": null,
            "latestCheck": null,
            "sailings": [],
        }], "lastCheckDay": day(4).to_string(), "checksStopped": true})
    );
}

#[test]
fn a_search_lists_the_sailings_it_has_a_listing_of_and_no_other() {
    let mut rig = Rig::new();
    let watch = rig.other.clone();

    let reply = rig.alice_gets(&watch_path(&watch));

    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json(),
        json!({"searches": [{
            "cruiseLine": "celebrity",
            "url": CELEBRITY_OTHER,
            "lastReadDay": day(4).to_string(),
            "latestCheck": {
                "day": day(4).to_string(),
                "readAt": stamp(day(4), OTHER_READ),
                "outcome": "read",
                "sailings": 1,
            },
            "sailings": [rig.entry(&eclipse("Curacao"), true, 3, 4, 2, &[])],
        }], "lastCheckDay": day(4).to_string(), "checksStopped": true})
    );
}

#[test]
fn a_sailing_with_no_id_is_listed_with_a_null_id_and_one_given_an_id_names_it() {
    let mut rig = Rig::new();
    let watch = rig.ghosts.clone();

    // Only a check cut off before its ids leaves a listing whose sailing has none (D143).
    let before = rig.alice_gets(&watch_path(&watch));
    assert_eq!(before.status(), 200, "{}", before.body());
    let sailing = &before.json()["searches"][0]["sailings"][0];
    assert_eq!(sailing["ship"], "Celebrity Ghost");
    assert!(sailing["id"].is_null(), "{sailing}");
    assert!(sailing["latestVersion"].is_null(), "{sailing}");

    let id = ensure_sailing_id(&mut rig.history, &ghost().key())
        .expect("The id is made")
        .id();
    let after = rig.alice_gets(&watch_path(&watch));
    assert_eq!(
        after.json()["searches"][0]["sailings"][0]["id"],
        id.hyphenated().to_string()
    );
}

#[test]
fn the_watch_route_follows_the_watch_so_it_is_never_cached() {
    let mut rig = Rig::new();
    let watch = rig.both.clone();

    let reply = rig.alice_gets(&watch_path(&watch));

    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
}

// Two users never cross.

#[test]
fn another_users_sailing_is_the_same_404_as_a_free_one() {
    let mut rig = Rig::new();
    let free = rig.bob_gets(&free_path());
    free.assert_error(404, "not_found");

    for (target, what) in [
        (rig.eclipse_path(), "Eclipse's second sailing"),
        (rig.path(&removed()), "A removed one"),
        (rig.path(&norwegian()), "Norwegian's"),
        (rig.path(&hash_ship()), "A ship with a hash"),
    ] {
        let reply = rig.bob_gets(&target);

        assert_same_404(&reply, &free, what);
    }
}

#[test]
fn bob_reads_his_own_and_alice_does_not() {
    let mut rig = Rig::new();
    let apex = rig.path(&bobs_sailing());

    let bobs = rig.bob_gets(&apex);
    let alices = rig.alice_gets(&apex);

    assert_eq!(bobs.status(), 200, "{}", bobs.body());
    assert_eq!(bobs.json()["ship"], "Celebrity Apex");
    assert_eq!(
        bobs.json()["listings"],
        json!([listing(CELEBRITY_BOB, true, &[(2, 4)])])
    );
    let free = rig.alice_gets(&free_path());
    assert_same_404(&alices, &free, "Bob's sailing, asked by Alice");
}

#[test]
fn a_shared_sailing_shows_each_user_only_their_own_listings() {
    let mut rig = Rig::new();
    let edge = rig.path(&shared());

    let alices = rig.alice_gets(&edge);
    let bobs = rig.bob_gets(&edge);

    assert_eq!(alices.status(), 200, "{}", alices.body());
    assert_eq!(bobs.status(), 200, "{}", bobs.body());
    assert_eq!(
        alices.json()["listings"],
        json!([listing(CELEBRITY, true, &[(1, 4)])])
    );
    assert_eq!(
        bobs.json()["listings"],
        json!([listing(CELEBRITY_BOB, true, &[(2, 4)])])
    );
    assert!(!alices.body().contains(CELEBRITY_BOB));
    assert!(!bobs.body().contains(&format!("\"{CELEBRITY}\"")));
    assert_eq!(
        alices.json()["versions"],
        bobs.json()["versions"],
        "A sailing has one history, whoever reads it"
    );
}

#[test]
fn a_user_who_holds_the_same_search_reads_what_it_listed() {
    let mut rig = Rig::new();
    let free = rig.bob_gets(&free_path());
    assert_same_404(
        &rig.bob_gets(&rig.eclipse_path()),
        &free,
        "Before Bob holds it",
    );

    let bobs_copy = rig.harness.make_watch(
        &Token::bob(),
        "Same as Alice's",
        &[search("celebrity", CELEBRITY)],
    );

    let reply = rig.bob_gets(&rig.eclipse_path());
    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        reply.json()["listings"],
        json!([listing(CELEBRITY, true, &[(1, 4)])]),
        "Only the search Bob holds: Alice's other search is not shown"
    );
    let removed_one = rig.bob_gets(&rig.path(&removed()));
    assert_eq!(removed_one.status(), 200, "{}", removed_one.body());
    assert_eq!(removed_one.json()["listings"][0]["listed"], false);
    let listed = rig.bob_gets(&watch_path(&bobs_copy));
    assert_eq!(listed.status(), 200, "{}", listed.body());
    assert_eq!(listed.json()["searches"][0]["url"], CELEBRITY);
}

#[test]
fn removing_the_watch_that_held_a_search_ends_the_readers_access() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    assert_eq!(rig.alice_gets(&rig.eclipse_path()).status(), 200);
    let other = rig.other.clone();
    let both = rig.both.clone();

    // Alice's other watch lists the sailing too, so removing one watch leaves it readable.
    let removal = rig.harness.delete_watch(&other, &Token::alice());
    assert_eq!(removal.status(), 204);
    assert_eq!(rig.alice_gets(&rig.eclipse_path()).status(), 200);

    let removal = rig.harness.delete_watch(&both, &Token::alice());
    assert_eq!(removal.status(), 204);
    assert_same_404(
        &rig.alice_gets(&rig.eclipse_path()),
        &free,
        "No watch holds it now",
    );
}

#[test]
fn another_users_watch_is_the_same_404_as_a_free_id() {
    let mut rig = Rig::new();
    let free = rig.bob_gets(&watch_path(&random_id()));
    free.assert_error(404, "not_found");
    let alices = [
        rig.both.clone(),
        rig.other.clone(),
        rig.never.clone(),
        rig.ghosts.clone(),
    ];

    for id in &alices {
        let reply = rig.bob_gets(&watch_path(id));

        assert_same_404(&reply, &free, "Alice's watch, asked by Bob");
    }
    let bobs = rig.bobs.clone();
    let reply = rig.alice_gets(&watch_path(&bobs));
    assert_same_404(&reply, &free, "Bob's watch, asked by Alice");
}

#[test]
fn each_user_lists_only_their_own_searches_and_sailings() {
    let mut rig = Rig::new();
    let (both, bobs) = (rig.both.clone(), rig.bobs.clone());

    let alices = rig.alice_gets(&watch_path(&both));
    let bobs_reply = rig.bob_gets(&watch_path(&bobs));

    assert_eq!(bobs_reply.status(), 200, "{}", bobs_reply.body());
    assert_eq!(
        bobs_reply.json(),
        json!({"searches": [{
            "cruiseLine": "celebrity",
            "url": CELEBRITY_BOB,
            "lastReadDay": day(4).to_string(),
            "latestCheck": {
                "day": day(4).to_string(),
                "readAt": stamp(day(4), BOB_READ),
                "outcome": "read",
                "sailings": 2,
            },
            "sailings": [
                rig.entry(&shared(), true, 2, 4, 1, &[]),
                rig.entry(&bobs_sailing(), true, 2, 4, 1, &[]),
            ],
        }], "lastCheckDay": day(4).to_string(), "checksStopped": true})
    );
    for text in [
        "Celebrity Eclipse",
        "Celebrity Beyond",
        "Norwegian",
        CELEBRITY,
        NORWEGIAN,
    ] {
        assert!(!bobs_reply.body().contains(text), "Bob's body holds {text}");
    }
    for text in ["Celebrity Apex", CELEBRITY_BOB] {
        assert!(!alices.body().contains(text), "Alice's body holds {text}");
    }
}

#[test]
fn a_caller_with_no_user_gets_the_one_404_on_both_routes() {
    let mut rig = Rig::new();
    let carol = Token::for_user("user_test03", Some("carol@example.com"));
    let free = rig.alice_gets(&free_path());
    let watch = rig.both.clone();

    let sailing = rig.get(&rig.eclipse_path(), Some(&carol));
    let watch = rig.get(&watch_path(&watch), Some(&carol));

    assert_same_404(&sailing, &free, "A sailing, asked with no user");
    assert_same_404(&watch, &free, "A watch, asked with no user");
}

// The one 404.

#[test]
fn a_sailing_nobody_has_listed_a_malformed_path_and_a_sailing_with_no_versions_are_one_404() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    free.assert_error(404, "not_found");
    let other_missing = rig.alice_gets(&format!("/watches/{}", random_id()));
    assert_same_404(
        &free,
        &other_missing,
        "The API's other 404 for a missing record",
    );
    let unrouted = rig.alice_gets("/nope");
    assert_same_404(&free, &unrouted, "The API's 404 for no route");
    // A listing with no version, given an id as a check that lists it would give one.
    let ghost_id = ensure_sailing_id(&mut rig.history, &ghost().key())
        .expect("The ghost's id is made")
        .id();
    let eclipse = rig.eclipse_path();

    for target in [
        // A listing with no version.
        format!("/sailings/{}", ghost_id.hyphenated()),
        // Another number of segments.
        format!("{eclipse}/extra"),
        format!("{eclipse}/"),
        format!("/sailings/x{eclipse}"),
        // The old path's shapes (D143).
        "/sailings/celebrity/Celebrity Eclipse/2028-01-17".to_owned(),
        "/sailings/celebrity/2028-01-17".to_owned(),
        "/sailings/celebrity".to_owned(),
        "/sailings/".to_owned(),
    ] {
        let reply = rig.alice_gets(&target);

        assert_same_404(&reply, &free, &target);
    }
}

#[test]
fn a_watch_that_is_not_the_callers_or_not_an_id_is_one_404() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    let other_missing = rig.alice_gets(&format!("/watches/{}", random_id()));
    assert_same_404(&free, &other_missing, "The API's other 404");
    rig.harness.watches.put_watch(v06_watch(CELEBRITY));
    let real = rig.both.clone();

    for target in [
        watch_path(&random_id()),
        watch_path(&rig.bobs.clone()),
        watch_path("family-caribbean"),
        watch_path("not-a-uuid"),
        watch_path(""),
        watch_path(&real.to_uppercase()),
        watch_path(&format!("{real}x")),
        watch_path(&format!("{real}%2F")),
        "/sailings".to_owned(),
        "/sailings?".to_owned(),
        "/sailings?other=1".to_owned(),
        format!("/sailings?id={real}"),
        "/sailings/".to_owned(),
    ] {
        let reply = rig.alice_gets(&target);

        assert_same_404(&reply, &free, &target);
    }
}

#[test]
fn the_404s_status_headers_and_body_say_nothing_of_which_case_it_is() {
    let mut rig = Rig::new();
    let reply = rig.bob_gets(&rig.eclipse_path());

    reply.assert_error(404, "not_found");
    assert_eq!(reply.header("cache-control"), Some("private, no-store"));
    assert!(reply.header("allow").is_none());
    let json = reply.json();
    assert_eq!(keys_of(&json), ["error", "message"]);
    for text in [
        "Eclipse",
        "Alice",
        "celebrity",
        "2028",
        "watch",
        "listing",
        "version",
    ] {
        assert!(
            !reply.body().contains(text),
            "The 404's body mentions {text}: {}",
            reply.body()
        );
    }
}

// Authentication and methods.

#[test]
fn authentication_comes_before_any_404() {
    let mut rig = Rig::new();
    let both = rig.both.clone();
    let baseline = rig.get("/watches", None);
    baseline.assert_error(401, "unauthorized");
    let bad = Token::alice().signed_by(other_key());
    let expired = Token::alice().with("exp", json!(NOW - 10));

    let targets = [
        rig.eclipse_path(),
        free_path(),
        "/sailings/not-a-uuid".to_owned(),
        watch_path(&both),
        watch_path(&random_id()),
        watch_path("not-a-uuid"),
        "/sailings".to_owned(),
    ];
    for target in &targets {
        for token in [None, Some(&bad), Some(&expired)] {
            let reply = rig.get(target, token);

            assert_eq!(reply.status(), baseline.status(), "{target}");
            assert_eq!(reply.0.headers, baseline.0.headers, "{target}");
            assert_eq!(reply.body(), baseline.body(), "{target}");
        }
    }
}

#[test]
fn another_method_is_405_with_allow_get_on_each_route() {
    let mut rig = Rig::new();
    let both = rig.both.clone();

    for target in [
        rig.eclipse_path(),
        watch_path(&both),
        "/sailings".to_owned(),
    ] {
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            for token in [Some(Token::alice()), None] {
                let reply = rig.call_at(method, &target, token.as_ref(), NOW);

                reply.assert_error(405, "method_not_allowed");
                assert_eq!(reply.header("allow"), Some("GET"), "{method} {target}");
            }
        }
    }
}

// What a body holds.

#[test]
fn no_body_holds_an_address_or_a_users_id() {
    let mut rig = Rig::new();
    let (both, other, never, bobs) = (
        rig.both.clone(),
        rig.other.clone(),
        rig.never.clone(),
        rig.bobs.clone(),
    );
    let targets = [
        rig.eclipse_path(),
        rig.path(&shared()),
        rig.path(&bobs_sailing()),
        watch_path(&both),
        watch_path(&other),
        watch_path(&never),
        watch_path(&bobs),
    ];

    // `Rig::check` asserts, for each answer, that no `@` and no user id is in its body.
    let mut seen = BTreeMap::new();
    for target in &targets {
        for token in [Token::alice(), Token::bob()] {
            let reply = rig.get(target, Some(&token));
            *seen.entry(reply.status()).or_insert(0_u32) += 1;
        }
    }

    assert_eq!(seen.get(&200), Some(&8), "{seen:?}");
    assert_eq!(seen.get(&404), Some(&6), "{seen:?}");
}

#[test]
fn reading_changes_nothing_in_the_history() {
    let mut rig = Rig::new();
    let ids = ids();
    let before = (
        rig.history.checks(&ids.celebrity).expect("Readable"),
        rig.history.changes(&ids.celebrity).expect("Readable"),
        rig.history
            .versions(&eclipse("Aruba").key())
            .expect("Readable"),
        rig.history.writes(),
        rig.harness.queue.sent.len(),
    );
    let both = rig.both.clone();

    rig.alice_gets(&rig.eclipse_path());
    rig.alice_gets(&watch_path(&both));
    rig.bob_gets(&rig.eclipse_path());

    let after = (
        rig.history.checks(&ids.celebrity).expect("Readable"),
        rig.history.changes(&ids.celebrity).expect("Readable"),
        rig.history
            .versions(&eclipse("Aruba").key())
            .expect("Readable"),
        rig.history.writes(),
        rig.harness.queue.sent.len(),
    );
    assert_eq!(before, after, "A read writes nothing and queues no check");
    assert_eq!(rig.harness.watches.watches().expect("Readable").len(), 5);
}

// The caller's own id in a sailing's query (D125).

#[test]
fn a_sailing_asked_without_the_callers_own_id_is_the_one_404() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    let (alice, bob) = (rig.alice.to_string(), rig.bob.to_string());
    let eclipse = rig.eclipse_path();

    let right = rig.get_exact(&format!("{eclipse}?user={alice}"), Some(&Token::alice()));
    assert_eq!(right.status(), 200, "{}", right.body());

    for (query, what) in [
        (String::new(), "no query"),
        ("?user=".to_owned(), "an empty id"),
        ("?user".to_owned(), "no value"),
        (format!("?user={bob}"), "another user's id"),
        (format!("?user={}", random_id()), "a free id"),
        ("?user=not-a-uuid".to_owned(), "a malformed id"),
        (
            format!("?user={}", alice.to_uppercase()),
            "the id in uppercase",
        ),
        (
            format!("?user={}", alice.replace('-', "")),
            "the id with no hyphens",
        ),
        (format!("?User={alice}"), "another parameter's name"),
        (format!("?user={alice}&x=1"), "a parameter more"),
        (format!("?x=1&user={alice}"), "a parameter before"),
        (format!("?user={alice}&user={alice}"), "the id twice"),
        (
            format!("?watch={}", rig.both),
            "the watch route's parameter",
        ),
    ] {
        let reply = rig.get_exact(&format!("{eclipse}{query}"), Some(&Token::alice()));
        assert_same_404(&reply, &free, what);
    }
}

#[test]
fn a_caller_whose_own_id_is_right_but_who_has_no_access_gets_the_one_404() {
    let mut rig = Rig::new();
    let free = rig.alice_gets(&free_path());
    let bob = rig.bob.to_string();

    // Bob names himself rightly, and no search of his lists Alice's Eclipse.
    let reply = rig.get_exact(
        &format!("{}?user={bob}", rig.eclipse_path()),
        Some(&Token::bob()),
    );

    assert_same_404(
        &reply,
        &free,
        "Alice's sailing, asked by Bob with his own id",
    );
}

#[test]
fn the_user_query_is_checked_after_authentication_and_never_logged() {
    let mut rig = Rig::new();
    let alice = rig.alice.to_string();
    let target = format!("{}?user={alice}", rig.eclipse_path());

    for token in [None, Some(Token::alice().signed_by(other_key()))] {
        let reply = rig.get_exact(&target, token.as_ref());
        assert_eq!(reply.status(), 401, "{}", reply.body());
    }

    let (path, query) = target.split_once('?').expect("A query");
    let request = ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        authorization: Some(Token::alice().bearer()),
        act_as: None,
        body: None,
    };
    let handled = rig.harness.api.respond(
        &mut rig.harness.store,
        &mut rig.harness.watches,
        &rig.history,
        &mut rig.harness.queue,
        &mut rig.harness.settings,
        &request,
        NOW,
    );
    assert_eq!(handled.response.status, 200);
    assert_eq!(handled.route, "/sailings/{id}");
    let logged = format!(
        "{:?} {:?} {:?} {:?} {:?}",
        handled.route, handled.refusal, handled.queued, handled.unqueued, handled.held_back
    );
    assert!(!logged.contains(&alice), "{logged}");
    assert!(!handled.response.body.contains(&alice));
}

// The summary's link opens the page (D143).

#[test]
fn the_summarys_link_is_the_path_the_route_reads() {
    let origin = summary::WebOrigin::parse("https://example.com").expect("An https origin");
    let mut harness = Harness::new();
    let alice = harness.login_as(&Token::alice());
    harness.make_watch(
        &Token::alice(),
        "Round trip",
        &[search("celebrity", CELEBRITY)],
    );
    let spaced = celebrity("Celebrity Eclipse", date(2028, 1, 17), "Aruba");
    let accented = celebrity("Crème Brûlée 号", date(2028, 2, 3), "Nassau");
    // A `/` in a ship's name is only a character of its name: the link names the id.
    let slashed = celebrity("Celebrity A/B", date(2028, 2, 10), "Nassau");
    record(
        &mut harness.history,
        &id_of(CruiseLine::Celebrity, CELEBRITY),
        day(1),
        CELEBRITY_READ,
        Outcome::Read(vec![spaced.clone(), accented.clone(), slashed.clone()]),
    );

    for sailing in [&spaced, &accented, &slashed] {
        let id = harness
            .history
            .sailing_id(&sailing.key())
            .expect("Readable")
            .expect("A check gave it an id");
        let url = origin.sailing_url(id);
        let path = url
            .strip_prefix(origin.as_str())
            .expect("The URL starts with its origin")
            .to_owned();
        assert_eq!(path, format!("/sailings/{}", id.hyphenated()));

        let reply = harness.get(&format!("{path}?user={alice}"), Some(&Token::alice()));

        assert_eq!(reply.status(), 200, "{path}: {}", reply.body());
        assert_eq!(reply.json()["id"], id.hyphenated().to_string());
        assert_eq!(reply.json()["ship"], sailing.ship.as_str());
        assert_eq!(reply.json()["date"], sailing.departure.to_string());
    }
}

// One search under two URLs (D108).

/// The same search as [`CELEBRITY`], spelled with the market its adapter reads by default, and
/// after it in byte order.
fn celebrity_variant() -> String {
    format!("{CELEBRITY}&country=USA&currency=USD")
}

/// The URLs of a sailing answer's listings, sorted.
fn listing_urls(reply: &Reply) -> Vec<String> {
    by_url(&reply.json()["listings"])
        .iter()
        .map(|listing| listing["url"].as_str().expect("A URL").to_owned())
        .collect()
}

#[test]
fn one_search_under_two_of_the_callers_urls_shows_the_least_of_them() {
    let mut rig = Rig::new();
    let variant = celebrity_variant();
    assert!(CELEBRITY < variant.as_str());
    assert_eq!(
        id_of(CruiseLine::Celebrity, &variant),
        id_of(CruiseLine::Celebrity, CELEBRITY),
        "The two spellings are one search"
    );
    let both = rig.both.clone();
    let mut least = vec![CELEBRITY.to_owned(), CELEBRITY_OTHER.to_owned()];
    least.sort();

    // The least URL was made first.
    let spelled =
        rig.harness
            .make_watch(&Token::alice(), "Variant", &[search("celebrity", &variant)]);
    let reply = rig.alice_gets(&rig.eclipse_path());
    assert_eq!(reply.status(), 200, "{}", reply.body());
    assert_eq!(
        listing_urls(&reply),
        least,
        "One listing for the one search"
    );
    // The watch's own route keeps the watch's own URL.
    let watch = rig.alice_gets(&watch_path(&spelled));
    assert_eq!(watch.json()["searches"][0]["url"], variant.as_str());

    // With the least URL's watch gone, the other spelling is the only one.
    assert_eq!(
        rig.harness.delete_watch(&both, &Token::alice()).status(),
        204
    );
    let mut only = vec![variant.clone(), CELEBRITY_OTHER.to_owned()];
    only.sort();
    assert_eq!(listing_urls(&rig.alice_gets(&rig.eclipse_path())), only);

    // The least URL made last is still the one shown: by byte order, not by age.
    rig.harness
        .make_watch(&Token::alice(), "Again", &[search("celebrity", CELEBRITY)]);
    assert_eq!(listing_urls(&rig.alice_gets(&rig.eclipse_path())), least);
}

#[test]
fn two_users_holding_one_search_under_two_urls_each_see_only_their_own() {
    let mut rig = Rig::new();
    let variant = celebrity_variant();
    rig.harness.make_watch(
        &Token::bob(),
        "Bob's spelling",
        &[search("celebrity", &variant)],
    );

    let alices = rig.alice_gets(&rig.eclipse_path());
    let bobs = rig.bob_gets(&rig.eclipse_path());

    assert_eq!(alices.status(), 200, "{}", alices.body());
    assert_eq!(bobs.status(), 200, "{}", bobs.body());
    let mut alice_urls = vec![CELEBRITY.to_owned(), CELEBRITY_OTHER.to_owned()];
    alice_urls.sort();
    assert_eq!(listing_urls(&alices), alice_urls);
    assert_eq!(listing_urls(&bobs), [variant]);
    assert!(
        !alices.body().contains("country=USA"),
        "Alice sees Bob's URL"
    );
    assert!(
        !bobs.body().contains(CELEBRITY_OTHER),
        "Bob sees Alice's other URL"
    );
    // The same search's listing, under each user's own URL.
    let alices_listing = by_url(&alices.json()["listings"])
        .into_iter()
        .find(|listing| listing["url"] == CELEBRITY)
        .expect("Alice's listing of the shared search");
    assert_eq!(bobs.json()["listings"][0]["spans"], alices_listing["spans"]);
}

/// **While an admin acts as a user, `?user=` on a sailing MUST name the acted user** (D125, D252),
/// so that the browser caches each user's answer apart: the acted user's id gives the acted user's
/// answer, exactly as they get it themselves, and the admin's own id, or another user's, is the one
/// 404. `GET /sailings?watch=` answers the acted user's watch, and no other.
#[test]
fn while_acting_the_user_query_of_a_sailing_names_the_acted_user() {
    let mut rig = Rig::new();
    let admin =
        Token::for_user("user_test91", Some("admin.rig@example.com")).with("admin", json!(true));
    let admin_id = rig.harness.login_as(&admin);
    let bob = rig.bob;
    let path = rig.path(&bobs_sailing());

    let acted = rig.send_acting(
        "GET",
        &format!("{path}?user={bob}"),
        Some(&admin),
        Some(bob),
        NOW,
    );
    let own = rig.bob_gets(&path);
    assert_eq!(acted.status(), 200, "{}", acted.body());
    assert_eq!(acted.0, own.0, "The acted user's answer is their own");

    let baseline = rig.get_exact(&free_path(), Some(&Token::bob()));
    for (who, user) in [("the admin", admin_id), ("Alice", rig.alice)] {
        let reply = rig.send_acting(
            "GET",
            &format!("{path}?user={user}"),
            Some(&admin),
            Some(bob),
            NOW,
        );
        assert_same_404(
            &reply,
            &baseline,
            &format!("?user= naming {who} while acting"),
        );
    }
    // A sailing only Alice's searches list is not the acted user's.
    let alices = rig.eclipse_path();
    let reply = rig.send_acting(
        "GET",
        &format!("{alices}?user={bob}"),
        Some(&admin),
        Some(bob),
        NOW,
    );
    assert_same_404(&reply, &baseline, "Alice's sailing while acting as Bob");

    let bobs = watch_path(&rig.bobs.clone());
    let watch = rig.send_acting("GET", &bobs, Some(&admin), Some(bob), NOW);
    assert_eq!(watch.0, rig.bob_gets(&bobs).0);
    let both = watch_path(&rig.both.clone());
    let reply = rig.send_acting("GET", &both, Some(&admin), Some(bob), NOW);
    assert_same_404(&reply, &baseline, "Alice's watch while acting as Bob");
}
