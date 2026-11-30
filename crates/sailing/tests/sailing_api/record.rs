//! The sailing record's equality (D10) and its ordering and identity (D11).

use std::collections::HashSet;

use sailing::{CruiseLine, Sailing, SailingKey, Stop};

use crate::common::{bare, date, eclipse, port_of, time};

/// Proves D5's example is built as 13 days of 8 ports and 5 days at sea, with its end times.
#[test]
fn the_d5_example_has_thirteen_days() {
    let mut sailing = eclipse();
    assert_eq!(sailing.days.len(), 13);
    let at_sea = sailing
        .days
        .iter()
        .filter(|day| day.stop == Stop::AtSea)
        .count();
    assert_eq!(at_sea, 5);
    assert_eq!(sailing.days[0].date, sailing.departure);
    assert_eq!(sailing.days[12].date, date(2028, 1, 29));
    assert_eq!(port_of(&mut sailing, 0).arrival, None);
    assert_eq!(port_of(&mut sailing, 0).departure, Some(time(16, 0)));
    assert_eq!(port_of(&mut sailing, 12).arrival, Some(time(7, 0)));
    assert_eq!(port_of(&mut sailing, 12).departure, None);
}

/// Proves two separately built records with the same days are equal (D10).
#[test]
fn two_separately_built_records_with_the_same_days_are_equal() {
    assert_eq!(eclipse(), eclipse());
}

/// Proves a record equals its own clone.
#[test]
fn a_clone_is_equal() {
    let sailing = eclipse();
    assert_eq!(sailing.clone(), sailing);
}

/// Proves a removed port makes two records unequal.
#[test]
fn a_removed_port_makes_records_unequal() {
    let mut changed = eclipse();
    changed.days.remove(4);
    assert_ne!(changed, eclipse());
}

/// Proves a changed arrival time makes two records unequal.
#[test]
fn a_changed_arrival_time_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 3).arrival = Some(time(9, 0));
    assert_ne!(changed, eclipse());
}

/// Proves a changed departure time makes two records unequal.
#[test]
fn a_changed_departure_time_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 3).departure = Some(time(22, 30));
    assert_ne!(changed, eclipse());
}

/// Proves an arrival time that becomes absent makes two records unequal.
#[test]
fn an_arrival_time_becoming_absent_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 3).arrival = None;
    assert_ne!(changed, eclipse());
}

/// Proves a departure time that becomes absent makes two records unequal.
#[test]
fn a_departure_time_becoming_absent_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 3).departure = None;
    assert_ne!(changed, eclipse());
}

/// Proves a time that becomes present, where the line listed none, makes two records unequal.
#[test]
fn a_time_becoming_present_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 0).arrival = Some(time(15, 0));
    assert_ne!(changed, eclipse());
}

/// Proves a port that becomes a day at sea makes two records unequal.
#[test]
fn a_port_becoming_a_sea_day_makes_records_unequal() {
    let mut changed = eclipse();
    changed.days[3].stop = Stop::AtSea;
    assert_ne!(changed, eclipse());
}

/// Proves a day at sea that becomes a port makes two records unequal.
#[test]
fn a_sea_day_becoming_a_port_makes_records_unequal() {
    let mut changed = eclipse();
    changed.days[1].stop = eclipse().days[3].stop.clone();
    assert_ne!(changed, eclipse());
}

/// Proves a renamed port makes two records unequal.
#[test]
fn a_renamed_port_makes_records_unequal() {
    let mut changed = eclipse();
    port_of(&mut changed, 5).name = "Kralendijk".to_owned();
    assert_ne!(changed, eclipse());
}

/// Proves two swapped days make two records unequal.
#[test]
fn two_swapped_days_make_records_unequal() {
    let mut changed = eclipse();
    changed.days.swap(4, 5);
    assert_ne!(changed, eclipse());
}

/// Proves an added day makes two records unequal.
#[test]
fn an_added_day_makes_records_unequal() {
    let mut changed = eclipse();
    changed.days.push(eclipse().days[1].clone());
    assert_ne!(changed, eclipse());
}

