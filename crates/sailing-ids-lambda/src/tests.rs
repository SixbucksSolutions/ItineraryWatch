//! The backfill's tests, over `history::MemoryStore` only: no network and no AWS.

use history::{
    IdRace, MemoryError, MemoryStore, SailingIds, SearchId, Store, UtcSeconds, Version, Write,
};
use sailing::{CruiseLine, Date, Day, Itinerary, Port, Sailing, SailingKey};
use serde_json::{Value, json};

use crate::{Backfilled, EverySailing, Refused, backfill, backfill_requested};

/// A search's id, which only the versions' writes need.
fn search() -> SearchId {
    SearchId::new("3068bd7776131a9fe07cfb37be2865921697776327d1ca81d1fdc859016defd4")
        .expect("An id")
}

/// A Celebrity sailing of `ship` on 2028-01-`day`.
fn sailing(ship: &str, day: u8) -> Sailing {
    let departure = Date::new(2028, 1, day).expect("A real date");
    Sailing {
        cruise_line: CruiseLine::Celebrity,
        ship: ship.to_owned(),
        departure,
        itinerary: Itinerary {
            code: "EC12D059".to_owned(),
            title: "12 Night Ultimate Southern Caribbean".to_owned(),
        },
        days: vec![Day::port(
            departure,
            Port {
                name: "Nassau".to_owned(),
                arrival: None,
                departure: None,
            },
        )],
    }
}

/// Stores version `number` of `sailing` as a check before E0.8-T06-S01 did: with no id.
fn put_version(store: &mut MemoryStore, sailing: &Sailing, number: u32) {
    let version = Version {
        number,
        sailing: sailing.clone(),
        first_read: UtcSeconds(1_830_000_000),
        last_read: UtcSeconds(1_830_000_000),
    };
    store
        .put(&search(), &Write::Version(version))
        .expect("The version is stored");
}

/// A store of three sailings with no ids: the first with two versions.
fn store_before_ids() -> (MemoryStore, Vec<SailingKey>) {
    let mut store = MemoryStore::new();
    let sailings = [
        sailing("Celebrity Eclipse", 17),
        sailing("Celebrity Beyond", 3),
        sailing("Ship #1", 24),
    ];
    for one in &sailings {
        put_version(&mut store, one, 1);
    }
    put_version(&mut store, &sailings[0], 2);
    let mut keys: Vec<SailingKey> = sailings.iter().map(Sailing::key).collect();
    keys.sort();
    (store, keys)
}

/// Every sailing's id, in key order, and `None` for one with none.
fn ids_of(store: &MemoryStore, keys: &[SailingKey]) -> Vec<Option<uuid::Uuid>> {
    keys.iter()
        .map(|key| store.sailing_id(key).expect("Readable"))
        .collect()
}

// The payload.

