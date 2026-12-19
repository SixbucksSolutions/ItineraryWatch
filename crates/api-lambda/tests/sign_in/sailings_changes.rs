//! Each sailing's `changes` on `GET /sailings?watch={id}` (E0.12-T04-S01; D266, D269): what a
//! watch's page says of a sailing's changes in the last 7 days, so that it reads no history.
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - **There is one entry for each of the search's `CHANGE#` items of the sailing in the window of
//!   `changeDays`, newest first**, so that their days are exactly its `changeDays`, and `[]` for a
//!   sailing with none. A change before the window is not one of them.
//! - **Each entry is `{"day", "kind", "words"}`**, `kind` the item's own. **A `changed` sailing's
//!   words are `summary::differences` from its `before` version to its `after`**, which equal the
//!   `changes` `GET /sailings/{id}` gives the `after` version when, as here, no other search wrote
//!   a version between the two; **a `new` one's are its itinerary's
//!   title, trimmed**, or none when that is empty; **a `removed` one's are none**.
//! - **A version an item names that is not stored gives no words, never an error**, and leaves the
//!   sailing's `latestVersion` its newest stored version (D269).
//! - **A sailing's changes are its search's own** (D75): two searches that list one sailing each
//!   give only theirs.

use history::{Change, ChangeKind, Outcome, SearchId, Store, Write};
use sailing::{CruiseLine, Date, Day, Itinerary, Port, Sailing};
use serde_json::{Value, json};

use crate::admin_routes_support::{day_ago, old_cost, record};
use crate::common::{Harness, Token};
use crate::watches::{CELEBRITY, CELEBRITY_OTHER, id_of, search};

/// Celebrity's ship number `number`, departing on 2028-01-`number + 1`, with one port called
/// `port` and the itinerary's title `title`.
fn titled(number: u8, port: &str, title: &str) -> Sailing {
    let departure = Date::new(2028, 1, 1 + number).expect("A real date");
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: format!("Ship {number}"),
        departure,
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: title.to_owned(),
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

/// Ship `number` with one port, `port`, so that a change of port is a changed sailing.
fn ship(number: u8, port: &str) -> Sailing {
    titled(number, port, "12 Night Test Voyage")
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

/// Alice, signed in, with one watch of Celebrity's search `url`; her user's id and the watch's.
fn alice_with(harness: &mut Harness, url: &str, title: &str) -> (String, String) {
    let user = harness.login_as(&Token::alice());
    let watch = harness.make_watch(&Token::alice(), title, &[search("celebrity", url)]);
    (user.to_string(), watch)
}

/// The watch's answer, which MUST be a 200.
fn sailings_of(harness: &mut Harness, watch: &str) -> Value {
    let reply = harness.get(&format!("/sailings?watch={watch}"), Some(&Token::alice()));
    assert_eq!(reply.status(), 200, "{}", reply.body());
    reply.json()
}

/// A sailing's entry in the answer's first search, by its ship's name.
fn entry<'a>(body: &'a Value, ship: &str) -> &'a Value {
    body["searches"][0]["sailings"]
        .as_array()
        .expect("Sailings")
        .iter()
        .find(|entry| entry["ship"] == ship)
        .unwrap_or_else(|| panic!("{ship} is listed"))
}

/// One entry of `changes`.
fn change(days: u8, kind: &str, words: &[String]) -> Value {
    json!({"day": day_ago(days).to_string(), "kind": kind, "words": words})
}

/// The days of an entry's `changes`, which MUST be its `changeDays`.
fn assert_days_are_change_days(entry: &Value) {
    let days: Vec<Value> = entry["changes"]
        .as_array()
        .expect("A list of changes")
        .iter()
        .map(|change| change["day"].clone())
        .collect();
    assert_eq!(
        Value::Array(days),
        entry["changeDays"],
        "{}: the days of its changes",
        entry["ship"]
    );
}