/// Proves a changed itinerary code makes two records unequal.
#[test]
fn a_changed_itinerary_makes_records_unequal() {
    let mut changed = eclipse();
    changed.itinerary.code = "EC12D060".to_owned();
    assert_ne!(changed, eclipse());
}

/// Proves the key holds the cruise line, the ship and the departure date (D11).
#[test]
fn the_key_holds_line_ship_and_departure() {
    assert_eq!(
        eclipse().key(),
        SailingKey {
            cruise_line: CruiseLine::Celebrity,
            ship: "Celebrity Eclipse".to_owned(),
            departure: date(2028, 1, 17),
        }
    );
}

/// Proves a sort orders sailings by cruise line, then ship, then departure (D11).
#[test]
fn sailings_sort_by_line_then_ship_then_departure() {
    let key = |cruise_line, ship: &str, departure| SailingKey {
        cruise_line,
        ship: ship.to_owned(),
        departure,
    };
    let mut sailings: Vec<Sailing> = vec![
        bare(CruiseLine::Norwegian, "Norwegian Aqua", date(2028, 3, 1)),
        bare(CruiseLine::Celebrity, "Celebrity Eclipse", date(2028, 2, 1)),
        bare(CruiseLine::Celebrity, "Celebrity Apex", date(2029, 1, 1)),
        bare(
            CruiseLine::Celebrity,
            "Celebrity Eclipse",
            date(2028, 1, 17),
        ),
        bare(CruiseLine::Norwegian, "Norwegian Aqua", date(2027, 12, 31)),
    ];
    sailings.sort();
    let keys: Vec<SailingKey> = sailings.iter().map(Sailing::key).collect();
    assert_eq!(
        keys,
        vec![
            key(CruiseLine::Celebrity, "Celebrity Apex", date(2029, 1, 1)),
            key(
                CruiseLine::Celebrity,
                "Celebrity Eclipse",
                date(2028, 1, 17)
            ),
            key(CruiseLine::Celebrity, "Celebrity Eclipse", date(2028, 2, 1)),
            key(CruiseLine::Norwegian, "Norwegian Aqua", date(2027, 12, 31)),
            key(CruiseLine::Norwegian, "Norwegian Aqua", date(2028, 3, 1)),
        ]
    );
}

/// Proves the cruise line outranks the ship in the order, so that Celebrity sorts before Norwegian.
#[test]
fn the_cruise_line_outranks_the_ship_in_the_order() {
    let celebrity = bare(CruiseLine::Celebrity, "Zzz", date(2030, 1, 1));
    let norwegian = bare(CruiseLine::Norwegian, "Aaa", date(2020, 1, 1));
    assert!(celebrity < norwegian);
    assert!(celebrity.key() < norwegian.key());
}

/// Proves keys sort the way sailings do, and a key compares by its three parts.
#[test]
fn keys_order_by_line_then_ship_then_departure() {
    let earlier = bare(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        date(2028, 1, 17),
    )
    .key();
    let later = bare(
        CruiseLine::Celebrity,
        "Celebrity Eclipse",
        date(2028, 1, 18),
    )
    .key();
    let other_ship = bare(CruiseLine::Celebrity, "Celebrity Apex", date(2029, 1, 1)).key();
    assert!(earlier < later);
    assert!(other_ship < earlier);
}

/// Proves two sailings with the same key and different days have equal keys and unequal records.
#[test]
fn the_same_key_with_different_days_means_equal_keys_and_unequal_records() {
    let before = eclipse();
    let mut after = eclipse();
    after.days.remove(4);
    assert_eq!(before.key(), after.key());
    assert_ne!(before, after);
}

/// Proves a key is hashable, so that a sailing's history can be found by it.
#[test]
fn a_key_can_be_collected_into_a_hash_set() {
    let mut keys = HashSet::new();
    keys.insert(eclipse().key());
    let mut changed = eclipse();
    changed.days.remove(4);
    keys.insert(changed.key());
    assert_eq!(keys.len(), 1);
}