#[test]
fn the_payload_is_exactly_backfill_true() {
    assert_eq!(backfill_requested(&json!({ "backfill": true })), Ok(()));
    let parsed: Value = serde_json::from_str(r#"{"backfill":true}"#).expect("JSON");
    assert_eq!(backfill_requested(&parsed), Ok(()));
}

#[test]
fn every_other_payload_is_refused_with_a_sentence_that_repeats_none_of_it() {
    for payload in [
        json!(null),
        json!([]),
        json!("{\"backfill\":true}"),
        json!(true),
        json!({}),
        json!({ "backfill": false }),
        json!({ "backfill": "true" }),
        json!({ "backfill": 1 }),
        json!({ "backfill": null }),
        json!({ "backfill": [true] }),
        json!({ "backfill": true, "zz-other": 1 }),
        json!({ "zz-other": true }),
        json!({ "Backfill": true }),
        json!({ "rehearsal": 1 }),
    ] {
        let refused = backfill_requested(&payload).expect_err("Refused");
        assert!(matches!(refused, Refused::Payload(_)), "{refused}");
        let text = refused.to_string();
        assert!(
            text.starts_with("The invocation's payload is refused, so nothing was read or written"),
            "{text}"
        );
        assert!(!text.contains("zz-other"), "{text}");
    }
}

#[test]
fn the_checkers_refusals_keep_their_variable_and_never_its_payload() {
    assert_eq!(
        Refused::from(checker_lambda::Refused::Missing("ITINERARYWATCH_TABLE")),
        Refused::Missing("ITINERARYWATCH_TABLE")
    );
    assert!(matches!(
        Refused::from(checker_lambda::Refused::Clock),
        Refused::Payload(_)
    ));
    assert_eq!(
        Refused::Missing("ITINERARYWATCH_TABLE").to_string(),
        "The function's configuration has no ITINERARYWATCH_TABLE, so nothing was read or written."
    );
}

// The backfill.

#[test]
fn every_sailing_is_found_once_by_its_first_version() {
    let (store, keys) = store_before_ids();

    assert_eq!(store.every_sailing().expect("Readable"), keys);
}

#[test]
fn a_backfill_gives_each_sailing_an_id_and_a_second_run_changes_nothing() {
    let (mut store, keys) = store_before_ids();
    assert_eq!(ids_of(&store, &keys), vec![None; 3]);

    let first = backfill(&mut store).expect("The backfill runs");

    assert_eq!(
        first,
        Backfilled {
            sailings: 3,
            made: 3,
            found: 0
        }
    );
    let ids = ids_of(&store, &keys);
    assert!(ids.iter().all(Option::is_some), "{ids:?}");
    let distinct: std::collections::BTreeSet<_> = ids.iter().collect();
    assert_eq!(distinct.len(), 3, "One id per sailing");
    let lookups = store.sailing_lookups();
    assert_eq!(lookups.len(), 3);
    for (key, id) in keys.iter().zip(&ids) {
        let id = id.expect("An id");
        assert_eq!(lookups.get(&id), Some(key));
        assert_eq!(id.get_version_num(), 4, "A UUIDv4");
    }
    let writes = store.writes();

    let second = backfill(&mut store).expect("The backfill runs again");

    assert_eq!(
        second,
        Backfilled {
            sailings: 3,
            made: 0,
            found: 3
        }
    );
    assert_eq!(ids_of(&store, &keys), ids, "Every id is kept");
    assert_eq!(store.sailing_lookups(), lookups);
    assert_eq!(store.writes(), writes, "A second run writes nothing");
}

#[test]
fn a_backfill_over_an_empty_table_finds_nothing() {
    let mut store = MemoryStore::new();

    assert_eq!(
        backfill(&mut store).expect("The backfill runs"),
        Backfilled::default()
    );
    assert_eq!(store.writes(), 0);
}

#[test]
fn a_backfill_racing_a_check_ends_with_one_id_for_the_sailing() {
    let (mut store, keys) = store_before_ids();
    // A check makes the first sailing's id between the backfill's read and its put.
    store.race_next_sailing_id(IdRace::Rival);

    let done = backfill(&mut store).expect("The backfill runs");

    assert_eq!(done.sailings, 3);
    assert_eq!(done.made + done.found, 3);
    let ids = ids_of(&store, &keys);
    assert!(ids.iter().all(Option::is_some), "{ids:?}");
    // The loser's lookup is deleted: one lookup per sailing, each naming its id item's id.
    let lookups = store.sailing_lookups();
    assert_eq!(lookups.len(), 3, "{lookups:?}");
    for (key, id) in keys.iter().zip(&ids) {
        assert_eq!(lookups.get(&id.expect("An id")), Some(key));
    }
}

#[test]
fn a_backfill_cut_off_halfway_is_finished_by_the_next_run() {
    let (mut store, keys) = store_before_ids();
    // The first sailing's lookup and id item, and the second's lookup.
    store.cut_off_after(3);

    let error = backfill(&mut store).expect_err("The store is cut off");
    assert_eq!(error, MemoryError::CutOff);
    let ids = ids_of(&store, &keys);
    assert!(ids[0].is_some() && ids[1].is_none() && ids[2].is_none());

    store.reconnect();
    let done = backfill(&mut store).expect("The backfill runs again");

    assert_eq!(
        done,
        Backfilled {
            sailings: 3,
            made: 2,
            found: 1
        }
    );
    let after = ids_of(&store, &keys);
    assert_eq!(after[0], ids[0], "The first id is kept");
    assert!(after.iter().all(Option::is_some), "{after:?}");
}

#[test]
fn the_answer_is_counts_only() {
    let done = Backfilled {
        sailings: 41,
        made: 3,
        found: 38,
    };

    assert_eq!(
        serde_json::to_value(done).expect("JSON"),
        json!({ "sailings": 41, "made": 3, "found": 38 })
    );
}