/// The `changes` that `GET /sailings/{id}` gives the sailing's version `number`.
fn history_changes(harness: &mut Harness, user: &str, entry: &Value, number: u64) -> Value {
    let id = entry["id"].as_str().expect("The sailing has an id");
    let reply = harness.get(
        &format!("/sailings/{id}?user={user}"),
        Some(&Token::alice()),
    );
    assert_eq!(reply.status(), 200, "{}", reply.body());
    reply.json()["versions"]
        .as_array()
        .expect("Versions")
        .iter()
        .find(|version| version["number"] == number)
        .unwrap_or_else(|| panic!("Version {number}"))["changes"]
        .clone()
}

#[test]
fn each_kind_of_change_gives_its_own_words() {
    let mut harness = Harness::new();
    let (user, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(
        &mut harness,
        &id,
        14,
        vec![ship(1, "Nassau"), ship(2, "Nassau"), ship(3, "Nassau")],
    );
    // Three days ago: ship 1 changed, ship 2 removed, ship 4 new with a title in spaces, ship 5 new
    // with a title of spaces alone, and ship 3 as it was.
    read(
        &mut harness,
        &id,
        3,
        vec![
            ship(1, "Aruba"),
            ship(3, "Nassau"),
            titled(4, "Nassau", "  7 Night Western Caribbean \n"),
            titled(5, "Nassau", " \t "),
        ],
    );

    let body = sailings_of(&mut harness, &watch);

    let words = summary::differences(&ship(1, "Nassau"), &ship(1, "Aruba"));
    assert!(!words.is_empty(), "The change has words");
    let changed = entry(&body, "Ship 1");
    assert_eq!(changed["changes"], json!([change(3, "changed", &words)]));
    assert_eq!(
        changed["changes"][0]["words"],
        history_changes(&mut harness, &user, changed, 2),
        "The words GET /sailings/{{id}} gives its version"
    );
    assert_eq!(
        entry(&body, "Ship 2")["changes"],
        json!([change(3, "removed", &[])])
    );
    assert_eq!(
        entry(&body, "Ship 4")["changes"],
        json!([change(3, "new", &["7 Night Western Caribbean".to_owned()])])
    );
    assert_eq!(
        entry(&body, "Ship 5")["changes"],
        json!([change(3, "new", &[])])
    );
    // A sailing that never changed has none.
    assert_eq!(entry(&body, "Ship 3")["changes"], json!([]));
    for ship in ["Ship 1", "Ship 2", "Ship 3", "Ship 4", "Ship 5"] {
        assert_days_are_change_days(entry(&body, ship));
    }
}

#[test]
fn a_sailing_changed_on_two_days_has_two_entries_newest_first_and_none_before_the_window() {
    let mut harness = Harness::new();
    let (user, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(
        &mut harness,
        &id,
        14,
        vec![ship(1, "Nassau"), ship(2, "Nassau")],
    );
    // 8 days ago, before the window: both change. 5 days ago and today: ship 1 changes again.
    read(
        &mut harness,
        &id,
        8,
        vec![ship(1, "Aruba"), ship(2, "Aruba")],
    );
    read(
        &mut harness,
        &id,
        5,
        vec![ship(1, "Bonaire"), ship(2, "Aruba")],
    );
    read(
        &mut harness,
        &id,
        0,
        vec![ship(1, "Curacao"), ship(2, "Aruba")],
    );

    let body = sailings_of(&mut harness, &watch);

    let twice = entry(&body, "Ship 1");
    let today = summary::differences(&ship(1, "Bonaire"), &ship(1, "Curacao"));
    let earlier = summary::differences(&ship(1, "Aruba"), &ship(1, "Bonaire"));
    assert_ne!(today, earlier);
    assert_eq!(
        twice["changes"],
        json!([change(0, "changed", &today), change(5, "changed", &earlier)])
    );
    assert_days_are_change_days(twice);
    assert_eq!(
        twice["changes"][0]["words"],
        history_changes(&mut harness, &user, twice, 4)
    );
    assert_eq!(
        twice["changes"][1]["words"],
        history_changes(&mut harness, &user, twice, 3)
    );
    assert_eq!(twice["latestVersion"], json!(4));
    // Ship 2's one change is before the window: no entry, though its last change day says it.
    let before = entry(&body, "Ship 2");
    assert_eq!(before["changes"], json!([]));
    assert_eq!(before["changeDays"], json!([]));
    assert_eq!(before["lastChangeDay"], json!(day_ago(8).to_string()));
}

#[test]
fn a_change_dated_after_today_is_left_out_of_changes_and_change_days() {
    let mut harness = Harness::new();
    let (_, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(
        &mut harness,
        &id,
        14,
        vec![ship(1, "Nassau"), ship(2, "Nassau")],
    );
    read(
        &mut harness,
        &id,
        3,
        vec![ship(1, "Aruba"), ship(2, "Nassau")],
    );
    // Change items dated tomorrow, put behind the history's back: one for ship 1, changed three
    // days ago too, and one for ship 2, never changed.
    let tomorrow = Date::new(2027, 1, 16).expect("A real date");
    assert!(tomorrow > day_ago(0), "Tomorrow is after today");
    for (number, kind, before, after) in [
        (1, ChangeKind::Changed, Some(1), Some(2)),
        (2, ChangeKind::Removed, None, None),
    ] {
        harness
            .history
            .put(
                &id,
                &Write::Change(Change {
                    day: tomorrow,
                    key: ship(number, "Nassau").key(),
                    kind,
                    before,
                    after,
                }),
            )
            .expect("The change is stored");
    }

    let body = sailings_of(&mut harness, &watch);

    let words = summary::differences(&ship(1, "Nassau"), &ship(1, "Aruba"));
    let changed = entry(&body, "Ship 1");
    assert_eq!(changed["changes"], json!([change(3, "changed", &words)]));
    assert_eq!(changed["changeDays"], json!([day_ago(3).to_string()]));
    assert_eq!(changed["lastChangeDay"], json!(day_ago(3).to_string()));
    let quiet = entry(&body, "Ship 2");
    assert_eq!(quiet["changes"], json!([]));
    assert_eq!(quiet["changeDays"], json!([]));
}

#[test]
fn a_new_sailings_words_are_its_first_versions_title_though_it_changed_since() {
    let mut harness = Harness::new();
    let (user, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(&mut harness, &id, 14, vec![ship(1, "Nassau")]);
    // Ship 4 is new five days ago, as version 1, and changed two days ago, as version 2, with
    // another title and port.
    read(
        &mut harness,
        &id,
        5,
        vec![ship(1, "Nassau"), titled(4, "Nassau", "First Title")],
    );
    read(
        &mut harness,
        &id,
        2,
        vec![ship(1, "Nassau"), titled(4, "Aruba", "Second Title")],
    );

    let body = sailings_of(&mut harness, &watch);

    let words = summary::differences(
        &titled(4, "Nassau", "First Title"),
        &titled(4, "Aruba", "Second Title"),
    );
    let sailing = entry(&body, "Ship 4");
    assert_eq!(
        sailing["changes"],
        json!([
            change(2, "changed", &words),
            change(5, "new", &["First Title".to_owned()]),
        ])
    );
    assert_eq!(
        sailing["changes"][0]["words"],
        history_changes(&mut harness, &user, sailing, 2)
    );
    assert_eq!(sailing["latestVersion"], json!(2));
}

#[test]
fn a_new_sailings_words_are_its_own_version_though_another_search_wrote_a_later_one() {
    let mut harness = Harness::new();
    let (_, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let (one, two) = (
        id_of(CruiseLine::Celebrity, CELEBRITY),
        id_of(CruiseLine::Celebrity, CELEBRITY_OTHER),
    );
    for search in [&one, &two] {
        read(&mut harness, search, 14, vec![ship(1, "Nassau")]);
    }
    // Alice's search finds ship 4 new five days ago, as version 1. Another search, which lists it
    // from three days ago, reads it changed two days ago, as version 2; Alice's search has no
    // check since, so its one change of ship 4 is the new one, which names version 1.
    read(
        &mut harness,
        &one,
        5,
        vec![ship(1, "Nassau"), titled(4, "Nassau", "First Title")],
    );
    read(
        &mut harness,
        &two,
        3,
        vec![ship(1, "Nassau"), titled(4, "Nassau", "First Title")],
    );
    read(
        &mut harness,
        &two,
        2,
        vec![ship(1, "Nassau"), titled(4, "Aruba", "Second Title")],
    );

    let body = sailings_of(&mut harness, &watch);

    let sailing = entry(&body, "Ship 4");
    assert_eq!(
        sailing["changes"],
        json!([change(5, "new", &["First Title".to_owned()])])
    );
    assert_eq!(sailing["latestVersion"], json!(2));
}

#[test]
fn a_version_a_change_names_that_is_not_stored_gives_no_words_and_no_error() {
    let mut harness = Harness::new();
    let (_, watch) = alice_with(&mut harness, CELEBRITY, "Alice's watch");
    let id = id_of(CruiseLine::Celebrity, CELEBRITY);
    read(
        &mut harness,
        &id,
        14,
        vec![ship(1, "Nassau"), ship(2, "Nassau"), ship(3, "Nassau")],
    );
    // Change items put behind the history's back, each naming a version no sailing has: ship 1's
    // after, ship 2's before, and ship 3's new version.
    let key = |number: u8| ship(number, "Nassau").key();
    for (days, number, kind, before, after) in [
        (2, 1, ChangeKind::Changed, Some(1), Some(7)),
        (1, 2, ChangeKind::Changed, Some(8), Some(1)),
        (1, 3, ChangeKind::New, None, Some(9)),
    ] {
        harness
            .history
            .put(
                &id,
                &Write::Change(Change {
                    day: day_ago(days),
                    key: key(number),
                    kind,
                    before,
                    after,
                }),
            )
            .expect("The change is stored");
    }

    let body = sailings_of(&mut harness, &watch);

    assert_eq!(
        entry(&body, "Ship 1")["changes"],
        json!([change(2, "changed", &[])])
    );
    assert_eq!(
        entry(&body, "Ship 2")["changes"],
        json!([change(1, "changed", &[])])
    );
    assert_eq!(
        entry(&body, "Ship 3")["changes"],
        json!([change(1, "new", &[])])
    );
    // D269: a sailing's latest version is its newest stored one, whatever a change names: each
    // ship stored version 1 alone, Ship 3's change naming none at or above it.
    for ship in ["Ship 1", "Ship 2", "Ship 3"] {
        assert_eq!(entry(&body, ship)["latestVersion"], json!(1), "{ship}");
    }
}

#[test]
fn a_sailing_two_searches_list_gives_each_search_only_its_own_changes() {
    let mut harness = Harness::new();
    let (_, first) = alice_with(&mut harness, CELEBRITY, "First");
    let second = harness.make_watch(
        &Token::alice(),
        "Second",
        &[search("celebrity", CELEBRITY_OTHER)],
    );
    let (one, two) = (
        id_of(CruiseLine::Celebrity, CELEBRITY),
        id_of(CruiseLine::Celebrity, CELEBRITY_OTHER),
    );
    // Both searches list ships 1 and 2 from 10 days ago. The second reads ship 1 changed, and ship
    // 2 gone, the day before yesterday; the first reads ship 1 changed yesterday.
    for search in [&one, &two] {
        read(
            &mut harness,
            search,
            10,
            vec![ship(1, "Nassau"), ship(2, "Nassau")],
        );
    }
    read(&mut harness, &two, 2, vec![ship(1, "Aruba")]);
    read(
        &mut harness,
        &one,
        1,
        vec![ship(1, "Aruba"), ship(2, "Nassau")],
    );

    let words = summary::differences(&ship(1, "Nassau"), &ship(1, "Aruba"));
    let firsts = sailings_of(&mut harness, &first);
    assert_eq!(
        entry(&firsts, "Ship 1")["changes"],
        json!([change(1, "changed", &words)])
    );
    assert_eq!(entry(&firsts, "Ship 2")["changes"], json!([]));
    let seconds = sailings_of(&mut harness, &second);
    assert_eq!(
        entry(&seconds, "Ship 1")["changes"],
        json!([change(2, "changed", &words)])
    );
    assert_eq!(
        entry(&seconds, "Ship 2")["changes"],
        json!([change(2, "removed", &[])])
    );
    for body in [&firsts, &seconds] {
        for ship in ["Ship 1", "Ship 2"] {
            assert_days_are_change_days(entry(body, ship));
        }
    }
}
